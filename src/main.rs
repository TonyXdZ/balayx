use balayx::{explain, report, scan};

use report::{Item, Limits};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const USAGE: &str = "usage: balayx [PATH] [--top N] [--days N] [--big MIB] [--threads N]
  --top N      rows per list (default 15)
  --days N     \"unused\" means not read or changed for N days (default 180)
  --big MIB    \"big file\" threshold in MiB (default 500)
  --threads N  scanner threads";

const RED: &str = "31";
const GREEN: &str = "32";
const YELLOW: &str = "33";
const BOLD: &str = "1";

struct Style {
    color: bool,
}

impl Style {
    fn paint(&self, code: &str, text: &str) -> String {
        if self.color { format!("\x1b[{code}m{text}\x1b[0m") } else { text.to_string() }
    }
}

fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// File names can contain terminal control codes; never print them raw.
fn clean(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { '?' } else { c }).collect()
}

fn section(style: &Style, color: &str, title: &str, items: &[Item], top: usize, now: u64) {
    if items.is_empty() {
        return;
    }
    let total: u64 = items.iter().map(|i| i.size).sum();
    println!("\n{}", style.paint(color, &format!("{title}  ({} in {})", human(total), if items.len() == 1 { "1 item".to_string() } else { format!("{} items", items.len()) })));
    for i in items.iter().take(top) {
        let slash = if i.is_dir { "/" } else { "" };
        let days = now.saturating_sub(i.last_used) / 86_400;
        println!(
            "{:>12}  {}{slash}  (used {days} days ago)",
            human(i.size),
            clean(&i.path.to_string_lossy())
        );
    }
}

fn main() -> ExitCode {
    // Exit quietly when piped into `head` or `less` instead of panicking.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };

    let mut path = PathBuf::from(".");
    let (mut top, mut days, mut big, mut threads) = (15u64, 180u64, 500u64, 0u64);

    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--help" | "-h") => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            Some(flag @ ("--top" | "--days" | "--big" | "--threads")) => {
                let Some(n) = args.next().and_then(|v| v.to_str()?.parse::<u64>().ok()) else {
                    eprintln!("{USAGE}");
                    return ExitCode::from(2);
                };
                match flag {
                    "--top" => top = n,
                    "--days" => days = n,
                    "--big" => big = n,
                    _ => threads = n,
                }
            }
            Some(other) if other.starts_with('-') => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
            _ => path = PathBuf::from(arg),
        }
    }

    // Scanning mostly waits on the disk, so use more threads than cores.
    if threads == 0 {
        threads = std::thread::available_parallelism().map_or(4, |n| n.get() as u64) * 2;
    }
    if let Err(e) = rayon::ThreadPoolBuilder::new().num_threads(threads as usize).build_global() {
        eprintln!("balayx: could not start threads: {e}");
        return ExitCode::FAILURE;
    }

    let start = Instant::now();
    let full = path.canonicalize().unwrap_or_else(|_| path.clone());
    let result = match scan::scan(&full) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("balayx: {}: {e}", path.display());
            return ExitCode::FAILURE;
        }
    };
    let elapsed = start.elapsed();

    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let limits = Limits {
        cutoff: now.saturating_sub(days.saturating_mul(86_400)),
        big: big.saturating_mul(1 << 20),
        min_unused: 10 << 20,
    };
    let style = Style {
        color: std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none(),
    };
    let top = top as usize;

    let root = &result.root;
    println!(
        "{}",
        style.paint(BOLD, &format!(
            "{}  {}  ({} files, {:.2}s)",
            human(root.size),
            clean(&full.to_string_lossy()),
            root.files,
            elapsed.as_secs_f64()
        ))
    );
    for child in root.children.iter().take(top) {
        let child_path: PathBuf = Path::new(&full).join(&child.name);
        let slash = if child.is_dir { "/" } else { "" };
        let mut tags = String::new();
        if report::is_safe_cache(&child_path) {
            tags += &format!(" {}", style.paint(GREEN, "[CACHE]"));
        }
        if !child.is_dir && child.size >= limits.big {
            tags += &format!(" {}", style.paint(RED, "[BIG]"));
        }
        if report::is_unused(child, &child_path, &limits) {
            tags += &format!(" {}", style.paint(YELLOW, "[UNUSED]"));
        }
        println!("{:>12}  {}{slash}{tags}", human(child.size), clean(&child.name.to_string_lossy()));
        if let Some(note) = explain::explain(&child_path.to_string_lossy()) {
            println!("{:14}-> {}", "", note.note);
        }
    }

    let found = report::find(root, &full, &limits);
    section(&style, GREEN, "CACHES, safe to delete (close your apps first)", &found.caches, top, now);
    section(&style, RED, "BIG FILES, check before deleting", &found.big_files, top, now);
    section(&style, YELLOW, &format!("NOT USED for {days}+ days, check before deleting"), &found.unused, top, now);

    if result.errors > 0 {
        println!("\n{} items could not be read (try sudo).", result.errors);
    }
    ExitCode::SUCCESS
}

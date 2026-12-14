//! Parallel directory scanner. Reports real disk usage, like `du -x`.
use rayon::prelude::*;
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::{self, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

pub struct Node {
    pub name: OsString,
    pub size: u64,
    pub files: u64,
    pub is_dir: bool,
    /// Newest read or change of any file inside, in Unix seconds.
    pub last_used: u64,
    /// Something inside was not scanned, so "unused" cannot be claimed.
    pub incomplete: bool,
    /// Subfolders and files, biggest first.
    pub children: Vec<Node>,
}

/// Shared with a window so it can show the scan as it happens.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    /// Set to true to stop the scan.
    pub cancel: AtomicBool,
    /// A folder being read right now.
    pub current: Mutex<String>,
    /// Top-level folders that are finished: (name, size).
    pub done: Mutex<Vec<(String, u64)>>,
}

struct State<'a> {
    root_dev: u64,
    hard_links: Mutex<HashSet<(u64, u64)>>,
    errors: AtomicU64,
    progress: &'a Progress,
}

pub struct Scan {
    pub root: Node,
    /// Entries that could not be read (usually permissions).
    pub errors: u64,
}

pub fn scan(path: &Path) -> io::Result<Scan> {
    scan_with(path, &Progress::default())
}

pub fn scan_with(path: &Path, progress: &Progress) -> io::Result<Scan> {
    // Follow a symlink only for the folder the user asked for.
    let meta = fs::metadata(path)?;
    let state = State {
        root_dev: meta.dev(),
        hard_links: Mutex::default(),
        errors: AtomicU64::new(0),
        progress,
    };
    let root = if meta.is_dir() {
        fs::read_dir(path)?; // fail loudly if the root itself is unreadable
        walk(path, path.as_os_str().to_owned(), &meta, &state, 0)
    } else {
        leaf(path.as_os_str().to_owned(), disk_size(&meta), used_at(&meta))
    };
    if progress.cancel.load(Ordering::Relaxed) {
        return Err(io::Error::new(io::ErrorKind::Interrupted, "scan stopped"));
    }
    Ok(Scan { root, errors: state.errors.into_inner() })
}

/// Blocks actually allocated, so sparse files are not over-counted.
fn disk_size(meta: &Metadata) -> u64 {
    meta.blocks() * 512
}

/// Linux (relatime) refreshes the access time about once a day at most.
fn used_at(meta: &Metadata) -> u64 {
    meta.atime().max(meta.mtime()).max(0) as u64
}

fn leaf(name: OsString, size: u64, last_used: u64) -> Node {
    Node { name, size, files: 1, is_dir: false, last_used, incomplete: false, children: Vec::new() }
}

fn walk(path: &Path, name: OsString, meta: &Metadata, state: &State, depth: u32) -> Node {
    let mut children = Vec::new();
    let mut subdirs = Vec::new();
    // A folder's own access time is ignored: scanning it changes it.
    let mut last_used = meta.mtime().max(0) as u64;
    let mut incomplete = false;

    let progress = state.progress;
    let stopped = progress.cancel.load(Ordering::Relaxed);
    if let Ok(mut current) = progress.current.try_lock() {
        current.clear();
        current.push_str(&path.to_string_lossy());
    }

    match if stopped { Err(io::ErrorKind::Interrupted.into()) } else { fs::read_dir(path) } {
        Ok(entries) => {
            for entry in entries {
                // DirEntry::metadata does not follow symlinks.
                let Ok((entry, meta)) = entry.and_then(|e| e.metadata().map(|m| (e, m))) else {
                    state.errors.fetch_add(1, Ordering::Relaxed);
                    incomplete = true;
                    continue;
                };
                if meta.is_dir() {
                    // Stay on one filesystem: skips /proc, /sys, network and USB mounts.
                    if meta.dev() == state.root_dev {
                        subdirs.push((entry.path(), entry.file_name(), meta));
                    } else {
                        incomplete = true;
                    }
                } else {
                    last_used = last_used.max(used_at(&meta));
                    let first_time = meta.nlink() < 2
                        || state.hard_links.lock().unwrap().insert((meta.dev(), meta.ino()));
                    if first_time {
                        progress.files.fetch_add(1, Ordering::Relaxed);
                        progress.bytes.fetch_add(disk_size(&meta), Ordering::Relaxed);
                        children.push(leaf(entry.file_name(), disk_size(&meta), used_at(&meta)));
                    }
                }
            }
        }
        Err(_) => {
            state.errors.fetch_add(1, Ordering::Relaxed);
            incomplete = true;
        }
    }

    children.par_extend(
        subdirs
            .into_par_iter()
            .map(|(path, name, meta)| {
                let node = walk(&path, name, &meta, state, depth + 1);
                if depth == 0 {
                    if let Ok(mut done) = progress.done.lock() {
                        done.push((node.name.to_string_lossy().into_owned(), node.size));
                    }
                }
                node
            }),
    );
    children.sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));

    Node {
        name,
        size: disk_size(meta) + children.iter().map(|c| c.size).sum::<u64>(),
        files: children.iter().map(|c| c.files).sum(),
        is_dir: true,
        last_used: children.iter().map(|c| c.last_used).fold(last_used, u64::max),
        incomplete: incomplete || children.iter().any(|c| c.incomplete),
        children,
    }
}

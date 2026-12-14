//! Picks out what deserves attention: safe caches, big files, unused items.
use crate::scan::Node;
use std::path::{Component, Path, PathBuf};

pub struct Item {
    pub path: PathBuf,
    pub size: u64,
    pub last_used: u64,
    pub is_dir: bool,
}

#[derive(Default)]
pub struct Findings {
    pub caches: Vec<Item>,
    pub big_files: Vec<Item>,
    pub unused: Vec<Item>,
}

pub struct Limits {
    /// Items last used before this Unix time are "unused".
    pub cutoff: u64,
    pub big: u64,
    /// Smaller unused items are not worth listing.
    pub min_unused: u64,
}

/// /root or /home/<name>
fn is_home(path: &Path) -> bool {
    path == Path::new("/root") || path.parent() == Some(Path::new("/home"))
}

/// Deliberately strict: only data that apps download or build again.
pub fn is_safe_cache(path: &Path) -> bool {
    if path == Path::new("/var/cache/apt/archives") {
        return true;
    }
    let Some(parent) = path.parent() else { return false };
    // Each app's folder inside ~/.cache. AI models are left out: slow to get back.
    if parent.ends_with(".cache") && parent.parent().is_some_and(is_home) {
        return !path.ends_with("huggingface");
    }
    [".npm/_cacache", ".cargo/registry/cache", ".gradle/caches"].iter().any(|suffix| {
        path.ends_with(suffix)
            && path.ancestors().nth(Path::new(suffix).components().count()).is_some_and(is_home)
    })
}

/// System folders and hidden settings are old by nature and often still needed.
pub fn is_personal(path: &Path) -> bool {
    const SYSTEM: [&str; 12] = [
        "/usr", "/var", "/etc", "/opt", "/snap", "/boot", "/lib", "/nix", "/bin", "/sbin",
        "/proc", "/sys",
    ];
    if SYSTEM.iter().any(|s| path.starts_with(s)) {
        return false;
    }
    let hidden = path.components().any(|c| {
        matches!(c, Component::Normal(n) if n.to_string_lossy().starts_with('.'))
    });
    // ~/snap holds app data
    let snap_data = path.ancestors().any(|a| a.ends_with("snap") && a.parent().is_some_and(is_home));
    !hidden && !snap_data
}

pub fn is_unused(node: &Node, path: &Path, limits: &Limits) -> bool {
    !node.incomplete && node.last_used < limits.cutoff && is_personal(path)
}

pub fn find(root: &Node, root_path: &Path, limits: &Limits) -> Findings {
    let mut found = Findings::default();
    visit(root, root_path.to_path_buf(), true, false, false, limits, &mut found);
    for list in [&mut found.caches, &mut found.big_files, &mut found.unused] {
        list.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
    }
    found
}

fn item(node: &Node, path: &Path) -> Item {
    Item { path: path.to_path_buf(), size: node.size, last_used: node.last_used, is_dir: node.is_dir }
}

fn visit(
    node: &Node,
    path: PathBuf,
    is_root: bool,
    mut in_cache: bool,
    mut in_unused: bool,
    limits: &Limits,
    found: &mut Findings,
) {
    if !in_cache && is_safe_cache(&path) {
        in_cache = true;
        // An emptied cache folder has nothing left to clean.
        if node.size > 0 && node.files > 0 {
            found.caches.push(item(node, &path));
        }
    }
    // Report the highest unused folder only, not everything inside it.
    if !is_root && !in_cache && !in_unused && node.size >= limits.min_unused
        && is_unused(node, &path, limits)
    {
        in_unused = true;
        found.unused.push(item(node, &path));
    }
    if !node.is_dir && !in_cache && node.size >= limits.big {
        found.big_files.push(item(node, &path));
    }
    for child in &node.children {
        visit(child, path.join(&child.name), false, in_cache, in_unused, limits, found);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_caches_are_safe() {
        for p in ["/home/a/.cache/pip", "/root/.cache/thumbnails", "/home/a/.npm/_cacache",
                  "/var/cache/apt/archives"] {
            assert!(is_safe_cache(Path::new(p)), "{p}");
        }
        for p in ["/home/a", "/home/a/.cache", "/home/a/.cache/huggingface",
                  "/home/a/project/.cache/data", "/home/a/.config/app", "/srv/.npm/_cacache"] {
            assert!(!is_safe_cache(Path::new(p)), "{p}");
        }
    }

    #[test]
    fn system_and_hidden_paths_are_never_unused() {
        assert!(is_personal(Path::new("/home/a/Videos/old.mp4")));
        for p in ["/usr/lib/x", "/home/a/.rustup", "/home/a/snap/firefox", "/opt/app"] {
            assert!(!is_personal(Path::new(p)), "{p}");
        }
    }
}

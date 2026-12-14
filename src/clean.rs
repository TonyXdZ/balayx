//! Deleting. Everything here errs on the side of refusing.
use crate::report::is_safe_cache;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    /// Delete a known cache for good (apps rebuild it).
    DeleteCache,
    /// Move a personal file or folder to the Trash.
    Trash,
}

/// The folders Ubuntu creates in a home folder, in whatever language it uses.
pub fn standard_folders(home: &Path) -> Vec<PathBuf> {
    let mut list: Vec<PathBuf> = [
        "Desktop", "Documents", "Downloads", "Music", "Pictures", "Public", "Templates", "Videos",
    ]
    .iter()
    .map(|n| home.join(n))
    .collect();
    if let Ok(text) = fs::read_to_string(home.join(".config/user-dirs.dirs")) {
        for line in text.lines().filter(|l| l.starts_with("XDG_")) {
            if let Some((_, value)) = line.split_once("=\"$HOME/") {
                list.push(home.join(value.trim_end_matches(['"', '/'])));
            }
        }
    }
    list
}

/// Which action is allowed for this path, judging by the path alone.
pub fn action_for(path: &Path, home: &Path, protected: &[PathBuf]) -> Option<Action> {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return None;
    }
    let inside = path.strip_prefix(home).ok()?;
    if inside.as_os_str().is_empty() {
        return None;
    }
    if is_safe_cache(path) {
        return Some(Action::DeleteCache);
    }
    let hidden = inside
        .components()
        .any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
    if hidden || inside.starts_with("snap") || protected.iter().any(|p| p == path) {
        return None;
    }
    Some(Action::Trash)
}

/// Re-checks the real file system just before touching anything.
fn check(path: &Path, home: &Path, action: Action) -> Result<(), String> {
    if action_for(path, home, &standard_folders(home)) != Some(action) {
        return Err("protected".into());
    }
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() {
        return Err("is a link".into());
    }
    // A link higher up could point somewhere else entirely.
    let parent = path.parent().ok_or("no parent folder")?;
    if parent.canonicalize().map_err(|e| e.to_string())? != parent {
        return Err("path goes through a link".into());
    }
    Ok(())
}

pub fn perform(path: &Path, home: &Path, action: Action) -> Result<(), String> {
    check(path, home, action)?;
    match action {
        Action::Trash => trash::delete(path).map_err(|e| e.to_string()),
        Action::DeleteCache => delete_cache(path).map_err(|e| e.to_string()),
    }
}

/// Empties a cache folder but keeps the folder. Links are removed, never followed.
fn delete_cache(path: &Path) -> std::io::Result<()> {
    if !fs::symlink_metadata(path)?.is_dir() {
        return fs::remove_file(path);
    }
    let mut failed = None;
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let result = if entry.file_type()?.is_dir() {
            fs::remove_dir_all(entry.path())
        } else {
            fs::remove_file(entry.path())
        };
        // Carry on past one locked file and report it at the end.
        if let Err(e) = result {
            failed = Some(e);
        }
    }
    failed.map_or(Ok(()), Err)
}

/// Permanently removes everything in the Trash.
pub fn empty_trash() -> Result<usize, String> {
    let items = trash::os_limited::list().map_err(|e| e.to_string())?;
    let count = items.len();
    trash::os_limited::purge_all(items).map_err(|e| e.to_string())?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules() {
        let home = Path::new("/home/a");
        let protected = standard_folders(home);
        let action = |p: &str| action_for(Path::new(p), home, &protected);
        assert_eq!(action("/home/a/.cache/pip"), Some(Action::DeleteCache));
        assert_eq!(action("/home/a/Videos/old.mp4"), Some(Action::Trash));
        for p in ["/", "/home/a", "/home/a/Documents", "/home/a/.ssh/id", "/home/a/.cache",
                  "/home/a/snap/x", "/home/b/file", "/usr/bin/ls", "/home/a/x/../../b"] {
            assert_eq!(action(p), None, "{p}");
        }
    }

    #[test]
    fn never_follows_links() {
        let base = std::env::temp_dir().join(format!("balayx-test-{}", std::process::id()));
        let home = base.join("home");
        let outside = base.join("outside");
        fs::create_dir_all(home.join("stuff")).unwrap();
        fs::create_dir_all(outside.join("keep")).unwrap();
        fs::write(outside.join("keep/file"), "x").unwrap();
        let home = home.canonicalize().unwrap();
        std::os::unix::fs::symlink(outside.join("keep"), home.join("stuff/link")).unwrap();
        std::os::unix::fs::symlink(&outside, home.join("jump")).unwrap();

        assert!(check(&home.join("stuff/link"), &home, Action::Trash).is_err());
        assert!(check(&home.join("jump/keep"), &home, Action::Trash).is_err());
        delete_cache(&home.join("stuff")).unwrap();
        assert!(outside.join("keep/file").exists());
        fs::remove_dir_all(base).unwrap();
    }
}

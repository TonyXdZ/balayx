//! Plain-language notes for system folders, system files and common app data.
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Part of Ubuntu or installed software. Leave it alone.
    System,
    /// Space can be recovered, using the method in the note.
    Cleanable,
    /// Data belonging to you or your apps.
    Data,
}

#[derive(Clone, Copy, Debug)]
pub struct Info {
    pub kind: Kind,
    pub note: &'static str,
}

use Kind::{Cleanable as C, Data as D, System as S};

/// Exact system paths.
const SYSTEM: &[(&str, Kind, &str)] = &[
    ("/usr", S, "Installed programs and libraries. Remove software with apt, not by hand"),
    ("/usr/bin", S, "Commands and programs"),
    ("/usr/sbin", S, "Administration programs"),
    ("/usr/lib", S, "Libraries that programs depend on"),
    ("/usr/lib32", S, "32-bit libraries for older programs"),
    ("/usr/lib64", S, "64-bit system libraries"),
    ("/usr/libexec", S, "Helper programs run by other programs"),
    ("/usr/share", S, "Icons, fonts, translations and documentation"),
    ("/usr/local", S, "Software installed by hand, outside apt"),
    ("/usr/include", S, "Header files used to build software"),
    ("/usr/src", S, "Kernel headers. Old ones: sudo apt autoremove"),
    ("/usr/games", S, "Installed games"),
    ("/var", S, "Changing system data: logs, caches, package records"),
    ("/var/lib", S, "Data kept by services and package managers"),
    ("/var/lib/apt", S, "Package lists used by apt"),
    ("/var/lib/dpkg", S, "Record of installed packages. Never delete"),
    ("/var/lib/snapd", S, "Snap apps and old versions. Remove with: snap remove"),
    ("/var/lib/flatpak", C, "Flatpak apps. Clean: flatpak uninstall --unused"),
    ("/var/lib/docker", C, "Docker images and volumes. Review, then: docker system prune"),
    ("/var/cache", C, "System caches"),
    ("/var/cache/apt", C, "Downloaded packages. Clean: sudo apt clean"),
    ("/var/log", C, "System logs"),
    ("/var/log/journal", C, "System journal. Trim: sudo journalctl --vacuum-size=200M"),
    ("/var/tmp", S, "Temporary files kept across restarts"),
    ("/var/crash", C, "Crash reports, useful only for reporting bugs"),
    ("/var/snap", D, "Data written by Snap services"),
    ("/var/spool", S, "Queued jobs such as printing and scheduled tasks"),
    ("/var/backups", S, "Backups of system records"),
    ("/etc", S, "System settings. Never delete"),
    ("/boot", S, "Kernels and startup files. Old kernels: sudo apt autoremove"),
    ("/boot/efi", S, "Firmware boot files. Never delete"),
    ("/boot/grub", S, "Boot menu. Never delete"),
    ("/lib", S, "Core libraries and drivers"),
    ("/lib32", S, "32-bit libraries"),
    ("/lib64", S, "Core 64-bit libraries"),
    ("/libx32", S, "x32 libraries"),
    ("/bin", S, "Essential commands"),
    ("/sbin", S, "Essential administration commands"),
    ("/opt", S, "Optional third-party apps. Uninstall them properly"),
    ("/srv", D, "Files served by this computer, such as websites"),
    ("/snap", S, "Mounted Snap apps. Remove with: snap remove"),
    ("/home", D, "Personal folders of all users"),
    ("/root", D, "The administrator's personal folder"),
    ("/tmp", S, "Temporary files, usually cleared on restart"),
    ("/run", S, "Live data of running programs, held in memory"),
    ("/dev", S, "Devices, not real files"),
    ("/proc", S, "Live process information, not real files"),
    ("/sys", S, "Live hardware information, not real files"),
    ("/media", D, "USB sticks and other removable drives"),
    ("/mnt", D, "Manually mounted drives"),
    ("/lost+found", S, "Files recovered after disk errors"),
    ("/swapfile", S, "Extra memory on disk. Don't delete"),
    ("/swap.img", S, "Extra memory on disk. Don't delete"),
    ("/vmlinuz", S, "Link to the current Linux kernel"),
    ("/initrd.img", S, "Link to the current startup image"),
];

/// Folders recognised wherever they are, matched by the end of the path.
const ANYWHERE: &[(&str, Kind, &str)] = &[
    (".cache", C, "App caches. Usually rebuilt; close apps first"),
    (".cache/huggingface", D, "Downloaded AI models. Slow to download again"),
    (".cache/thumbnails", C, "Picture previews, made again when needed"),
    (".cache/pip", C, "Python download cache"),
    (".config", D, "Your app settings"),
    (".local", D, "App data and tools installed just for you"),
    (".local/share", D, "Data saved by your apps"),
    (".local/share/Trash", C, "Your Trash. Empty it once you've checked it"),
    (".mozilla", D, "Firefox profile: bookmarks and passwords"),
    (".thunderbird", D, "Thunderbird email and settings"),
    (".ssh", D, "SSH keys. Never delete or share"),
    (".gnupg", D, "Encryption keys. Never delete"),
    (".var", D, "Data of your Flatpak apps"),
    (".npm", C, "npm cache. Clean: npm cache clean --force"),
    (".cargo", D, "Rust tools and downloaded crates"),
    (".rustup", D, "Rust compilers"),
    (".ollama", D, "Local AI models. Remove with: ollama rm <model>"),
    (".gradle", D, "Android and Java build tools and cache"),
    (".vscode", D, "VS Code extensions"),
    ("node_modules", C, "Project dependencies. Get them back with npm install"),
    (".git", D, "Project history. Deleting it loses the history"),
];

/// Standard folders, recognised only directly inside a home folder.
const IN_HOME: &[(&str, Kind, &str)] = &[
    ("Desktop", D, "Files on your desktop"),
    ("Documents", D, "Your documents"),
    ("Downloads", D, "Downloaded files. Old installers often pile up here"),
    ("Music", D, "Your music"),
    ("Pictures", D, "Your pictures"),
    ("Videos", D, "Your videos"),
    ("Public", D, "Files shared with others"),
    ("Templates", D, "Templates for new documents"),
    ("snap", D, "Per-app data of Snap apps, including settings"),
];

fn home_of(path: &Path) -> bool {
    path == Path::new("/root") || path.parent() == Some(Path::new("/home"))
}

pub fn explain(path: &str) -> Option<Info> {
    let path = Path::new(path);
    let info = |kind, note| Some(Info { kind, note });
    if let Some(&(_, kind, note)) = SYSTEM.iter().find(|(p, ..)| Path::new(p) == path) {
        return info(kind, note);
    }
    if path.parent().is_some_and(home_of) {
        if let Some(&(_, kind, note)) = IN_HOME.iter().find(|(n, ..)| path.ends_with(n)) {
            return info(kind, note);
        }
    }
    // The longest match wins: .cache/pip over .cache.
    if let Some(&(_, kind, note)) =
        ANYWHERE.iter().filter(|(s, ..)| path.ends_with(s)).max_by_key(|(s, ..)| s.len())
    {
        return info(kind, note);
    }
    // Anything else inside a system folder.
    let inside = |dirs: &[&str]| dirs.iter().any(|d| path.starts_with(d) && path != Path::new(d));
    if inside(&["/usr", "/lib", "/lib64", "/bin", "/sbin", "/opt"]) {
        return info(S, "Part of installed software. Don't delete by hand");
    }
    if inside(&["/etc"]) {
        return info(S, "A system setting. Don't delete");
    }
    if inside(&["/boot"]) {
        return info(S, "Needed to start the computer. Don't delete");
    }
    if inside(&["/var"]) {
        return info(S, "System data. Don't delete by hand");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes() {
        assert_eq!(explain("/usr").unwrap().kind, Kind::System);
        assert!(explain("/usr/lib/x/y.so").unwrap().note.starts_with("Part of"));
        assert!(explain("/home/a/.cache/pip").unwrap().note.starts_with("Python"));
        assert!(explain("/home/a/snap").unwrap().note.starts_with("Per-app"));
        assert!(explain("/snap").unwrap().note.starts_with("Mounted"));
        assert!(explain("/home/a/project/Documents").is_none());
    }
}

//! What the rice puts where. Every path is relative to the home folder.
use crate::files;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub enum Source {
    Copy(PathBuf, u32),
    Link(PathBuf),
}

pub struct Item {
    pub dest: String,
    pub source: Source,
    /// Personal settings: written once, then left alone.
    pub keep: bool,
}

/// Names that all point at the one `rice-actions` program.
const ACTIONS: &[&str] = &[
    "rice-audio-up", "rice-audio-down", "rice-audio-mute", "rice-audio-boost", "rice-media-toggle",
    "rice-media-next", "rice-media-previous", "rice-media-up", "rice-media-down", "rice-media-shuffle",
    "rice-media-repeat", "rice-brightness-up", "rice-brightness-down", "rice-brightness-set",
    "rice-brightness-current", "rice-profile-saver", "rice-profile-balanced", "rice-profile-fast",
    "rice-profile-current", "rice-clock-12", "rice-clock-24", "rice-spotify-on", "rice-spotify-off",
    "rice-browser-on", "rice-browser-off", "rice-show-settings", "rice-show-audio", "rice-show-network",
    "rice-show-bluetooth", "rice-show-display", "rice-show-media", "rice-show-power", "rice-show-code",
    "rice-terminal", "rice-files", "rice-wallpaper-next", "rice-screen-full", "rice-screen-region",
    "rice-lock", "rice-clipboard", "rice-vscode-menu", "rice-vscode-folder", "rice-vscode-focus",
    "rice-workspace-focus", "rice-system-monitor", "rice-desktop-config",
];

/// Programs compiled during the install.
pub const BUILT: &[&str] = &["rice-bar", "rice-actions", "rice-status"];

/// Written while the rice runs (theme colours, chosen cursor, clock format).
const STATE: &[&str] = &[
    ".config/rice/theme", ".config/rice/borders.lua", ".config/rice/lock-colors.conf",
    ".config/rice/cursor.json", ".config/rice/cursor.lua", ".config/rice/settings.json",
    ".config/rice/display-device.tsv", ".local/state/rice/palette.json", ".local/state/rice/theme.json",
    ".local/state/rice/tutorial-pending", ".local/state/rice/installed-revision",
    ".vscode/extensions/rice.rice-theme-1.0.0", ".config/rice/.cursor.lock", ".local/lib/rice/__pycache__",
];

/// Would shadow our Hyprland config, so it always moves into the backup.
const REPLACED: &[&str] = &[".config/hypr/hyprland.conf"];

/// Left behind by older versions of this rice. Removed only when one was installed.
const RETIRED: &[&str] = &[
    ".local/bin/bar-status", ".local/bin/control-menu", ".local/bin/power-menu", ".local/bin/desktop-window",
    ".local/bin/waybar-manager.exec", ".local/bin/rice-install-progress", ".local/bin/rice-update",
    ".local/bin/rice-update-progress", ".local/bin/rice-update-watch", ".local/bin/rice-media-watch",
    ".local/lib/rice/actions", ".local/lib/rice/panels.py", ".local/lib/rice/bluetooth_pair.py",
    ".local/lib/rice/rice_status.py", ".local/lib/rice/telemetry.py", ".local/lib/rice/update_check.py",
    ".config/systemd/user/rice-bar-rs.service", ".config/systemd/user/rice-controls.service",
    ".config/systemd/user/rice-update.service", ".config/systemd/user/rice-update-watch.service",
    ".config/systemd/user/rice-media-watch.service",
];

/// Whole folders worth saving, ours or not, so an old desktop is never lost.
pub const DESKTOP_FOLDERS: &[&str] = &[
    "hypr", "rice", "kitty", "mako", "rofi", "cava", "fastfetch", "vicinae", "gtk-3.0", "gtk-4.0",
    "environment.d", "waybar", "eww", "ags", "quickshell", "hyprpanel", "ironbar", "nwg-panel", "dunst",
    "swaync", "wofi", "fuzzel", "wlogout", "swaylock", "swayidle", "foot", "alacritty", "ghostty", "wal",
    "matugen",
];

pub fn items(repo: &Path, built: &Path) -> io::Result<Vec<Item>> {
    let mut out = vec![Item {
        dest: ".local/share/rice/source".into(),
        source: Source::Link(repo.to_path_buf()),
        keep: false,
    }];
    for (from, to, mode) in [
        ("src/bin", ".local/bin", 0o755),
        ("src/lib/rice", ".local/lib/rice", 0o644),
        ("src/systemd", ".config/systemd/user", 0o644),
        ("src/config", ".config", 0o644),
    ] {
        for path in walk(&repo.join(from))? {
            let rel = path.strip_prefix(repo.join(from)).unwrap().to_string_lossy().into_owned();
            let dest = format!("{to}/{rel}");
            let keep = dest.starts_with(".config/rice/") || dest == ".config/vicinae/settings.json";
            let mode = if dest.starts_with(".config/rice/") { 0o600 } else { mode };
            out.push(Item { dest, source: Source::Copy(path, mode), keep });
        }
    }
    for name in BUILT {
        out.push(Item { dest: format!(".local/bin/{name}"), source: Source::Copy(built.join(name), 0o755), keep: false });
    }
    for name in ACTIONS {
        out.push(Item { dest: format!(".local/bin/{name}"), source: Source::Link("rice-actions".into()), keep: false });
    }
    Ok(out)
}

fn walk(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = vec![];
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let (path, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
        if name == "__pycache__" || name.ends_with(".pyc") || name.ends_with('~') || name.contains(".bak") {
            continue;
        }
        if path.is_dir() { out.extend(walk(&path)?) } else { out.push(path) }
    }
    Ok(out)
}

/// An older or current version of this rice is in place.
pub fn installed(home: &Path) -> bool {
    files::exists(&home.join(".local/state/rice/installed-revision"))
        || files::exists(&home.join(".local/share/rice/source"))
}

/// Files the install deletes instead of writing.
pub fn removals(home: &Path) -> Vec<String> {
    let old = if installed(home) { RETIRED } else { &[] };
    REPLACED.iter().chain(old).map(|s| s.to_string()).collect()
}

/// Everything an install may change.
pub fn touched(home: &Path, items: &[Item]) -> Vec<String> {
    let mut all: Vec<String> = items.iter().map(|i| i.dest.clone()).collect();
    all.extend(STATE.iter().map(|s| s.to_string()));
    all.extend(removals(home));
    all.sort();
    all.dedup();
    all
}

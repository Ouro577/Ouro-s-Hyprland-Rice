//! Talking to the machine: packages, builds, services and the running desktop.
use crate::files;
use crate::plan::{self, Item, Source};
use crate::snapshot::{self, Snapshot};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct Ctx {
    pub home: PathBuf,
    pub repo: PathBuf,
    /// Only write files: no services, no running desktop, no desktop settings.
    pub files_only: bool,
}

#[derive(Clone)]
pub struct Options {
    pub theme: String,
    pub clock: String,
    pub scale: String,
    pub spotify: bool,
    pub browser: bool,
    pub packages: bool,
}

/// id, name, background, foreground, accent. Same list as src/lib/rice/themes.py (a test checks).
pub const THEMES: &[(&str, &str, &str, &str, &str)] = &[
    ("wallpaper", "Wallpaper", "", "", ""),
    ("graphite", "Graphite", "#161618", "#ececee", "#3d8bfd"),
    ("paper", "Paper", "#f6f6f8", "#1c1c1e", "#0a6cdf"),
    ("midnight", "Midnight", "#0e1118", "#e2e6f0", "#8aa4ff"),
    ("ocean", "Ocean", "#0d1a22", "#dbe9f1", "#5cc6e0"),
    ("forest", "Forest", "#121c17", "#e1ebe3", "#8fcf8a"),
    ("ember", "Ember", "#1a1614", "#f0e6de", "#f2a15c"),
    ("rose", "Rose", "#1f171d", "#f2e3eb", "#ec9fc4"),
    ("latte", "Latte", "#f8f4ee", "#2b2420", "#c0532d"),
    ("sakura", "Sakura", "#fbf6f8", "#2a1f25", "#c8457f"),
    ("monochrome", "Monochrome", "#101010", "#eeeeee", "#ffffff"),
    ("glass", "Glass", "#121620", "#eef2f9", "#9cc4f5"),
];

const PACKAGES: &[&str] = &[
    "hyprland", "hyprlock", "hypridle", "hyprpaper", "hyprsunset", "hyprpolkitagent", "xdg-desktop-portal-hyprland",
    "kitty", "rofi", "mako", "thunar", "fastfetch", "btop", "cava", "gtk3", "gtk4", "gtk-layer-shell", "gtk4-layer-shell",
    "python", "python-gobject", "python-cairo", "python-pillow", "networkmanager", "libnm", "bluez", "bluez-utils",
    "pipewire-pulse", "wireplumber", "libpulse", "playerctl", "brightnessctl", "grim", "slurp", "wl-clipboard",
    "cliphist", "jq", "zenity", "imagemagick", "libnotify", "xdg-utils", "gcc", "pkgconf", "qt6-base",
    "ttf-jetbrains-mono-nerd", "adwaita-fonts", "papirus-icon-theme", "capitaine-cursors", "gnome-themes-extra",
];

const UNITS: &[&str] = &["rice-bar", "rice-hotspot", "rice-captive-portal"];
const OLD_UNITS: &[&str] = &["rice-bar-rs", "rice-controls", "rice-media-watch", "rice-update", "rice-update-watch"];
/// Bars and notification programs that would sit on top of ours.
const RIVALS: &[&str] = &["waybar", "eww", "ags", "hyprpanel", "ironbar", "nwg-panel", "dunst", "swaync"];
const GSETTINGS: &[&str] = &["cursor-theme", "cursor-size", "gtk-theme", "icon-theme", "color-scheme", "font-name"];
const INTERFACE: &str = "org.gnome.desktop.interface";

pub type Res<T> = Result<T, String>;

pub fn which(name: &str) -> bool {
    env::var_os("PATH").is_some_and(|p| env::split_paths(&p).any(|d| d.join(name).is_file()))
}

fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(12)..].join("\n")
}

impl Ctx {
    pub fn command(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        c.env("HOME", &self.home).stdin(Stdio::null());
        if self.files_only {
            // A test install must not reach the desktop it runs on.
            c.env("RICE_FILES_ONLY", "1").env("GSETTINGS_BACKEND", "memory");
            for v in ["HYPRLAND_INSTANCE_SIGNATURE", "WAYLAND_DISPLAY", "DISPLAY", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME"] {
                c.env_remove(v);
            }
        }
        c
    }

    fn run(&self, program: &str, args: &[&str]) -> Res<String> {
        let out = self.command(program).args(args).output().map_err(|e| format!("{program}: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        if out.status.success() {
            Ok(text)
        } else {
            Err(format!("{program} failed\n{}", tail(&(text + &String::from_utf8_lossy(&out.stderr)))))
        }
    }

    pub fn read(&self, program: &str, args: &[&str]) -> Option<String> {
        self.run(program, args).ok().map(|s| s.trim().to_string())
    }

    fn systemctl(&self, args: &[&str]) -> bool {
        let mut all = vec!["--user"];
        all.extend(args);
        self.run("systemctl", &all).is_ok()
    }

    fn unit_state(&self, what: &str, unit: &str) -> String {
        let out = self.command("systemctl").args(["--user", what, unit]).output();
        out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
    }

    /// Hyprland is running and belongs to this session.
    pub fn live(&self) -> bool {
        !self.files_only && env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() && env::var_os("WAYLAND_DISPLAY").is_some()
    }

    fn bin(&self, name: &str) -> String {
        self.home.join(".local/bin").join(name).to_string_lossy().into_owned()
    }

    fn rice(&self, name: &str, args: &[&str]) -> Res<String> {
        self.run(&self.bin(name), args)
    }

    // ---- saved with each snapshot ----

    pub fn services(&self) -> String {
        if self.files_only {
            return String::new();
        }
        let mut names: Vec<&str> = [UNITS, OLD_UNITS, &["rice-vicinae"], RIVALS].concat();
        names.sort();
        let line = |u: &&str| format!("{u}\t{}\t{}\n", self.unit_state("is-enabled", u), self.unit_state("is-active", u));
        names.iter().map(line).collect()
    }

    pub fn gsettings(&self) -> String {
        if self.files_only || !which("gsettings") {
            return String::new();
        }
        let line = |k: &&str| self.read("gsettings", &["get", INTERFACE, k]).map(|v| format!("{k}\t{v}\n"));
        GSETTINGS.iter().filter_map(line).collect()
    }

    // ---- checks ----

    pub fn packages(&self) -> Vec<String> {
        let mut all: Vec<&str> = PACKAGES.to_vec();
        if !which("cargo") {
            all.push("rust");
        }
        // Power modes need exactly one provider, and TLP users already made their choice.
        if !["tlp", "tlp-pd", "tuned-ppd", "power-profiles-daemon"].iter().any(|p| self.has(p)) {
            all.push("power-profiles-daemon");
        }
        all.iter().map(|s| s.to_string()).collect()
    }

    fn has(&self, package: &str) -> bool {
        self.run("pacman", &["-T", package]).is_ok()
    }

    /// `pacman -T` also accepts packages that provide the name, so -git builds count.
    pub fn missing(&self) -> Vec<String> {
        if !which("pacman") {
            return vec![];
        }
        let out = self.command("pacman").arg("-T").args(self.packages()).output();
        out.map(|o| String::from_utf8_lossy(&o.stdout).lines().map(String::from).collect()).unwrap_or_default()
    }

    /// (ok, what, detail) for the check screen.
    pub fn check(&self) -> Vec<(bool, String, String)> {
        let mut out = vec![];
        let mut add = |ok: bool, what: &str, detail: String| out.push((ok, what.to_string(), detail));
        let arch = which("pacman");
        add(arch, "Arch based system", if arch { "yes".into() } else { "install packages yourself".into() });
        let hypr = self.read("Hyprland", &["--version"]).and_then(|v| v.split_whitespace().nth(1).map(String::from));
        add(hypr.is_some(), "Hyprland", hypr.unwrap_or("missing".into()));
        add(which("cargo"), "Rust", if which("cargo") { "ready".into() } else { "missing".into() });
        if arch {
            let missing = self.missing();
            add(missing.is_empty(), "Packages", if missing.is_empty() { "all there".into() } else { format!("{} missing", missing.len()) });
        }
        for (unit, label) in [("NetworkManager", "Wi-Fi service"), ("bluetooth", "Bluetooth service")] {
            let on = self.read("systemctl", &["is-active", unit]).is_some_and(|s| s == "active");
            add(on, label, if on { "running".into() } else { format!("sudo systemctl enable --now {unit}") });
        }
        let rice = plan::installed(&self.home);
        add(true, "Rice", if rice { "installed".into() } else { "not installed yet".into() });
        if rice && !self.files_only {
            for u in UNITS {
                let state = self.unit_state("is-active", u);
                add(state == "active", u, state);
            }
        }
        add(true, "Backups", snapshot::list(&self.home).len().to_string());
        out
    }

    // ---- current settings, so an update keeps them ----

    pub fn options(&self) -> Options {
        let read = |p: &str| fs::read_to_string(self.home.join(p)).unwrap_or_default();
        let squash = |p: &str| read(p).split_whitespace().collect::<String>();
        let theme = read(".config/rice/theme").trim().to_string();
        let media = squash(".config/rice/Media-Options.json");
        Options {
            theme: if THEMES.iter().any(|t| t.0 == theme) { theme } else { "glass".into() },
            clock: if squash(".config/rice/settings.json").contains("\"time_format\":\"12h\"") { "12h".into() } else { "24h".into() },
            scale: "keep".into(),
            spotify: !media.contains("\"desktop_spotify\":false"),
            browser: media.contains("\"browser_media\":true"),
            packages: !self.missing().is_empty(),
        }
    }

    // ---- install steps ----

    /// Needs the real terminal: sudo and pacman ask their own questions.
    pub fn install_packages(&self) -> Res<()> {
        let missing = self.missing();
        if missing.is_empty() {
            return Ok(());
        }
        let status = Command::new("sudo").args(["pacman", "-S", "--needed"]).args(&missing).status();
        let left = self.missing();
        match status {
            Ok(_) if left.is_empty() => Ok(()),
            Ok(_) => Err(format!("still missing: {}\nIf pacman said \"404\", run: sudo pacman -Syu", left.join(" "))),
            Err(e) => Err(format!("sudo: {e}")),
        }
    }

    pub fn work_dir(&self) -> PathBuf {
        self.repo.join("src/installer/target/rice-build")
    }

    pub fn build_bar(&self) -> Res<()> {
        let dir = self.work_dir();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let manifest = self.repo.join("src/rice-bar/Cargo.toml");
        let target = self.repo.join("src/rice-bar/target");
        // The real home here: cargo keeps its toolchain and downloads there.
        let out = Command::new("cargo")
            .args(["build", "--release", "--locked", "--manifest-path"]).arg(&manifest)
            .arg("--target-dir").arg(&target).stdin(Stdio::null()).output()
            .map_err(|e| format!("cargo: {e}"))?;
        if !out.status.success() {
            return Err(tail(&String::from_utf8_lossy(&out.stderr)));
        }
        fs::copy(target.join("release/rice-bar"), dir.join("rice-bar")).map(drop).map_err(|e| e.to_string())
    }

    pub fn build_native(&self) -> Res<()> {
        let dir = self.work_dir();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let flags = self.run("pkg-config", &["--cflags", "--libs", "Qt6Core", "Qt6DBus", "Qt6Concurrent"])?;
        for name in ["rice-actions", "rice-status"] {
            let source = self.repo.join(format!("src/native/{name}.cpp"));
            let out = dir.join(name);
            let mut args = vec!["-std=c++17", "-O2", "-fPIC", source.to_str().ok_or("odd folder name")?, "-o", out.to_str().ok_or("odd folder name")?];
            args.extend(flags.split_whitespace());
            self.run("g++", &args)?;
        }
        Ok(())
    }

    pub fn snapshot(&self, reason: &str, items: &[Item]) -> Res<Snapshot> {
        snapshot::take(self, reason, &plan::touched(&self.home, items))
    }

    pub fn copy_files(&self, items: &[Item]) -> Res<usize> {
        for i in items {
            if let Source::Copy(from, _) = &i.source
                && !from.is_file()
            {
                return Err(format!("missing source file {}", from.display()));
            }
        }
        for rel in plan::removals(&self.home) {
            let rel = snapshot::anchor(&self.home, &rel);
            files::remove(&self.home.join(&rel)).map_err(|e| format!("{rel}: {e}"))?;
        }
        let mut count = 0;
        for i in items {
            let root = snapshot::anchor(&self.home, &i.dest);
            if root != i.dest {
                files::remove(&self.home.join(&root)).map_err(|e| format!("{root}: {e}"))?;
            }
            let to = self.home.join(&i.dest);
            if i.keep && files::exists(&to) {
                continue;
            }
            match &i.source {
                Source::Copy(from, mode) => files::place(from, &to, *mode),
                Source::Link(target) => files::link(target, &to),
            }
            .map_err(|e| format!("{}: {e}", i.dest))?;
            count += 1;
        }
        Ok(count)
    }

    pub fn settings(&self, o: &Options, first: bool) -> Res<()> {
        self.rice("rice-clock", &["set", &o.clock])?;
        self.rice("rice-media", &["set", "desktop_spotify", if o.spotify { "on" } else { "off" }])?;
        self.rice("rice-media", &["set", "browser_media", if o.browser { "on" } else { "off" }])?;
        self.screen(&o.scale)?;
        self.rice("rice-theme", &["set", &o.theme, "--no-reload"])?;
        self.rice("rice-cursor", &["restore"])?;
        if !self.files_only && which("gsettings") {
            for (key, value) in [("gtk-theme", "Adwaita-dark"), ("icon-theme", "Papirus-Dark"), ("color-scheme", "prefer-dark")] {
                let _ = self.run("gsettings", &["set", INTERFACE, key, value]);
            }
        }
        let state = self.home.join(".local/state/rice");
        let version = self.read("git", &["-C", &self.repo.to_string_lossy(), "rev-parse", "HEAD"]);
        files::write(&state.join("installed-revision"), &(version.unwrap_or("local".into()) + "\n")).map_err(|e| e.to_string())?;
        if first {
            files::write(&state.join("tutorial-pending"), "").map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// The main screen's name and scale; hyprland.lua reads this file.
    fn screen(&self, scale: &str) -> Res<()> {
        let path = self.home.join(".config/rice/display-device.tsv");
        let saved = fs::read_to_string(&path).unwrap_or_default();
        let mut parts = saved.trim().split('\t').map(String::from);
        let mut now = parts.next().filter(|n| !n.is_empty()).zip(parts.next());
        if now.is_none() && self.live() {
            // Lines look like "Monitor eDP-1 (ID 0):" and "scale: 1.25".
            let text = self.read("hyprctl", &["monitors"]).unwrap_or_default();
            let mut found: Vec<(String, String)> = vec![];
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("Monitor ") {
                    found.push((rest.split_whitespace().next().unwrap_or("").into(), "1".into()));
                } else if let (Some(v), Some(m)) = (line.trim().strip_prefix("scale: "), found.last_mut()) {
                    m.1 = v.trim().into();
                }
            }
            let laptop = |n: &str| ["eDP-", "LVDS-", "DSI-"].iter().any(|p| n.starts_with(p));
            now = found.iter().find(|m| laptop(&m.0)).or(found.first()).cloned();
        }
        match now {
            Some((name, old)) => {
                let scale = if scale == "keep" { old } else { scale.into() };
                files::write(&path, &format!("{name}\t{scale}\n")).map_err(|e| e.to_string())
            }
            None => Ok(()),
        }
    }

    pub fn verify(&self) -> Res<String> {
        if !which("Hyprland") {
            return Ok("skipped, no Hyprland".into());
        }
        let config = self.home.join(".config/hypr/hyprland.lua");
        let mut check = self.command("Hyprland");
        // Hyprland refuses to start without one, even just to read a file.
        if env::var_os("XDG_RUNTIME_DIR").is_none() {
            check.env("XDG_RUNTIME_DIR", self.work_dir());
        }
        let out = check.args(["--verify-config", "--config"]).arg(&config).output().map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        if text.contains("config ok") {
            return Ok("no errors".into());
        }
        let why = text.split("Config parsing result:").nth(1).unwrap_or(&text);
        Err(format!("Hyprland does not accept it\n{}", tail(why)))
    }

    pub fn start(&self) -> Res<String> {
        if self.files_only {
            return Ok("skipped".into());
        }
        for u in OLD_UNITS {
            self.systemctl(&["disable", "--now", u]);
        }
        self.systemctl(&["daemon-reload"]);
        let mut units = UNITS.to_vec();
        if which("vicinae") {
            units.push("rice-vicinae");
        }
        for u in &units {
            if !self.systemctl(&["reenable", u]) {
                return Err(format!("could not enable {u}.service"));
            }
        }
        for u in RIVALS {
            if self.unit_state("is-enabled", u) == "enabled" {
                self.systemctl(&["disable", "--now", u]);
            }
        }
        if !self.live() {
            return Ok("start at next login".into());
        }
        let me = self.read("id", &["-u"]).unwrap_or_default();
        for name in RIVALS {
            let _ = self.run("pkill", &["-u", &me, "-x", name]);
        }
        self.systemctl(&["import-environment", "WAYLAND_DISPLAY", "XDG_CURRENT_DESKTOP", "HYPRLAND_INSTANCE_SIGNATURE"]);
        let _ = self.run("hyprctl", &["reload"]);
        for u in &units {
            self.systemctl(&["reset-failed", u]);
            self.systemctl(&["restart", u]);
        }
        std::thread::sleep(std::time::Duration::from_millis(1500));
        for u in UNITS {
            if self.unit_state("is-active", u) != "active" {
                let log = self.read("journalctl", &["--user", "-u", u, "-n", "8", "-o", "cat", "--no-pager"]);
                return Err(format!("{u} did not start\n{}", log.unwrap_or_default()));
            }
        }
        // Started outside our own process tree; these normally come up with Hyprland.
        for program in ["hyprpaper", "mako", "hypridle"] {
            if self.run("pgrep", &["-u", &me, "-x", program]).is_err() {
                let _ = self.run("hyprctl", &["dispatch", &format!("hl.dsp.exec_cmd(\"{program}\")")]);
            }
        }
        let _ = self.rice("change-wallpaper", &["--restore"]);
        let _ = self.run("makoctl", &["reload"]);
        let _ = self.rice("rice-cursor", &["restore"]);
        Ok("running".into())
    }

    /// Services and desktop settings as they were at the snapshot. Files are back already.
    pub fn restore_session(&self, s: &Snapshot) {
        if self.files_only {
            return;
        }
        let text = |f: &str| fs::read_to_string(s.dir.join(f)).unwrap_or_default();
        self.systemctl(&["daemon-reload"]);
        for line in text("services.tsv").lines() {
            let mut p = line.split('\t');
            let (Some(unit), enabled, active) = (p.next(), p.next(), p.next()) else { continue };
            if enabled == Some("enabled") {
                self.systemctl(&["reenable", unit]);
            }
            if active == Some("active") {
                self.systemctl(&["restart", unit]);
            }
        }
        for line in text("gsettings.tsv").lines() {
            if let Some((key, value)) = line.split_once('\t').filter(|(k, _)| GSETTINGS.contains(k)) {
                let _ = self.run("gsettings", &["set", INTERFACE, key, value]);
            }
        }
        if self.live() {
            let _ = self.run("hyprctl", &["reload"]);
            let _ = self.run("makoctl", &["reload"]);
        }
    }

    pub fn stop_services(&self) {
        if self.files_only {
            return;
        }
        for u in UNITS.iter().chain(OLD_UNITS).chain(&["rice-vicinae"]) {
            self.systemctl(&["disable", "--now", u]);
        }
    }
}

/// The folder that holds src/config, found from the environment or the program's own place.
pub fn find_repo() -> Res<PathBuf> {
    let ok = |p: &Path| p.join("src/config/hypr/hyprland.lua").is_file();
    let given = env::var_os("RICE_REPO").map(PathBuf::from);
    let exe = env::current_exe().map_err(|e| e.to_string())?;
    given.iter().map(PathBuf::as_path).chain(exe.ancestors()).find(|p| ok(p)).map(Path::to_path_buf)
        .ok_or("cannot find the rice folder; run ./install from inside it".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_match_the_python_list() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
        let py = fs::read_to_string(repo.join("src/lib/rice/themes.py")).unwrap();
        let block = py.split("THEMES = {").nth(1).unwrap().split("\n}").next().unwrap();
        let rows: Vec<&str> = block.lines().filter(|l| l.trim().starts_with('\'')).collect();
        assert_eq!(rows.len(), THEMES.len());
        for (row, t) in rows.iter().zip(THEMES) {
            for part in [t.0, t.1, t.2, t.3, t.4].iter().filter(|p| !p.is_empty()) {
                assert!(row.contains(&format!("'{part}'")), "{row} lacks {part}");
            }
        }
    }
}

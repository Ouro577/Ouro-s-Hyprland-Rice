//! ./install opens the menu. Every action also works as a plain command, see HELP.
mod files;
mod plan;
mod snapshot;
mod system;
mod ui;

use std::cell::RefCell;
use std::env;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use system::{Ctx, Options, THEMES};
use ui::{Row, Ui, chip, green, grey};

const HELP: &str = "\
./install                    open the menu
./install install            install (add --yes to skip the questions)
./install update             get the newest version and install it
./install check              look at the system, change nothing
./install snapshot           save the desktop as it is now
./install list               show the backups
./install restore NAME       go back to a backup
./install uninstall          remove the rice, bring the old desktop back

Options
  --yes              no questions
  --dry-run          show what an install would do, change nothing
  --no-packages      do not install packages
  --no-pull          update without asking git for news
  --files-only       only write files: no services, no running desktop
  --theme NAME       wallpaper graphite paper midnight ocean forest ember rose
                     latte sakura monochrome glass
  --clock 12h|24h    clock format
  --scale N          main screen scale, 0.5 to 4";

const SCALES: &[&str] = &["keep", "1", "1.25", "1.5", "1.75", "2"];

struct App {
    ctx: Ctx,
    ui: Ui,
    flags: Flags,
}

#[derive(Default)]
struct Flags {
    words: Vec<String>,
    yes: bool,
    dry: bool,
    no_packages: bool,
    no_pull: bool,
    files_only: bool,
    theme: Option<String>,
    clock: Option<String>,
    scale: Option<String>,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Flags, String> {
    let mut f = Flags::default();
    let mut args = args;
    while let Some(a) = args.next() {
        let mut value = |ok: &dyn Fn(&str) -> bool| match args.next() {
            Some(v) if ok(&v) => Ok(Some(v)),
            Some(v) => Err(format!("{a}: {v} is not a choice")),
            None => Err(format!("{a} needs a value")),
        };
        match a.as_str() {
            "--yes" | "-y" => f.yes = true,
            "--dry-run" => f.dry = true,
            "--no-packages" => f.no_packages = true,
            "--no-pull" => f.no_pull = true,
            "--files-only" => f.files_only = true,
            "--theme" => f.theme = value(&|v| THEMES.iter().any(|t| t.0 == v))?,
            "--clock" => f.clock = value(&|v| v == "12h" || v == "24h")?,
            "--scale" => f.scale = value(&|v| v == "keep" || v.parse::<f32>().is_ok_and(|n| (0.5..=4.0).contains(&n)))?,
            _ if a.starts_with('-') => return Err(format!("unknown option {a}")),
            _ => f.words.push(a),
        }
    }
    Ok(f)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help" || a == "help") {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    match start(args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}

fn start(args: Vec<String>) -> Result<bool, String> {
    let flags = parse(args.into_iter())?;
    let home = env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute() && h.is_dir()).ok_or("HOME is not set")?;
    let ctx = Ctx { home, repo: system::find_repo()?, files_only: flags.files_only };
    if ctx.read("id", &["-u"]).as_deref() == Some("0") {
        return Err("Run this as your normal user, not root. It asks for sudo when it needs it.".into());
    }
    // One installer at a time.
    let state = ctx.home.join(".local/state/rice");
    std::fs::create_dir_all(&state).map_err(|e| format!("{}: {e}", state.display()))?;
    let lock = std::fs::File::create(state.join("installer.lock")).map_err(|e| e.to_string())?;
    lock.try_lock().map_err(|_| "Another installer is already running.")?;

    let mut app = App { ui: Ui::new(flags.yes), ctx, flags };
    let words = app.flags.words.clone();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let menu_only = |app: &App| if app.ui.tty { Ok(()) } else { Err(format!("The menu needs a terminal.\n\n{HELP}")) };
    match words.as_slice() {
        [] if app.flags.dry => app.dry_run(),
        ["install" | "update"] if app.flags.dry => app.dry_run(),
        [] => {
            menu_only(&app)?;
            app.ui.open();
            app.menu();
            Ok(true)
        }
        ["install"] => { app.ui.open(); Ok(app.install(false)) }
        ["update"] => { app.ui.open(); Ok(app.update()) }
        ["check"] => {
            let rows = app.ctx.check();
            let ok = rows.iter().all(|r| r.0);
            app.ui.report(rows);
            Ok(ok)
        }
        ["snapshot"] => Ok(app.save()),
        ["list"] => {
            for s in snapshot::list(&app.ctx.home) {
                println!("{}  {}", s.name, s.reason);
            }
            Ok(true)
        }
        ["restore", name] => {
            if !snapshot::list(&app.ctx.home).iter().any(|s| s.name == *name) {
                return Err(format!("No backup called {name}. See: ./install list"));
            }
            app.ui.open();
            Ok(app.restore(name))
        }
        ["uninstall"] => { app.ui.open(); Ok(app.uninstall()) }
        _ => Err(format!("I do not know \"{}\".\n\n{HELP}", words.join(" "))),
    }
}

impl App {
    fn menu(&mut self) {
        let mut at = 0;
        loop {
            let here = plan::installed(&self.ctx.home);
            let saved = snapshot::list(&self.ctx.home).len();
            let entry = |a: &str, b: &str| (a.to_string(), b.to_string());
            let items = [
                if here { entry("Update", "get the newest version, keep your settings") } else { entry("Install", "set the desktop up, after saving your old one") },
                entry("Settings", "theme, clock, screen scale, media cards"),
                entry("Check system", "look for missing parts, change nothing"),
                entry("Backups", "save the desktop now, or go back to an older one"),
                entry("Uninstall", "remove the rice and bring your old desktop back"),
                entry("Quit", "leave the installer"),
            ];
            let mark = |on: bool, s: String| format!("{} {}", if on { green("✔") } else { grey("○") }, grey(&s));
            let strip = [
                mark(here, if here { "installed".into() } else { "not installed".into() }),
                mark(saved > 0, format!("{saved} backup{}", if saved == 1 { "" } else { "s" })),
            ].join("   ");
            let Some(choice) = self.ui.menu("MENU", &items, at, &strip) else { return };
            at = choice;
            self.ui.clear();
            match choice {
                0 if here => drop(self.update()),
                0 | 1 => drop(self.install(here)),
                2 => {
                    let ctx = &self.ctx;
                    if let Some(rows) = self.ui.task("Looking around", || Ok((ctx.check(), String::new()))) {
                        self.ui.clear();
                        let ok = rows.iter().all(|r| r.0);
                        self.ui.report(rows);
                        self.ui.finish(ok, if ok { "Everything looks fine." } else { "The red lines need a look." });
                    }
                }
                3 => self.backups(),
                4 => drop(self.uninstall()),
                _ => return,
            }
            self.ui.clear();
        }
    }

    fn backups(&mut self) {
        loop {
            let mut items = vec![("Save the desktop now".to_string(), "a full copy, nothing changes".to_string())];
            let list = snapshot::list(&self.ctx.home);
            items.extend(list.iter().rev().map(|s| (s.name.replace('_', "  "), s.reason.clone())));
            match self.ui.menu("BACKUPS", &items, 0, "") {
                None => return,
                Some(0) => drop(self.save()),
                Some(n) => {
                    let name = list[list.len() - n].name.clone();
                    self.restore(&name);
                }
            }
            self.ui.clear();
        }
    }

    /// Current settings plus whatever the command line asked for.
    fn options(&self) -> Options {
        let mut o = self.ctx.options();
        let f = &self.flags;
        o.theme = f.theme.clone().unwrap_or(o.theme);
        o.clock = f.clock.clone().unwrap_or(o.clock);
        o.scale = f.scale.clone().unwrap_or(o.scale);
        o.packages &= !f.no_packages && !f.files_only;
        o
    }

    fn edit(&mut self, start: Options) -> Option<Options> {
        let missing = self.ctx.missing().len();
        let can_install = !self.flags.no_packages && !self.flags.files_only && missing > 0;
        let o = RefCell::new(start);
        let yes = |b: bool| if b { "on".to_string() } else { "off".to_string() };
        let rows = || {
            let o = o.borrow();
            let t = THEMES.iter().find(|t| t.0 == o.theme).unwrap_or(&THEMES[0]);
            let row = |label, value, note: &str| Row { label, value, note: note.into() };
            vec![
                row("Theme", format!("{} {}{}{}", t.1, chip(t.2), chip(t.4), chip(t.3)), if t.0 == "wallpaper" { "colours taken from your wallpaper" } else { "colours for the bar, terminal, menus and lock screen" }),
                row("Clock", o.clock.clone(), "24h or 12h"),
                row("Screen scale", o.scale.clone(), "bigger number, bigger everything; keep leaves it alone"),
                row("Spotify card", yes(o.spotify), "show what Spotify plays in the bar"),
                row("Browser media", yes(o.browser), "show videos and music from the browser in the bar"),
                if can_install {
                    row("Install packages", yes(o.packages), &format!("{missing} missing, installed with sudo pacman"))
                } else {
                    row("Packages", if missing == 0 { "all there".into() } else { format!("{missing} missing, skipped") }, "nothing to choose here")
                },
            ]
        };
        let turn = |i: usize, next: bool| {
            let step = |list: Vec<&str>, now: &str| {
                let at = list.iter().position(|x| *x == now).unwrap_or(0);
                list[(at + if next { 1 } else { list.len() - 1 }) % list.len()].to_string()
            };
            let mut o = o.borrow_mut();
            match i {
                0 => o.theme = step(THEMES.iter().map(|t| t.0).collect(), &o.theme),
                1 => o.clock = step(vec!["24h", "12h"], &o.clock),
                2 => o.scale = step(SCALES.to_vec(), &o.scale),
                3 => o.spotify = !o.spotify,
                4 => o.browser = !o.browser,
                5 if can_install => o.packages = !o.packages,
                _ => {}
            }
        };
        self.ui.form("SETTINGS", "Next", rows, turn).then(|| o.borrow().clone())
    }

    fn install(&mut self, settings: bool) -> bool {
        let mut o = self.options();
        if self.ui.tty {
            match self.edit(o) {
                Some(new) => o = new,
                None => return false,
            }
        }
        let here = plan::installed(&self.ctx.home);
        let mut lines = vec![];
        if o.packages {
            lines.push(format!("install {} packages with sudo pacman", self.ctx.missing().len()));
        }
        lines.extend([
            "build the bar and its helpers (a few minutes the first time)".to_string(),
            "save your current desktop to ~/.local/state/rice/snapshots".into(),
            "write the rice into ~/.config and ~/.local".into(),
        ]);
        if !self.ctx.files_only {
            lines.push("start the new bar in place of an old one".into());
        }
        lines.push("put everything back by itself if a step fails".into());
        let question = if settings { "Save these settings?" } else if here { "Update the rice?" } else { "Install the rice?" };
        if !self.ui.confirm(question, lines, true) {
            return false;
        }
        self.deploy(o, here)
    }

    fn update(&mut self) -> bool {
        if !plan::installed(&self.ctx.home) {
            return self.install(false);
        }
        let o = self.options();
        let pull = !self.flags.no_pull && self.ctx.repo.join(".git").exists();
        let lines = vec![
            if pull { "get the newest version with git" } else { "install the version in this folder" }.to_string(),
            "save your current desktop first".into(),
            "keep your theme, settings and local.lua".into(),
            "replace edits made inside the rice's own files (the backup has them)".into(),
        ];
        if !self.ui.confirm("Update the rice?", lines, true) {
            return false;
        }
        let repo = self.ctx.repo.to_string_lossy().into_owned();
        if pull {
            let ctx = &self.ctx;
            let head = || ctx.read("git", &["-C", &repo, "rev-parse", "HEAD"]);
            let before = head();
            // Failing here is fine: offline or with own changes, the local version goes in.
            let pulled = self.ui.task("Getting the newest version", || {
                let out = Command::new("git").args(["-C", &repo, "pull", "--ff-only"])
                    .env("GIT_TERMINAL_PROMPT", "0").stdin(std::process::Stdio::null()).output().map_err(|e| e.to_string())?;
                if out.status.success() { Ok(((), String::new())) } else { Err(format!("skipped, using the version on disk\n{}", String::from_utf8_lossy(&out.stderr))) }
            });
            if pulled.is_some() && head() != before {
                // The new version may bring a new installer: hand over to it.
                self.ui.close();
                let mut args = vec!["update", "--no-pull", "--yes"];
                args.extend(self.flags.no_packages.then_some("--no-packages"));
                args.extend(self.flags.files_only.then_some("--files-only"));
                for (name, value) in [("--theme", &self.flags.theme), ("--clock", &self.flags.clock), ("--scale", &self.flags.scale)] {
                    if let Some(v) = value {
                        args.extend([name, v]);
                    }
                }
                let e = Command::new(self.ctx.repo.join("install")).args(args).exec();
                eprintln!("install: {e}");
                return false;
            }
        }
        self.deploy(o, true)
    }

    /// Everything that can fail without touching the desktop comes first.
    fn deploy(&mut self, o: Options, here: bool) -> bool {
        if o.packages {
            let was_open = self.ui.tty;
            self.ui.close();
            println!("\nInstalling packages. pacman asks before it does anything.\n");
            let result = self.ctx.install_packages();
            if was_open {
                self.ui.open();
            }
            if self.ui.task("Installing packages", || result.map(|_| ((), "done".into()))).is_none() {
                self.ui.finish(false, "Nothing was changed on your desktop.");
                return false;
            }
        }
        let ctx = &self.ctx;
        let built = self.ui.task("Building the bar", || ctx.build_bar().map(|_| ((), "done".into())))
            .and_then(|_| self.ui.task("Building the helpers", || ctx.build_native().map(|_| ((), "done".into()))));
        let items = built.and_then(|_| self.ui.task("Reading the file list", || {
            plan::items(&ctx.repo, &ctx.work_dir()).map(|i| { let n = i.len(); (i, format!("{n} files")) }).map_err(|e| e.to_string())
        }));
        let reason = if here { "before an update" } else { "before install" };
        let ready = items.and_then(|items| {
            let s = self.ui.task("Saving your current desktop", || ctx.snapshot(reason, &items).map(|s| { let n = s.name.clone(); (s, n) }))?;
            Some((items, s))
        });
        let Some((items, saved)) = ready else {
            self.ui.finish(false, "Nothing was changed on your desktop.");
            return false;
        };
        let ui = &mut self.ui;
        let done = ui.task("Writing files", || ctx.copy_files(&items).map(|n| ((), format!("{n} written"))))
            .and_then(|_| ui.task("Applying settings", || ctx.settings(&o, !here).map(|_| ((), o.theme.clone()))))
            .and_then(|_| ui.task("Checking the Hyprland config", || ctx.verify().map(|d| ((), d))))
            .and_then(|_| ui.task("Starting the desktop", || ctx.start().map(|d| ((), d))));
        if done.is_some() {
            let text = if ctx.live() || ctx.files_only { "Done. Enjoy the rice." } else { "Done. Log out, then pick Hyprland." };
            ui.finish(true, text);
            return true;
        }
        let back = ui.task("Putting your desktop back", || {
            ctx.stop_services();
            snapshot::restore(ctx, &saved.name)?;
            ctx.restore_session(&saved);
            Ok(((), "as it was".into()))
        });
        let text = if back.is_some() { "It failed, so your old desktop is back.".to_string() } else { format!("Could not undo everything. Run: ./install restore {}", saved.name) };
        ui.finish(false, &text);
        false
    }

    fn take(&mut self, reason: &str) -> Option<snapshot::Snapshot> {
        let ctx = &self.ctx;
        self.ui.task("Saving your current desktop", || {
            let items = plan::items(&ctx.repo, &ctx.work_dir()).map_err(|e| e.to_string())?;
            ctx.snapshot(reason, &items).map(|s| { let n = s.name.clone(); (s, n) })
        })
    }

    fn save(&mut self) -> bool {
        let ok = self.take("saved by hand").is_some();
        self.ui.finish(ok, if ok { "Saved." } else { "Could not save." });
        ok
    }

    fn restore(&mut self, name: &str) -> bool {
        let lines = vec![
            "save the desktop as it is now, so this can be undone".to_string(),
            format!("put back the files from {name}"),
            "leave your packages, wallpapers and documents alone".into(),
        ];
        if !self.ui.confirm("Go back to this backup?", lines, false) {
            return false;
        }
        self.go_back(name, &format!("before restoring {name}"), "Restored. Log out and in to finish.")
    }

    fn uninstall(&mut self) -> bool {
        let list = snapshot::list(&self.ctx.home);
        // The last time the rice went onto a machine without it; older backups may be stale.
        let first = list.iter().rev().find(|s| s.reason == "before install").or(list.first().filter(|s| s.name == "original"));
        let (true, Some(first)) = (plan::installed(&self.ctx.home), first) else {
            self.ui.finish(false, "The rice is not installed, or no backup from before it exists.");
            return false;
        };
        let name = first.name.clone();
        let lines = vec![
            "save the desktop as it is now, so this can be undone".to_string(),
            "remove the bar, its services and its settings".into(),
            format!("bring back your desktop from {name}"),
            "leave packages and this folder alone".into(),
        ];
        if !self.ui.confirm("Remove the rice?", lines, false) {
            return false;
        }
        self.go_back(&name, "before uninstall", "Removed. Log out and in to finish.")
    }

    fn go_back(&mut self, name: &str, reason: &str, text: &str) -> bool {
        let Some(now) = self.take(reason) else {
            self.ui.finish(false, "Nothing was changed.");
            return false;
        };
        let ctx = &self.ctx;
        let run = |to: &str| {
            ctx.stop_services();
            snapshot::restore(ctx, to)?;
            if let Some(s) = snapshot::list(&ctx.home).iter().find(|s| s.name == to) {
                ctx.restore_session(s);
            }
            Ok(((), to.to_string()))
        };
        if self.ui.task("Putting files back", || run(name)).is_some() {
            self.ui.finish(true, text);
            return true;
        }
        let undone = self.ui.task("Undoing that", || run(&now.name)).is_some();
        self.ui.finish(false, if undone { "It failed, so nothing changed." } else { "Could not undo everything. The backups are untouched." });
        false
    }

    fn dry_run(&mut self) -> Result<bool, String> {
        let items = plan::items(&self.ctx.repo, &self.ctx.work_dir()).map_err(|e| e.to_string())?;
        let o = self.options();
        let missing = self.ctx.missing();
        println!("theme {}, clock {}, scale {}", o.theme, o.clock, o.scale);
        println!("packages to install: {}", if missing.is_empty() { "none".into() } else { missing.join(" ") });
        for i in &items {
            let there = files::exists(&self.ctx.home.join(&i.dest));
            let what = if !there { "new" } else if i.keep { "keep" } else { "replace" };
            println!("{what:8} ~/{}", i.dest);
        }
        for r in plan::removals(&self.ctx.home).iter().filter(|r| files::exists(&self.ctx.home.join(r))) {
            println!("remove   ~/{r}");
        }
        println!("Nothing was changed. Replaced and removed files go into a backup first.");
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_command_line() {
        let p = |s: &str| parse(s.split_whitespace().map(String::from));
        let f = p("install --yes --theme ember --scale 1.25").unwrap();
        assert!(f.yes && f.words == ["install"] && f.theme.as_deref() == Some("ember") && f.scale.as_deref() == Some("1.25"));
        for bad in ["--theme nope", "--scale 9", "--clock", "--what"] {
            assert!(p(bad).is_err(), "{bad}");
        }
    }
}

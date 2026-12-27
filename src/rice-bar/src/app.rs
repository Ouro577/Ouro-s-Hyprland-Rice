// Global state: status feed, workspaces, clock, theme/settings watches, panel routing, IPC.
use crate::bar::Bar;
use crate::host::Host;
use crate::panels;
use crate::theme;
use crate::ui;
use crate::util;
use gtk4 as gtk;
use gtk::{gdk, gio, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

#[derive(Default, Clone)]
pub struct Status {
    pub audio: String,
    pub audio_tooltip: String,
    pub network: String,
    pub network_tooltip: String,
    pub display: String,
    pub display_tooltip: String,
    pub bluetooth: String,
    pub spotify: String,
    pub spotify_running: bool,
    pub cover: String,
    pub track: String,
    pub repeat: String,
    pub repeat_tooltip: String,
    pub shuffle: String,
    pub shuffle_tooltip: String,
    pub battery: String,
    pub battery_icon: String,
    pub battery_tooltip: String,
    pub active_ws: i32,
    pub visible_ws: Vec<i32>,
    pub attention: Vec<i32>,
    pub wifi_signal: i32,
    pub bt_connected: i32,
    pub cover_file: Option<String>,
}

pub struct App {
    pub status: RefCell<Status>,
    pub bars: RefCell<Vec<Rc<Bar>>>,
    pub host: Rc<Host>,
    pub h24: Cell<bool>,
    launchers: Cell<(bool, bool, bool)>,
    pub media: Rc<panels::media::Media>,
    pub settings: Rc<panels::settings::Settings>,
    css: gtk::CssProvider,
    host_mon: RefCell<Option<gdk::Monitor>>,
    watches: RefCell<Vec<gio::FileMonitor>>,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}
pub fn app() -> Rc<App> {
    APP.with(|a| a.borrow().clone().expect("app"))
}

pub fn start() {
    let display = gdk::Display::default().expect("no display");
    let css = gtk::CssProvider::new();
    css.load_from_string(&theme::t().css());
    gtk::style_context_add_provider_for_display(&display, &css, gtk::STYLE_PROVIDER_PRIORITY_USER + 10);

    let host = Host::new();
    let media = panels::media::Media::new();
    let settings = panels::settings::Settings::new();
    host.add(panels::audio::Audio::new());
    host.add(panels::network::Network::new());
    host.add(panels::bluetooth::Bluetooth::new());
    host.add(settings.clone());
    host.add(panels::power::Power::new());
    host.add(media.clone());
    host.add(panels::code::Code::new());

    let a = Rc::new(App {
        status: RefCell::new(Status { visible_ws: vec![1, 2, 3, 4, 5], wifi_signal: -1, ..Default::default() }),
        bars: RefCell::new(vec![]),
        host: host.clone(),
        h24: Cell::new(read_h24()),
        launchers: Cell::new((false, false, false)),
        media,
        settings,
        css,
        host_mon: RefCell::new(None),
        watches: RefCell::new(vec![]),
    });
    APP.with(|x| *x.borrow_mut() = Some(a.clone()));
    *host.on_change.borrow_mut() = Some(Box::new(|name| {
        for b in app().bars.borrow().iter() {
            b.set_open(name)
        }
    }));

    // one bar per monitor
    let mons = display.monitors();
    rebuild_bars(&mons);
    mons.connect_items_changed(|m, _, _, _| rebuild_bars(m));

    // launcher availability
    for (i, cmd) in ["kitty", "thunar", "code"].iter().enumerate() {
        let found = glib::find_program_in_path(cmd).is_some();
        let mut l = a.launchers.get();
        match i {
            0 => l.0 = found,
            1 => l.1 = found,
            _ => l.2 = found,
        }
        a.launchers.set(l);
    }
    let (k, t, c) = a.launchers.get();
    for b in a.bars.borrow().iter() {
        b.set_launchers(k, t, c);
    }

    status_stream();
    workspace_stream();
    clock_tick();
    poll_links();
    glib::timeout_add_local(Duration::from_secs(10), || {
        poll_links();
        glib::ControlFlow::Continue
    });

    let home = util::home();
    watch(&home.join(".local/state/rice/palette.json"), || {
        let th = theme::Theme::load();
        theme::THEME.with(|t| *t.borrow_mut() = th.clone());
        app().css.load_from_string(&th.css());
        ui::redraw_all();
    });
    watch(&home.join(".config/rice/settings.json"), || {
        let a = app();
        a.h24.set(read_h24());
        a.settings.clock_changed(a.h24.get());
        clock_paint();
    });
    watch(&home.join(".config/rice/Media-Options.json"), || app().settings.media_options_changed());
}

fn rebuild_bars(mons: &gio::ListModel) {
    let a = app();
    let mut bars = a.bars.borrow_mut();
    let list: Vec<gdk::Monitor> = (0..mons.n_items()).filter_map(|i| mons.item(i).and_downcast::<gdk::Monitor>()).collect();
    bars.retain(|b| {
        let keep = list.contains(&b.monitor);
        if !keep {
            b.win.destroy();
        }
        keep
    });
    for m in &list {
        if !bars.iter().any(|b| &b.monitor == m) {
            let b = Bar::new(m);
            let (k, t, c) = a.launchers.get();
            b.set_launchers(k, t, c);
            let st = a.status.borrow();
            b.workspaces(&st);
            b.update(&st);
            b.cover.set_file(st.cover_file.as_deref());
            bars.push(b);
        }
    }
    drop(bars);
    clock_paint();
}

fn read_h24() -> bool {
    std::fs::read_to_string(util::home().join(".config/rice/settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .map(|v| v.get("time_format").and_then(|x| x.as_str()) != Some("12h"))
        .unwrap_or(true)
}

/// Watch a file by watching its directory (survives atomic replace).
fn watch(path: &std::path::Path, f: impl Fn() + 'static) {
    let dir = gio::File::for_path(path.parent().unwrap());
    let name = path.file_name().unwrap().to_owned();
    let Ok(mon) = dir.monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) else { return };
    let pending: Rc<Cell<bool>> = Rc::new(Cell::new(false));
    let f = Rc::new(f);
    mon.connect_changed(move |_, file, other, ev| {
        let hit = file.basename().as_deref() == Some(std::path::Path::new(&name))
            || other.and_then(|o| o.basename()).as_deref() == Some(std::path::Path::new(&name));
        if !hit || matches!(ev, gio::FileMonitorEvent::Deleted | gio::FileMonitorEvent::AttributeChanged) {
            return;
        }
        if pending.replace(true) {
            return;
        }
        let p = pending.clone();
        let f = f.clone();
        glib::timeout_add_local_once(Duration::from_millis(60), move || {
            p.set(false);
            f();
        });
    });
    app().watches.borrow_mut().push(mon);
}

impl App {
    pub fn toggle(&self, name: &str, mon: Option<gdk::Monitor>) {
        *self.host_mon.borrow_mut() = mon.clone();
        self.host.toggle(name, mon);
    }
    pub fn open(&self, name: &str, mon: Option<gdk::Monitor>) {
        *self.host_mon.borrow_mut() = mon.clone();
        self.host.open(name, mon);
    }
    pub fn host_monitor(&self) -> Option<gdk::Monitor> {
        self.host_mon.borrow().clone()
    }
    pub fn has_battery(&self) -> bool {
        !self.status.borrow().battery.is_empty()
    }
}

const PANELS: [&str; 7] = ["audio", "network", "bluetooth", "settings", "power", "media", "code"];

/// IPC command from the socket: "toggle <panel>", "open <panel>", "close".
pub fn ipc(cmd: &str) {
    let mut it = cmd.split_whitespace();
    let verb = it.next().unwrap_or("").to_string();
    let name = it.next().unwrap_or("").to_string();
    let page = it.next().unwrap_or("").to_string();
    if verb == "close" {
        app().host.close();
        return;
    }
    if verb == "find" {
        panels::network::show_find();
        return;
    }
    if !PANELS.contains(&name.as_str()) || !(verb == "toggle" || verb == "open") {
        return;
    }
    focused_monitor(move |mon| {
        let a = app();
        if verb == "toggle" { a.toggle(&name, mon) } else { a.open(&name, mon) }
        if name == "settings" && !page.is_empty() {
            a.settings.show_page(&page);
        }
    });
}

fn focused_monitor(f: impl FnOnce(Option<gdk::Monitor>) + 'static) {
    let a = app();
    let bars: Vec<gdk::Monitor> = a.bars.borrow().iter().map(|b| b.monitor.clone()).collect();
    if bars.len() <= 1 {
        return f(bars.into_iter().next());
    }
    util::run_then(&["hyprctl", "monitors", "-j"], move |out, _| {
        let name = serde_json::from_str::<serde_json::Value>(&out).ok().and_then(|v| {
            v.as_array()?.iter().find(|m| m.get("focused").and_then(|x| x.as_bool()) == Some(true))?.get("name")?.as_str().map(String::from)
        });
        let m = bars.iter().find(|m| m.connector().map(|c| c.to_string()) == name).cloned().or(bars.first().cloned());
        f(m)
    });
}

// ---------- status feed ----------
fn status_stream() {
    util::stream_lines(&["rice-status", "--watch"], apply_state, || {
        glib::timeout_add_local_once(Duration::from_secs(1), status_stream);
    });
}

fn apply_state(line: &str) {
    if !line.starts_with('{') {
        return;
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
        eprintln!("rice-bar: status JSON: {line}");
        return;
    };
    let a = app();
    let old_cover;
    {
        let mut s = a.status.borrow_mut();
        old_cover = s.cover.clone();
        macro_rules! take {
            ($($f:ident),*) => { $( if let Some(x) = v.get(stringify!($f)).and_then(|x| x.as_str()) { s.$f = x.to_string(); } )* };
        }
        take!(audio, audio_tooltip, network, network_tooltip, display, display_tooltip, bluetooth, spotify, cover, track,
              repeat, repeat_tooltip, shuffle, shuffle_tooltip, battery, battery_icon, battery_tooltip);
        if let Some(b) = v.get("spotify_running").and_then(|x| x.as_bool()) {
            s.spotify_running = b;
        }
    }
    let st = a.status.borrow().clone();
    for b in a.bars.borrow().iter() {
        b.update(&st);
    }
    a.media.update(&st);
    if st.cover != old_cover {
        load_cover(st.cover.clone());
    }
}

fn set_cover_file(path: Option<String>) {
    let a = app();
    a.status.borrow_mut().cover_file = path.clone();
    for b in a.bars.borrow().iter() {
        b.cover.set_file(path.as_deref());
    }
    a.media.set_cover(path.as_deref());
}

fn load_cover(url: String) {
    if url.is_empty() {
        return set_cover_file(None);
    }
    if !url.contains("://") || url.starts_with("file://") {
        let p = url.trim_start_matches("file://").to_string();
        return set_cover_file(Some(p));
    }
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    let dir = util::runtime_dir().join("rice-bar-covers");
    let _ = std::fs::create_dir_all(&dir);
    let file = dir.join(format!("{:016x}", h.finish()));
    let fs = file.to_string_lossy().into_owned();
    if file.exists() {
        return set_cover_file(Some(fs));
    }
    // keep the cache small: drop older covers
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let tmp = format!("{fs}.part");
    let (t2, u2) = (tmp.clone(), url.clone());
    util::run_then(&["curl", "-sfL", "--max-time", "10", "-o", &t2, &u2], move |_, ok| {
        if ok && std::fs::rename(&tmp, &fs).is_ok() && app().status.borrow().cover == url {
            set_cover_file(Some(fs));
        }
    });
}

fn workspace_stream() {
    util::stream_lines(
        &["rice-workspace", "--stream"],
        |line| {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
                eprintln!("rice-bar: workspace JSON: {line}");
                return;
            };
            let a = app();
            {
                let mut s = a.status.borrow_mut();
                s.active_ws = v.get("active").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                let ints = |k: &str| v.get(k).and_then(|x| x.as_array()).map(|a| a.iter().filter_map(|i| i.as_i64()).map(|i| i as i32).collect::<Vec<_>>());
                s.visible_ws = ints("visible").unwrap_or_else(|| vec![1, 2, 3, 4, 5]);
                s.attention = ints("attention").unwrap_or_default();
            }
            let st = a.status.borrow().clone();
            for b in a.bars.borrow().iter() {
                b.workspaces(&st);
            }
        },
        || {
            glib::timeout_add_local_once(Duration::from_secs(1), workspace_stream);
        },
    );
}

// ---------- clock ----------
fn clock_paint() {
    let Ok(dt) = glib::DateTime::now_local() else { return };
    let a = app();
    for b in a.bars.borrow().iter() {
        b.tick(&dt, a.h24.get());
    }
}
fn clock_tick() {
    clock_paint();
    let us = glib::real_time() % 1_000_000;
    let wait = (1_000_000 - us) / 1000 + 2;
    glib::timeout_add_local_once(Duration::from_millis(wait as u64), clock_tick);
}

// ---------- live connection glyphs (Wi-Fi strength, BT connected) over D-Bus ----------
fn poll_links() {
    glib::spawn_future_local(async {
        let sig = crate::dbus::active_wifi_strength().await;
        let bt = crate::dbus::bt_connected_count().await;
        let a = app();
        {
            let mut s = a.status.borrow_mut();
            s.wifi_signal = sig;
            s.bt_connected = bt;
        }
        let st = a.status.borrow().clone();
        for b in a.bars.borrow().iter() {
            b.update(&st);
        }
    });
}

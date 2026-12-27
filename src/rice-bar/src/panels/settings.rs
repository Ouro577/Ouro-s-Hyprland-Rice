// Quick settings: brightness, night light, power mode, tools; theme, cursor and bar options on sub-pages.
use crate::app::app;
use crate::host::{header, Panel};
use crate::theme::Rgba;
use crate::ui::{self, IconButton, Row, Segmented, Slider, Switch, Tip};
use crate::util;
use gtk4 as gtk;
use gtk::{glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

pub struct Settings {
    root: gtk::Stack,
    theme_row: Rc<Row>,
    cursor_row: Rc<Row>,
    theme_names: RefCell<Vec<(String, String)>>,
    bright: Rc<Slider>,
    night_row: Rc<Row>,
    night_sw: Rc<Switch>,
    night_strength: Rc<Slider>,
    power_sec: gtk::Box,
    power_seg: Rc<Segmented>,
    theme_box: gtk::Box,
    theme_sig: RefCell<String>,
    chips: RefCell<Vec<(String, Rc<Cell<u8>>, gtk::DrawingArea, gtk::Label)>>,
    cursor_box: gtk::Box,
    cursor_sig: RefCell<String>,
    cursor_tiles: RefCell<Vec<(String, gtk::Box)>>,
    cursor_seg: Rc<Segmented>,
    cursor_busy: Cell<bool>,
    huge_clicks: Cell<(u8, f64)>, // (clicks in a row, time of the last one)
    clock_seg: Rc<Segmented>,
    spotify_sw: Rc<Switch>,
    browser_sw: Rc<Switch>,
    night: Cell<bool>,
    profile: RefCell<String>,
    profile_pending: Cell<bool>,
    profile_check: RefCell<Option<glib::SourceId>>,
    theme: RefCell<String>,
    theme_busy: RefCell<String>,
    spotify: Cell<bool>,
    browser: Cell<bool>,
}

fn launch(args: &[&str]) {
    app().host.close();
    util::spawn(args);
}

impl Settings {
    pub fn new() -> Rc<Settings> {
        Rc::new_cyclic(|w: &Weak<Settings>| {
            let stack = gtk::Stack::new();
            stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
            stack.set_transition_duration(220);
            stack.set_interpolate_size(true);
            stack.set_vhomogeneous(false);
            stack.set_hhomogeneous(true);
            let root = ui::vbox(8);
            stack.add_named(&root, Some("main"));
            root.append(&header("Quick settings").root);
            // sub-page: back button + title, returns the box to fill
            let page = |name: &str, title: &str| {
                let p = ui::vbox(8);
                let head = ui::hbox(6);
                head.set_size_request(-1, 28);
                let ww = w.clone();
                let back = IconButton::new("\u{F0141}", 28, 16, move || {
                    if let Some(s) = ww.upgrade() {
                        s.show_page("main");
                    }
                });
                head.append(&back.root);
                head.append(&ui::label(title, &["ptitle"]));
                p.append(&head);
                stack.add_named(&p, Some(name));
                p
            };
            let link = |glyph: &str, title: &str, name: &'static str| {
                let row = Row::new(glyph, title, false);
                row.set_chevron(true);
                let ww = w.clone();
                row.on_click(move || {
                    if let Some(s) = ww.upgrade() {
                        s.show_page(name);
                    }
                });
                row
            };

            let disp = ui::section("Display");
            let bright = Slider::new("\u{F00DF}", true);
            bright.root.set_visible(false);
            bright.on_moved(|v| {
                let v = v.max(1);
                util::spawn(&["brightnessctl", "-q", "set", &format!("{v}%")]);
            });
            disp.list.append(&bright.root);
            let night_row = Row::new("\u{F0594}", "Night light", false);
            let night_sw = Switch::new(false);
            night_row.add_trailing(&night_sw.area);
            let ww = w.clone();
            night_row.on_click(move || {
                if let Some(s) = ww.upgrade() {
                    s.set_night(!s.night.get())
                }
            });
            let ww = w.clone();
            night_sw.on_toggled(move |v| {
                if let Some(s) = ww.upgrade() {
                    s.set_night(v)
                }
            });
            disp.list.append(&night_row.root);
            let night_strength = Slider::new("", false);
            night_strength.on_moved(|v| util::spawn(&["rice-night-mode", "strength", &v.to_string()]));
            disp.list.append(&night_strength.root);
            root.append(&disp.root);

            let pm = ui::section("Power mode");
            let power_seg = Segmented::new(&[("Saver", "power-saver"), ("Balanced", "balanced"), ("Performance", "performance")]);
            let ww = w.clone();
            power_seg.on_picked(move |v| {
                let Some(s) = ww.upgrade() else { return };
                *s.profile.borrow_mut() = v.to_string();
                s.power_seg.set(v);
                s.profile_pending.set(true);
                if let Some(id) = s.profile_check.borrow_mut().take() {
                    id.remove();
                }
                let cmd = format!("rice-profile-{}", match v {
                    "power-saver" => "saver",
                    "balanced" => "balanced",
                    _ => "fast",
                });
                let w2 = Rc::downgrade(&s);
                // tlp-pd reports the new profile ~1s late: keep the optimistic value, re-read after 2s
                util::run_then(&[&cmd], move |_, _| {
                    let Some(s) = w2.upgrade() else { return };
                    let w3 = Rc::downgrade(&s);
                    *s.profile_check.borrow_mut() = Some(glib::timeout_add_local_once(Duration::from_secs(2), move || {
                        if let Some(s) = w3.upgrade() {
                            s.profile_check.borrow_mut().take();
                            s.profile_pending.set(false);
                            s.read_profile();
                        }
                    }));
                });
            });
            pm.list.append(&power_seg.root);
            root.append(&pm.root);

            let looks = ui::section("Customize");
            let theme_row = link("\u{F03D8}", "Theme", "theme");
            let cursor_row = link("\u{F01C0}", "Cursor", "cursor");
            let bar_row = link("\u{F0954}", "Clock and media", "bar");
            theme_row.root.set_visible(false);
            cursor_row.root.set_visible(false);
            for r in [&theme_row, &cursor_row, &bar_row] {
                looks.list.append(&r.root);
            }
            root.append(&looks.root);

            let theme_box = ui::vbox(6);
            theme_box.set_margin_start(2);
            page("theme", "Theme").append(&theme_box);

            let cu = page("cursor", "Cursor");
            let cursor_box = ui::vbox(4);
            cu.append(&cursor_box);
            let cursor_seg = Segmented::new(&[("Small", "24"), ("Medium", "28"), ("Large", "32"), ("Huge", "40")]);
            let ww = w.clone();
            cursor_seg.on_picked(move |v| {
                let Some(s) = ww.upgrade() else { return };
                // Joke: five quick clicks on Huge make the cursor half the screen tall.
                let now = glib::monotonic_time() as f64 / 1e6;
                let (n, last) = s.huge_clicks.get();
                let n = if v != "40" { 0 } else if now - last < 1.0 { n.saturating_add(1) } else { 1 };
                s.huge_clicks.set((n, now));
                match n {
                    0 | 1 => s.set_cursor("size", v),
                    5 => util::spawn(&["rice-cursor", "giant"]),
                    _ => {}
                }
            });
            let size = ui::section("Size");
            size.list.append(&cursor_seg.root);
            cu.append(&size.root);

            let bar = page("bar", "Clock and media");

            let cl = ui::section("Clock");
            let clock_seg = Segmented::new(&[("24-hour", "24h"), ("12-hour", "12h")]);
            let ww = w.clone();
            clock_seg.on_picked(move |v| {
                if let Some(s) = ww.upgrade() {
                    s.clock_seg.set(v);
                    util::spawn(&[if v == "12h" { "rice-clock-12" } else { "rice-clock-24" }]);
                }
            });
            cl.list.append(&clock_seg.root);
            bar.append(&cl.root);

            let md = ui::section("Media in the bar");
            let spotify_row = Row::new("\u{F04C7}", "Spotify app", false);
            let spotify_sw = Switch::new(true);
            spotify_row.add_trailing(&spotify_sw.area);
            let browser_row = Row::new("\u{F059F}", "Browser players", false);
            let browser_sw = Switch::new(false);
            browser_row.add_trailing(&browser_sw.area);
            let ww = w.clone();
            let set_sp = move |v: bool| {
                if let Some(s) = ww.upgrade() {
                    s.spotify.set(v);
                    s.spotify_sw.set(v);
                    util::spawn(&[if v { "rice-spotify-on" } else { "rice-spotify-off" }]);
                }
            };
            let ww = w.clone();
            let set_br = move |v: bool| {
                if let Some(s) = ww.upgrade() {
                    s.browser.set(v);
                    s.browser_sw.set(v);
                    util::spawn(&[if v { "rice-browser-on" } else { "rice-browser-off" }]);
                }
            };
            let (a, ww) = (set_sp.clone(), w.clone());
            spotify_row.on_click(move || {
                if let Some(s) = ww.upgrade() {
                    a(!s.spotify.get())
                }
            });
            spotify_sw.on_toggled(set_sp);
            let (b, ww) = (set_br.clone(), w.clone());
            browser_row.on_click(move || {
                if let Some(s) = ww.upgrade() {
                    b(!s.browser.get())
                }
            });
            browser_sw.on_toggled(set_br);
            md.list.append(&spotify_row.root);
            md.list.append(&browser_row.root);
            bar.append(&md.root);

            root.append(&ui::divider());
            let tools = ui::hbox(4);
            tools.set_homogeneous(true);
            for (glyph, name, cmd) in [
                ("\u{F0349}", "Search", "rice-command-palette"),
                ("\u{F0128}", "Monitor", "rice-system-monitor"),
                ("\u{F0493}", "Config", "rice-desktop-config"),
                ("\u{F02D7}", "Tutorial", "rice-tutorial"),
            ] {
                let tile = ui::vbox(6);
                tile.add_css_class("tile");
                tile.set_size_request(-1, 56);
                let col = ui::vbox(6);
                col.set_valign(gtk::Align::Center);
                col.set_vexpand(true);
                col.append(&ui::icon(glyph, 16));
                let l = ui::label(name, &["s11", "muted"]);
                l.set_halign(gtk::Align::Center);
                col.append(&l);
                tile.append(&col);
                ui::clickable(&tile, false, move |_| launch(&[cmd]));
                tools.append(&tile);
            }
            root.append(&tools);

            Settings {
                root: stack,
                theme_row,
                cursor_row,
                theme_names: RefCell::new(vec![]),
                bright,
                night_row,
                night_sw,
                night_strength,
                power_sec: pm.root,
                power_seg,
                theme_box,
                theme_sig: RefCell::new(String::new()),
                chips: RefCell::new(vec![]),
                cursor_box,
                cursor_sig: RefCell::new(String::new()),
                cursor_tiles: RefCell::new(vec![]),
                cursor_seg,
                cursor_busy: Cell::new(false),
                huge_clicks: Cell::new((0, 0.0)),
                clock_seg,
                spotify_sw,
                browser_sw,
                night: Cell::new(false),
                profile: RefCell::new(String::new()),
                profile_pending: Cell::new(false),
                profile_check: RefCell::new(None),
                theme: RefCell::new(String::new()),
                theme_busy: RefCell::new(String::new()),
                spotify: Cell::new(true),
                browser: Cell::new(false),
            }
        })
        .init()
    }

    fn init(self: Rc<Self>) -> Rc<Self> {
        self.clock_seg.set(if app_h24() { "24h" } else { "12h" });
        self.media_options_changed();
        self.render_night();
        self
    }

    pub fn show_page(&self, name: &str) {
        if self.root.child_by_name(name).is_some() {
            self.root.set_visible_child_name(name);
        }
    }

    pub fn clock_changed(&self, h24: bool) {
        self.clock_seg.set(if h24 { "24h" } else { "12h" });
    }

    pub fn media_options_changed(&self) {
        let v: serde_json::Value = std::fs::read_to_string(util::home().join(".config/rice/Media-Options.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        self.spotify.set(v.get("desktop_spotify").and_then(|x| x.as_bool()) != Some(false));
        self.browser.set(v.get("browser_media").and_then(|x| x.as_bool()) == Some(true));
        self.spotify_sw.set(self.spotify.get());
        self.browser_sw.set(self.browser.get());
    }

    fn set_night(&self, v: bool) {
        self.night.set(v);
        self.render_night();
        util::spawn(&["rice-night-mode", if v { "on" } else { "off" }]);
    }

    fn render_night(&self) {
        let v = self.night.get();
        self.night_row.set_selected(v);
        self.night_row.set_detail(if v { "Warmer colours, easier at night" } else { "Off" });
        self.night_sw.set(v);
        self.night_strength.root.set_visible(v);
    }

    fn read_profile(self: &Rc<Self>) {
        let w = Rc::downgrade(self);
        util::run_then(&["rice-profile-current"], move |out, _| {
            let Some(s) = w.upgrade() else { return };
            if !s.profile_pending.get() {
                let p = out.lines().last().unwrap_or("").trim().to_string();
                s.power_seg.set(&p);
                *s.profile.borrow_mut() = p;
            }
        });
    }

    fn read_theme(self: &Rc<Self>) {
        let w = Rc::downgrade(self);
        util::run_then(&["rice-theme", "status"], move |out, _| {
            let Some(s) = w.upgrade() else { return };
            for line in out.lines() {
                if let Ok(d) = serde_json::from_str::<serde_json::Value>(line) {
                    *s.theme.borrow_mut() = d["selected"].as_str().unwrap_or("").to_string();
                    s.build_themes(d["themes"].as_array().cloned().unwrap_or_default());
                }
            }
            s.render_themes();
        });
    }

    fn build_themes(self: &Rc<Self>, themes: Vec<serde_json::Value>) {
        let sig = serde_json::to_string(&themes).unwrap_or_default();
        if *self.theme_sig.borrow() == sig {
            return;
        }
        *self.theme_sig.borrow_mut() = sig;
        while let Some(c) = self.theme_box.first_child() {
            self.theme_box.remove(&c);
        }
        self.theme_row.root.set_visible(!themes.is_empty());
        *self.theme_names.borrow_mut() = themes
            .iter()
            .map(|t| (t["id"].as_str().unwrap_or("").to_string(), t["name"].as_str().unwrap_or("").to_string()))
            .collect();
        let mut chips = vec![];
        let mut line = ui::hbox(6);
        for (i, t) in themes.iter().enumerate() {
            if i % 8 == 0 {
                line = ui::hbox(6);
                self.theme_box.append(&line);
            }
            let id = t["id"].as_str().unwrap_or("").to_string();
            let col = |k: &str, d: &str| t[k].as_str().and_then(Rgba::parse).unwrap_or_else(|| Rgba::parse(d).unwrap());
            let ring = Rc::new(Cell::new(0u8));
            let wall = id == "wallpaper";
            let area = ui::chip(col("background", "#222222"), if wall { None } else { Some(col("accent", "#888888")) }, ring.clone());
            let ov = gtk::Overlay::new();
            ov.set_child(Some(&area));
            let fgc = col("foreground", "#ffffff");
            let glyph = ui::icon(if wall { "\u{F02E9}" } else { "" }, if wall { 12 } else { 14 });
            glyph.set_visible(wall);
            glyph.set_can_target(false);
            // per-chip ink colour (theme foreground) via a tiny dedicated provider
            let prov = gtk::CssProvider::new();
            prov.load_from_string(&format!("label {{ color: {}; }}", fgc.css()));
            #[allow(deprecated)]
            glyph.style_context().add_provider(&prov, gtk::STYLE_PROVIDER_PRIORITY_USER + 20);
            ov.add_overlay(&glyph);
            let tip = Tip::attach(&ov, "center", true);
            let desc = t["description"].as_str().unwrap_or("");
            tip.set_text(&format!("{}{}", t["name"].as_str().unwrap_or(""), if desc.is_empty() { String::new() } else { format!(" · {desc}") }));
            let m = gtk::EventControllerMotion::new();
            let (r1, r2, a1, a2) = (ring.clone(), ring.clone(), area.clone(), area.clone());
            m.connect_enter(move |_, _, _| {
                if r1.get() == 0 {
                    r1.set(1);
                    a1.queue_draw();
                }
            });
            m.connect_leave(move |_| {
                if r2.get() == 1 {
                    r2.set(0);
                    a2.queue_draw();
                }
            });
            ov.add_controller(m);
            let w = Rc::downgrade(self);
            let tid = id.clone();
            ui::clickable(&ov, false, move |_| {
                let Some(s) = w.upgrade() else { return };
                if !s.theme_busy.borrow().is_empty() || *s.theme.borrow() == tid {
                    return;
                }
                *s.theme_busy.borrow_mut() = tid.clone();
                s.render_themes();
                let w2 = Rc::downgrade(&s);
                util::run_then(&["rice-theme", "set", &tid], move |_, _| {
                    if let Some(s) = w2.upgrade() {
                        s.theme_busy.borrow_mut().clear();
                        s.read_theme();
                    }
                });
            });
            line.append(&ov);
            chips.push((id, ring, area, glyph));
        }
        *self.chips.borrow_mut() = chips;
    }

    /// `rice-cursor set <theme>` / `rice-cursor size <n>`; one change at a time.
    fn set_cursor(self: &Rc<Self>, what: &str, value: &str) {
        if self.cursor_busy.replace(true) {
            return;
        }
        if what == "size" {
            self.cursor_seg.set(value);
        } else {
            self.mark_cursor(value);
        }
        let w = Rc::downgrade(self);
        util::run_then(&["rice-cursor", what, value], move |_, _| {
            if let Some(s) = w.upgrade() {
                s.cursor_busy.set(false);
                s.read_cursor();
            }
        });
    }

    fn mark_cursor(&self, cur: &str) {
        for (id, tile) in self.cursor_tiles.borrow().iter() {
            ui::set_class(tile, "current", id == cur);
        }
    }

    fn read_cursor(self: &Rc<Self>) {
        let w = Rc::downgrade(self);
        util::run_then(&["rice-cursor", "status"], move |out, _| {
            let Some(s) = w.upgrade() else { return };
            if s.cursor_busy.get() {
                return;
            }
            let Ok(d) = serde_json::from_str::<serde_json::Value>(out.trim()) else { return };
            let themes = d["themes"].as_array().cloned().unwrap_or_default();
            let name = themes.iter().find(|t| t["id"] == d["theme"]).and_then(|t| t["name"].as_str()).unwrap_or("");
            s.cursor_row.set_trailing_text(name);
            s.build_cursors(themes);
            s.mark_cursor(d["theme"].as_str().unwrap_or(""));
            s.cursor_seg.set(&d["size"].to_string());
        });
    }

    fn build_cursors(self: &Rc<Self>, themes: Vec<serde_json::Value>) {
        let sig = serde_json::to_string(&themes).unwrap_or_default();
        if *self.cursor_sig.borrow() == sig {
            return;
        }
        *self.cursor_sig.borrow_mut() = sig;
        while let Some(c) = self.cursor_box.first_child() {
            self.cursor_box.remove(&c);
        }
        self.cursor_row.root.set_visible(!themes.is_empty());
        let mut tiles = vec![];
        let mut line = ui::hbox(4);
        for (i, t) in themes.iter().enumerate() {
            if i % 7 == 0 {
                line = ui::hbox(4);
                self.cursor_box.append(&line);
            }
            let id = t["id"].as_str().unwrap_or("").to_string();
            let tile = ui::vbox(0);
            tile.add_css_class("tile");
            tile.set_size_request(40, 40);
            let img = gtk::Image::from_file(t["preview"].as_str().unwrap_or(""));
            img.set_pixel_size(24);
            img.set_vexpand(true);
            tile.append(&img);
            let tip = Tip::attach(&tile, "center", true);
            tip.set_text(t["name"].as_str().unwrap_or(&id));
            let w = Rc::downgrade(self);
            let tid = id.clone();
            ui::clickable(&tile, false, move |_| {
                if let Some(s) = w.upgrade() {
                    s.set_cursor("set", &tid);
                }
            });
            line.append(&tile);
            tiles.push((id, tile));
        }
        *self.cursor_tiles.borrow_mut() = tiles;
    }

    fn render_themes(&self) {
        let cur = self.theme.borrow().clone();
        let busy = self.theme_busy.borrow().clone();
        let names = self.theme_names.borrow();
        self.theme_row.set_trailing_text(names.iter().find(|(id, _)| *id == cur).map_or("", |(_, n)| n.as_str()));
        for (id, ring, area, glyph) in self.chips.borrow().iter() {
            let r = if *id == cur { 2 } else if ring.get() == 1 { 1 } else { 0 };
            ring.set(r);
            area.queue_draw();
            let wall = id == "wallpaper";
            let b = *id == busy;
            glyph.set_text(if b { "\u{F0450}" } else if wall { "\u{F02E9}" } else { "" });
            ui::set_class(glyph, "spin", b);
            glyph.set_visible(b || wall);
        }
    }
}

fn app_h24() -> bool {
    std::fs::read_to_string(util::home().join(".config/rice/settings.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .map(|v| v.get("time_format").and_then(|x| x.as_str()) != Some("12h"))
        .unwrap_or(true)
}

impl Panel for Settings {
    fn name(&self) -> &'static str {
        "settings"
    }
    fn width(&self) -> i32 {
        336
    }
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }
    fn back(self: Rc<Self>) -> bool {
        if self.root.visible_child_name().as_deref() == Some("main") {
            return false;
        }
        self.show_page("main");
        true
    }
    fn opened(self: Rc<Self>) {
        self.root.set_transition_type(gtk::StackTransitionType::None);
        self.show_page("main");
        self.root.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
        self.power_sec.set_visible(app().has_battery());
        let w = Rc::downgrade(&self);
        util::run_then(&["rice-brightness-current"], move |out, _| {
            let Some(s) = w.upgrade() else { return };
            if let Ok(v) = out.trim().parse::<f64>() {
                if v > 0.0 {
                    s.bright.set(v, 100.0, false);
                    s.bright.root.set_visible(true);
                }
            }
        });
        let w = Rc::downgrade(&self);
        util::run_then(&["rice-night-mode", "status"], move |out, _| {
            let Some(s) = w.upgrade() else { return };
            let mut it = out.trim().split(' ');
            s.night.set(it.next() == Some("on"));
            if let Some(v) = it.next().and_then(|x| x.parse::<f64>().ok()) {
                s.night_strength.set(v, 100.0, false);
            }
            s.render_night();
        });
        self.read_profile();
        self.read_theme();
        self.read_cursor();
    }
}

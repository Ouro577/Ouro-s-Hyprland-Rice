// The top bar: workspaces | launchers, clock + lesson
// countdown | now playing, status buttons | battery | settings, session.
use crate::app::{app, Status};
use crate::theme::BAR_H;
use crate::ui::{self, BarButton, BarOpts, Cover};
use crate::util;
use gtk4 as gtk;
use gtk::{gdk, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

// ---- lesson timetable: ~/.config/rice/timetable.json, see docs/bar.md ----
#[derive(Default)]
struct Timetable {
    /// Start and end of each lesson, in seconds of the day.
    times: Vec<(i64, i64)>,
    /// Lessons per day, 0 = Sunday. "" is a free slot.
    days: [Vec<String>; 7],
}

impl Timetable {
    fn parse(text: &str) -> Option<Timetable> {
        let v: serde_json::Value = serde_json::from_str(text).ok()?;
        let clock = |v: &serde_json::Value| -> Option<i64> {
            let (h, m) = v.as_str()?.split_once(':')?;
            Some(h.parse::<i64>().ok()? * 3600 + m.parse::<i64>().ok()? * 60)
        };
        let times = v.get("times")?.as_array()?.iter().map(|t| Some((clock(t.get(0)?)?, clock(t.get(1)?)?))).collect::<Option<_>>()?;
        let days = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"].map(|d| {
            let list = v.get(d).and_then(|d| d.as_array());
            list.map_or(vec![], |l| l.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect())
        });
        Some(Timetable { times, days })
    }

    /// (a lesson is running, its name, "m:ss" left) for the current or next lesson.
    fn countdown(&self, day: usize, now: i64) -> Option<(bool, &str, String)> {
        let lessons = self.times.iter().zip(&self.days[day % 7]).filter(|(_, name)| !name.is_empty());
        let (&(start, end), name) = lessons.into_iter().find(|((_, end), _)| now < *end)?;
        let left = if now < start { start } else { end } - now;
        let (h, m, s) = (left / 3600, left % 3600 / 60, left % 60);
        let text = if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") };
        Some((now >= start, name, text))
    }
}

fn timetable() -> &'static Timetable {
    static TABLE: std::sync::OnceLock<Timetable> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let Ok(text) = std::fs::read_to_string(util::home_str(".config/rice/timetable.json")) else { return Timetable::default() };
        Timetable::parse(&text).unwrap_or_else(|| {
            eprintln!("timetable.json is not valid, see docs/bar.md");
            Timetable::default()
        })
    })
}

pub struct Bar {
    pub win: gtk::Window,
    pub monitor: gdk::Monitor,
    ws_box: gtk::Box,
    ws: RefCell<Vec<(i32, Rc<BarButton>)>>,
    ws_ids: RefCell<Vec<i32>>,
    term: Rc<BarButton>,
    files: Rc<BarButton>,
    code: Rc<BarButton>,
    clock: Rc<BarButton>,
    lesson_rule: gtk::Box,
    lesson: Rc<BarButton>,
    media_rule: gtk::Box,
    media: gtk::Box,
    pub cover_btn: Rc<BarButton>,
    pub cover: Rc<Cover>,
    shuffle: Rc<BarButton>,
    play: Rc<BarButton>,
    repeat: Rc<BarButton>,
    display: Rc<BarButton>,
    bt: Rc<BarButton>,
    net: Rc<BarButton>,
    audio: Rc<BarButton>,
    battery: Rc<BarButton>,
    settings: Rc<BarButton>,
    power: Rc<BarButton>,
    burst: Cell<u32>,
    burst_left: Cell<bool>,
    burst_timer: RefCell<Option<glib::SourceId>>,
}

fn btn(o: BarOpts) -> Rc<BarButton> {
    BarButton::new(o)
}

impl Bar {
    pub fn new(monitor: &gdk::Monitor) -> Rc<Bar> {
        let win = gtk::Window::new();
        win.add_css_class("rb");
        win.set_decorated(false);
        win.init_layer_shell();
        let test = std::env::var_os("RICE_BAR_TEST").is_some();
        win.set_layer(if test { Layer::Overlay } else { Layer::Top });
        win.set_namespace(Some("rice-bar"));
        win.set_monitor(Some(monitor));
        win.set_anchor(Edge::Top, true);
        win.set_anchor(Edge::Left, true);
        win.set_anchor(Edge::Right, true);
        win.set_exclusive_zone(if test { 0 } else { BAR_H });
        win.set_keyboard_mode(KeyboardMode::None);
        win.set_default_size(-1, BAR_H);

        let bg = gtk::CenterBox::new();
        bg.add_css_class("barbg");
        bg.set_size_request(-1, BAR_H);

        // left
        let left = ui::hbox(4);
        left.set_margin_start(12);
        left.set_valign(gtk::Align::Center);
        let ws_box = ui::hbox(4);
        left.append(&ws_box);
        left.append(&ui::rule());
        let term = btn(BarOpts { icon: "\u{F018D}", align: "left", ..Default::default() });
        term.set_hint("Terminal");
        term.on_click(|_| util::spawn(&["rice-terminal"]));
        let files = btn(BarOpts { icon: "\u{F024B}", align: "left", ..Default::default() });
        files.set_hint("Files");
        files.on_click(|_| util::spawn(&["rice-files"]));
        let code = btn(BarOpts { icon: "\u{F0A1E}", align: "left", ..Default::default() });
        code.set_hint("VS Code · click: projects · middle: open folder · right: focus window");
        let mon = monitor.clone();
        code.on_click(move |b| match b {
            2 => util::spawn(&["rice-vscode-folder"]),
            3 => util::spawn(&["rice-vscode-focus"]),
            _ => app().toggle("code", Some(mon.clone())),
        });
        for b in [&term, &files, &code] {
            b.root.set_visible(false);
            left.append(&b.root);
        }

        // centre
        let centre = ui::hbox(4);
        centre.set_valign(gtk::Align::Center);
        let clock = btn(BarOpts { tabular: true, interactive: false, ..Default::default() });
        let lesson_rule = ui::rule();
        let lesson = btn(BarOpts { tabular: true, interactive: false, ..Default::default() });
        lesson.set_muted(true);
        let media_rule = ui::rule();
        let media = ui::hbox(0);
        let cover_btn = btn(BarOpts { pad: 4, ..Default::default() });
        cover_btn.root.set_size_request(28, 28);
        let cover = Cover::new(20, 4.0);
        cover_btn.root.first_child().unwrap().downcast::<gtk::Box>().unwrap().append(&cover.area);
        cover_btn.set_hint("Now playing");
        let shuffle = btn(BarOpts { icon_size: 14, pad: 6, ..Default::default() });
        shuffle.on_click(|_| util::spawn(&["rice-media", "shuffle"]));
        let prev = btn(BarOpts { icon: "\u{F04AE}", pad: 6, ..Default::default() });
        prev.set_hint("Previous");
        prev.on_click(|_| util::spawn(&["rice-media", "previous"]));
        let play = btn(BarOpts { icon: "\u{F040A}", icon_size: 20, pad: 6, ..Default::default() });
        play.set_hint("Play / pause · scroll: player volume");
        play.on_wheel(|d| util::spawn(&["rice-media", if d > 0.0 { "up" } else { "down" }]));
        let next = btn(BarOpts { icon: "\u{F04AD}", pad: 6, ..Default::default() });
        next.set_hint("Next");
        next.on_click(|_| util::spawn(&["rice-media", "next"]));
        let repeat = btn(BarOpts { icon_size: 14, pad: 6, ..Default::default() });
        repeat.on_click(|_| util::spawn(&["rice-media", "repeat"]));
        for b in [&cover_btn, &shuffle, &prev, &play, &next, &repeat] {
            media.append(&b.root);
        }
        centre.append(&clock.root);
        centre.append(&lesson_rule);
        centre.append(&lesson.root);
        centre.append(&media_rule);
        centre.append(&media);

        // right
        let right = ui::hbox(4);
        right.set_margin_end(12);
        right.set_valign(gtk::Align::Center);
        let display = btn(BarOpts { align: "right", ..Default::default() });
        display.on_click(|_| util::spawn(&["desktop-panel", "display"]));
        let bt = btn(BarOpts { align: "right", ..Default::default() });
        let net = btn(BarOpts { align: "right", bars: true, ..Default::default() });
        let audio = btn(BarOpts { icon: "\u{F057E}", tabular: true, align: "right", ..Default::default() });
        audio.set_hint("Sound · scroll: volume · middle-click: mute");
        audio.on_wheel(|d| {
            let dm = util::home_str(".local/bin/desktop-menu");
            util::spawn(&[&dm, "audio", if d > 0.0 { "up" } else { "down" }])
        });
        let battery = btn(BarOpts { tabular: true, interactive: false, align: "right", ..Default::default() });
        let settings = btn(BarOpts { icon: "\u{F0493}", align: "right", ..Default::default() });
        settings.set_hint("Quick settings");
        let power = btn(BarOpts { icon: "\u{F0425}", align: "right", ..Default::default() });
        power.set_hint("Session");
        for b in [&display, &bt, &net, &audio, &battery] {
            right.append(&b.root);
        }
        right.append(&ui::rule());
        right.append(&settings.root);
        right.append(&power.root);

        bg.set_start_widget(Some(&left));
        bg.set_center_widget(Some(&centre));
        bg.set_end_widget(Some(&right));
        win.set_child(Some(&bg));

        let bar = Rc::new(Bar {
            win,
            monitor: monitor.clone(),
            ws_box,
            ws: RefCell::new(vec![]),
            ws_ids: RefCell::new(vec![]),
            term,
            files,
            code,
            clock,
            lesson_rule,
            lesson,
            media_rule,
            media,
            cover_btn,
            cover,
            shuffle,
            play,
            repeat,
            display,
            bt,
            net,
            audio,
            battery,
            settings,
            power,
            burst: Cell::new(0),
            burst_left: Cell::new(false),
            burst_timer: RefCell::new(None),
        });

        let m = monitor.clone();
        bar.cover_btn.on_click(move |_| app().toggle("media", Some(m.clone())));
        let m = monitor.clone();
        bar.play.on_click(move |b| {
            if b == 3 {
                app().toggle("media", Some(m.clone()))
            } else {
                util::spawn(&["rice-media", "toggle"])
            }
        });
        let m = monitor.clone();
        bar.bt.on_click(move |_| app().toggle("bluetooth", Some(m.clone())));
        let m = monitor.clone();
        bar.net.on_click(move |_| app().toggle("network", Some(m.clone())));
        let m = monitor.clone();
        bar.audio.on_click(move |b| {
            if b == 2 {
                util::spawn(&["wpctl", "set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
            } else {
                app().toggle("audio", Some(m.clone()))
            }
        });
        let m = monitor.clone();
        bar.settings.on_click(move |_| app().toggle("settings", Some(m.clone())));
        let w = Rc::downgrade(&bar);
        bar.power.on_click(move |b| {
            let Some(bar) = w.upgrade() else { return };
            // Every click feeds the pattern detector; only a lone left click opens the panel.
            util::spawn(&["power-click", if b == 3 { "R" } else if b == 2 { "M" } else { "L" }]);
            bar.burst.set(bar.burst.get() + 1);
            bar.burst_left.set(b == 1);
            if let Some(id) = bar.burst_timer.borrow_mut().take() {
                id.remove();
            }
            let w2 = Rc::downgrade(&bar);
            *bar.burst_timer.borrow_mut() = Some(glib::timeout_add_local_once(Duration::from_millis(350), move || {
                if let Some(bar) = w2.upgrade() {
                    bar.burst_timer.borrow_mut().take();
                    if bar.burst.get() == 1 && bar.burst_left.get() {
                        app().toggle("power", Some(bar.monitor.clone()));
                    }
                    bar.burst.set(0);
                }
            }));
        });
        bar.win.present();
        if let Some(fc) = bar.win.frame_clock() {
            let once = Cell::new(false);
            fc.connect_after_paint(move |_| {
                if !once.replace(true) {
                    eprintln!("rice-bar: first frame {} ms after start", crate::START.with(|s| s.elapsed().as_millis()));
                }
            });
        }
        bar
    }

    pub fn set_launchers(&self, kitty: bool, thunar: bool, code: bool) {
        self.term.root.set_visible(kitty);
        self.files.root.set_visible(thunar);
        self.code.root.set_visible(code);
    }

    pub fn set_open(&self, name: &str) {
        let here = app().host_monitor().as_ref().is_none_or(|m| m == &self.monitor);
        let is = |n: &str| here && name == n;
        self.cover_btn.set_open(is("media"));
        self.code.set_open(is("code"));
        self.bt.set_open(is("bluetooth"));
        self.net.set_open(is("network"));
        self.audio.set_open(is("audio"));
        self.settings.set_open(is("settings"));
        self.power.set_open(is("power"));
        let any = !name.is_empty();
        for b in [&self.term, &self.files, &self.clock, &self.lesson, &self.display, &self.battery] {
            b.tip.blocked.set(any);
            if any {
                b.tip.hide();
            }
        }
    }

    pub fn tick(&self, dt: &glib::DateTime, h24: bool) {
        let (h, m, s) = (dt.hour() as u32, dt.minute() as u32, dt.second() as u32);
        let text = if h24 {
            format!("{h:02}:{m:02}:{s:02}")
        } else {
            let h12 = if h % 12 == 0 { 12 } else { h % 12 };
            format!("{h12}:{m:02}:{s:02} {}", if h < 12 { "AM" } else { "PM" })
        };
        self.clock.set_text(&text);
        // Qt.formatDateTime(.., "dddd, d MMMM yyyy") follows LANG (English), not LC_TIME
        const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
        const MONTHS: [&str; 12] =
            ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        self.clock.set_hint(&format!(
            "{}, {} {} {}",
            DAYS[(dt.day_of_week() - 1).clamp(0, 6) as usize],
            dt.day_of_month(),
            MONTHS[(dt.month() - 1).clamp(0, 11) as usize],
            dt.year()
        ));
        let js_day = (dt.day_of_week() % 7) as usize; // glib 1=Mon..7=Sun -> JS 0=Sun
        let lesson = timetable().countdown(js_day, (h * 3600 + m * 60 + s) as i64);
        self.lesson_rule.set_visible(lesson.is_some());
        self.lesson.root.set_visible(lesson.is_some());
        if let Some((running, name, left)) = lesson {
            self.lesson.set_icon(if running { "\u{F051F}" } else { "\u{F0176}" });
            self.lesson.set_text(&format!("{name}  {left}"));
            self.lesson.set_hint(if running { "Lesson ends in" } else { "Next lesson starts in" });
        }
    }

    pub fn workspaces(self: &Rc<Self>, st: &Status) {
        if *self.ws_ids.borrow() != st.visible_ws {
            while let Some(c) = self.ws_box.first_child() {
                self.ws_box.remove(&c);
            }
            let mut v = vec![];
            for &id in &st.visible_ws {
                let b = btn(BarOpts { text: &id.to_string(), tabular: true, min_width: 28, pad: 0, align: "left", ..Default::default() });
                b.on_click(move |_| util::spawn(&["rice-workspace-focus", &id.to_string()]));
                self.ws_box.append(&b.root);
                v.push((id, b));
            }
            *self.ws.borrow_mut() = v;
            *self.ws_ids.borrow_mut() = st.visible_ws.clone();
        }
        for (id, b) in self.ws.borrow().iter() {
            let att = st.attention.contains(id);
            b.set_active(st.active_ws == *id);
            b.set_attention(att);
            b.set_muted(!att);
        }
    }

    pub fn update(&self, st: &Status) {
        // media
        self.media_rule.set_visible(st.spotify_running);
        self.media.set_visible(st.spotify_running);
        self.cover_btn.set_hint(if st.track.is_empty() { "Now playing" } else { &st.track });
        let off = |t: &str| t.contains("off");
        self.shuffle.root.set_visible(!st.shuffle.is_empty());
        self.shuffle.set_icon(&st.shuffle);
        self.shuffle.set_muted(off(&st.shuffle_tooltip));
        self.shuffle.set_hint(first_line(&st.shuffle_tooltip, "Shuffle"));
        self.play.set_icon(if st.spotify.is_empty() { "\u{F040A}" } else { &st.spotify });
        self.repeat.root.set_visible(!st.repeat.is_empty());
        self.repeat.set_icon(&st.repeat);
        self.repeat.set_muted(off(&st.repeat_tooltip));
        self.repeat.set_hint(first_line(&st.repeat_tooltip, "Repeat"));

        // status
        self.display.root.set_visible(!st.display.is_empty());
        self.display.set_icon(&icon_of(&st.display));
        self.display.set_hint(first_line(&st.display_tooltip, "Displays"));
        self.bt.root.set_visible(!st.bluetooth.is_empty());
        let btc = st.bt_connected > 0;
        self.bt.set_icon(&if btc { "\u{F00B1}".to_string() } else { icon_of(&st.bluetooth) });
        self.bt.set_muted(!btc);
        self.bt.set_hint(&if btc { format!("Bluetooth · {} connected", st.bt_connected) } else { "Bluetooth".into() });

        let base = icon_of(&st.network);
        if base == "\u{F0200}" || st.wifi_signal < 0 {
            self.net.set_bars(None);
            self.net.set_icon(if base.is_empty() { "\u{F092E}" } else { &base });
        } else {
            self.net.set_bars(Some(ui::signal_level(st.wifi_signal as u32)));
        }
        self.net.set_hint(first_line(&st.network_tooltip, "Network"));

        let ai = icon_of(&st.audio);
        self.audio.set_icon(if ai.is_empty() { "\u{F057E}" } else { &ai });
        self.audio.set_text(&text_of(&st.audio));

        self.battery.root.set_visible(!st.battery.is_empty());
        self.battery.set_icon(&st.battery_icon);
        self.battery.set_text(&st.battery);
        self.battery.set_hint(&st.battery_tooltip.replacen('\n', " · ", 1));
    }
}

pub fn first_line<'a>(s: &'a str, dflt: &'a str) -> &'a str {
    match s.split('\n').next() {
        Some(l) if !l.is_empty() => l,
        _ => dflt,
    }
}
/// "<icon><spaces><text>" -> icon
pub fn icon_of(s: &str) -> String {
    s.split_whitespace().next().unwrap_or("").to_string()
}
pub fn text_of(s: &str) -> String {
    let t = s.trim_start();
    match t.find(char::is_whitespace) {
        Some(i) => t[i..].split_whitespace().collect::<Vec<_>>().join(" "),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::Timetable;

    #[test]
    fn counts_down_lessons() {
        let t = Timetable::parse(r#"{"times": [["08:00","08:45"],["08:55","09:40"],["09:50","10:35"]], "monday": ["Maths","","Art"]}"#).unwrap();
        let at = |h: i64, m: i64| t.countdown(1, h * 3600 + m * 60).map(|(on, n, left)| (on, n.to_string(), left));
        assert_eq!(at(6, 30), Some((false, "Maths".into(), "1:30:00".into())));
        assert_eq!(at(8, 40), Some((true, "Maths".into(), "5:00".into())));
        assert_eq!(at(9, 0), Some((false, "Art".into(), "50:00".into())));
        assert_eq!(at(10, 35), None);
        assert_eq!(t.countdown(0, 0), None);
        assert!(Timetable::parse(r#"{"times": [["8"]]}"#).is_none());
    }
}

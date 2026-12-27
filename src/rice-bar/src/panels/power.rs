// Session controls. Safe actions run on click; log out / restart / shut down arm first
// (row turns into a confirm row for 5s) and run on a second click or Enter. Letter keys.
use crate::app::app;
use crate::host::{header, Header, Panel};
use crate::ui::{self, Pill, Row};
use crate::util;
use gtk4 as gtk;
use gtk::{gdk, glib, prelude::*};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

struct Action {
    id: &'static str,
    name: &'static str,
    key: char,
    icon: &'static str,
    confirm: Option<&'static str>,
}
const ACTIONS: [Action; 5] = [
    Action { id: "lock", name: "Lock", key: 'L', icon: "\u{F033E}", confirm: None },
    Action { id: "suspend", name: "Suspend", key: 'S', icon: "\u{F04B2}", confirm: None },
    Action { id: "logout", name: "Log out", key: 'E', icon: "\u{F0343}", confirm: Some("Open apps will close") },
    Action { id: "reboot", name: "Restart", key: 'R', icon: "\u{F0709}", confirm: Some("Open apps will close") },
    Action { id: "poweroff", name: "Shut down", key: 'P', icon: "\u{F0425}", confirm: Some("Open apps will close") },
];

fn command(id: &str) -> Vec<String> {
    match id {
        "lock" => vec![util::home_str(".local/bin/lock-screen")],
        "suspend" => vec!["systemctl".into(), "suspend".into()],
        "logout" => vec!["hyprctl".into(), "dispatch".into(), "hl.dsp.exit()".into()],
        "reboot" => vec!["systemctl".into(), "reboot".into()],
        _ => vec!["systemctl".into(), "poweroff".into()],
    }
}

pub struct Power {
    root: gtk::Box,
    head: Header,
    rows: Vec<(Rc<Row>, gtk::Box, Pill)>,
    pending: RefCell<String>,
    disarm: RefCell<Option<glib::SourceId>>,
}

impl Power {
    pub fn new() -> Rc<Power> {
        Rc::new_cyclic(|w: &Weak<Power>| {
            let root = ui::vbox(8);
            let head = header("Session");
            root.append(&head.root);
            let list = ui::vbox(2);
            let mut rows = vec![];
            for (i, a) in ACTIONS.iter().enumerate() {
                if i == 2 {
                    let sp = ui::vbox(0);
                    sp.set_size_request(-1, 5);
                    let d = ui::divider();
                    d.set_valign(gtk::Align::Center);
                    d.set_vexpand(true);
                    sp.append(&d);
                    list.append(&sp);
                }
                let r = Row::new(a.icon, a.name, false);
                let keycap = ui::hbox(0);
                keycap.add_css_class("keycap");
                keycap.set_hexpand(false);
                keycap.set_size_request(20, 20);
                keycap.set_valign(gtk::Align::Center);
                let k = gtk::Label::new(Some(&a.key.to_string()));
                k.set_hexpand(true);
                keycap.append(&k);
                let ww = w.clone();
                let id = a.id;
                let confirm = Pill::new(a.name, move || {
                    if let Some(p) = ww.upgrade() {
                        p.choose(id)
                    }
                });
                confirm.set_kind(false, true);
                confirm.root.add_css_class("confirm");
                confirm.root.set_visible(false);
                r.add_trailing(&keycap);
                r.add_trailing(&confirm.root);
                let ww = w.clone();
                r.on_click(move || {
                    if let Some(p) = ww.upgrade() {
                        p.choose(id)
                    }
                });
                list.append(&r.root);
                rows.push((r, keycap, confirm));
            }
            root.append(&list);
            root.append(&ui::divider());
            let pat = Row::new("", "Power button click patterns", false);
            pat.set_height(32);
            pat.set_chevron(true);
            pat.on_click(|| {
                app().host.close();
                util::spawn(&["python3", &util::home_str(".local/lib/rice/power-pattern-cli.py"), "edit"]);
            });
            root.append(&pat.root);
            Power { root, head, rows, pending: RefCell::new(String::new()), disarm: RefCell::new(None) }
        })
    }

    fn choose(self: &Rc<Self>, id: &str) {
        let a = ACTIONS.iter().find(|a| a.id == id).unwrap();
        if a.confirm.is_some() && *self.pending.borrow() != id {
            *self.pending.borrow_mut() = id.to_string();
            if let Some(s) = self.disarm.borrow_mut().take() {
                s.remove();
            }
            let w = Rc::downgrade(self);
            *self.disarm.borrow_mut() = Some(glib::timeout_add_local_once(Duration::from_secs(5), move || {
                if let Some(p) = w.upgrade() {
                    p.disarm.borrow_mut().take();
                    p.pending.borrow_mut().clear();
                    p.render();
                }
            }));
            self.render();
            return;
        }
        self.pending.borrow_mut().clear();
        self.render();
        app().host.close();
        let cmd = command(id);
        let args: Vec<&str> = cmd.iter().map(String::as_str).collect();
        util::spawn(&args);
    }

    fn render(&self) {
        let p = self.pending.borrow().clone();
        for ((r, keycap, confirm), a) in self.rows.iter().zip(ACTIONS.iter()) {
            let armed = p == a.id;
            r.set_title(&if armed { format!("{}?", a.name) } else { a.name.to_string() });
            r.set_detail(if armed { a.confirm.unwrap_or("") } else { "" });
            r.set_danger(armed);
            keycap.set_visible(!armed);
            confirm.root.set_visible(armed);
        }
    }

    fn uptime(&self) {
        let s = std::fs::read_to_string("/proc/uptime").ok().and_then(|t| t.split(' ').next().and_then(|x| x.parse::<f64>().ok()));
        if let Some(s) = s {
            let s = s.floor() as u64;
            let (d, h, m) = (s / 86400, s % 86400 / 3600, s % 3600 / 60);
            let mut out = "Up ".to_string();
            if d > 0 {
                out += &format!("{d}d ");
            }
            if d > 0 || h > 0 {
                out += &format!("{h}h ");
            }
            out += &format!("{m}m");
            self.head.set_sub(&out);
        }
    }
}

impl Panel for Power {
    fn name(&self) -> &'static str {
        "power"
    }
    fn width(&self) -> i32 {
        280
    }
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }
    fn opened(self: Rc<Self>) {
        self.pending.borrow_mut().clear();
        self.render();
        self.uptime();
    }
    fn closed(&self) {
        self.pending.borrow_mut().clear();
        self.render();
    }
    fn key(self: Rc<Self>, k: gdk::Key) -> bool {
        let pending = self.pending.borrow().clone();
        if k == gdk::Key::Escape && !pending.is_empty() {
            self.pending.borrow_mut().clear();
            self.render();
            return true;
        }
        if (k == gdk::Key::Return || k == gdk::Key::KP_Enter) && !pending.is_empty() {
            self.choose(&pending);
            return true;
        }
        if let Some(c) = ui::key_char(k) {
            if let Some(a) = ACTIONS.iter().find(|a| a.key == c) {
                self.choose(a.id);
                return true;
            }
        }
        false
    }
}

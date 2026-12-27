// Bluetooth: connected -> my devices -> "Pair New Device". Opening the panel never scans;
// discovery runs only in pairing mode (60 s, or until a device pairs / Done / panel closes).
// One click pairs (auto-confirming the passkey), trusts and connects; a paired device toggles
// its connection. Forget asks twice. State is read from BlueZ over D-Bus every second.
use crate::dbus::{self, BtDev, BtState};
use crate::host::{header, Header, Panel};
use crate::ui::{self, Empty, IconButton, Row, Switch};
use crate::util;
use gtk4 as gtk;
use gtk::{gio, glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

struct DevRow {
    row: Rc<Row>,
    batt: gtk::Box,
    batt_icon: gtk::Label,
    batt_text: gtk::Label,
    forget: ui::Pill,
    dev: RefCell<BtDev>,
}

pub struct Bluetooth {
    root: gtk::Box,
    head: Header,
    power_sw: Rc<Switch>,
    empty: Rc<Empty>,
    sec_conn: ui::Section,
    sec_paired: ui::Section,
    sec_new: ui::Section,
    searching: gtk::Label,
    search_btn: IconButton,
    done_btn: ui::Pill,
    add_row: Rc<Row>,
    pairing: Cell<bool>,
    new_empty: Rc<Empty>,
    rows: RefCell<HashMap<String, Rc<DevRow>>>,
    st: RefCell<BtState>,
    loaded: Cell<bool>,
    shown: Cell<bool>,
    reading: Cell<bool>,
    scanner: RefCell<Option<gio::Subprocess>>,
    powering: Cell<bool>,
    working: RefCell<String>,
    working_verb: RefCell<String>,
    error_for: RefCell<String>,
    error_text: RefCell<String>,
    confirm: RefCell<String>,
    disarm: RefCell<Option<glib::SourceId>>,
    timer: RefCell<Option<glib::SourceId>>,
}

fn icon_for(kind: &str) -> &'static str {
    match kind {
        "headphones" => "\u{F02CB}",
        "speaker" => "\u{F04C3}",
        "mouse" => "\u{F037D}",
        "keyboard" => "\u{F030C}",
        "phone" => "\u{F011C}",
        "gamepad" => "\u{F0297}",
        "computer" => "\u{F0322}",
        _ => "\u{F00AF}",
    }
}
fn battery_icon(b: u32) -> &'static str {
    if b >= 90 {
        "\u{F0079}"
    } else if b >= 60 {
        "\u{F0080}"
    } else if b >= 30 {
        "\u{F007D}"
    } else {
        "\u{F007A}"
    }
}

impl Bluetooth {
    pub fn new() -> Rc<Bluetooth> {
        let root = ui::vbox(8);
        let head = header("Bluetooth");
        let power_sw = Switch::new(false);
        head.trailing.append(&power_sw.area);
        root.append(&head.root);
        let empty = Empty::new("\u{F00B2}", "Checking");
        root.append(&empty.root);
        let sec_conn = ui::section("Connected");
        let sec_paired = ui::section("My devices");
        let sec_new = ui::section("Nearby devices");
        let action = ui::hbox(4);
        action.add_css_class("negm2");
        action.set_valign(gtk::Align::Center);
        let searching = ui::label("Searching…", &["s11", "muted"]);
        searching.set_valign(gtk::Align::Center);
        action.append(&searching);
        let w: Rc<RefCell<Option<std::rc::Weak<Bluetooth>>>> = Rc::new(RefCell::new(None));
        let w2 = w.clone();
        let search_btn = IconButton::new("\u{F0450}", 24, 13, move || {
            if let Some(b) = w2.borrow().as_ref().and_then(|w| w.upgrade()) {
                b.scan()
            }
        });
        action.append(&search_btn.root);
        let w3 = w.clone();
        let done_btn = ui::Pill::new("Done", move || {
            if let Some(b) = w3.borrow().as_ref().and_then(|w| w.upgrade()) {
                b.end_pairing()
            }
        });
        action.append(&done_btn.root);
        sec_new.head.append(&action);
        let new_empty = Empty::new("\u{F00AF}", "");
        sec_new.list.append(&new_empty.root);
        for s in [&sec_conn, &sec_paired, &sec_new] {
            root.append(&s.root);
        }
        let add_row = Row::new("\u{F0415}", "Pair New Device…", false);
        add_row.set_detail("Put the device in pairing mode first");
        let w4 = w.clone();
        add_row.on_click(move || {
            if let Some(b) = w4.borrow().as_ref().and_then(|w| w.upgrade()) {
                b.begin_pairing()
            }
        });
        root.append(&add_row.root);
        let b = Rc::new(Bluetooth {
            root,
            head,
            power_sw,
            empty,
            sec_conn,
            sec_paired,
            sec_new,
            searching,
            search_btn,
            done_btn,
            add_row,
            pairing: Cell::new(false),
            new_empty,
            rows: RefCell::new(HashMap::new()),
            st: RefCell::new(BtState { available: true, ..Default::default() }),
            loaded: Cell::new(false),
            shown: Cell::new(false),
            reading: Cell::new(false),
            scanner: RefCell::new(None),
            powering: Cell::new(false),
            working: RefCell::new(String::new()),
            working_verb: RefCell::new(String::new()),
            error_for: RefCell::new(String::new()),
            error_text: RefCell::new(String::new()),
            confirm: RefCell::new(String::new()),
            disarm: RefCell::new(None),
            timer: RefCell::new(None),
        });
        *w.borrow_mut() = Some(Rc::downgrade(&b));
        let wk = Rc::downgrade(&b);
        b.power_sw.on_toggled(move |v| {
            let Some(b) = wk.upgrade() else { return };
            b.st.borrow_mut().powered = v;
            b.powering.set(true);
            b.render();
            let w = Rc::downgrade(&b);
            util::run_then(&["bluetoothctl", "power", if v { "on" } else { "off" }], move |_, _| {
                if let Some(b) = w.upgrade() {
                    b.powering.set(false);
                    b.load();
                }
            });
        });
        b.render();
        b
    }

    fn load(self: &Rc<Self>) {
        if self.reading.replace(true) {
            return;
        }
        let w = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let st = dbus::bluetooth().await;
            let Some(b) = w.upgrade() else { return };
            b.reading.set(false);
            *b.st.borrow_mut() = st;
            b.loaded.set(true);
            b.render();
        });
    }

    fn begin_pairing(self: &Rc<Self>) {
        self.pairing.set(true);
        self.scan();
        self.render();
    }

    fn end_pairing(self: &Rc<Self>) {
        self.pairing.set(false);
        self.stop_scan();
        self.render();
    }

    fn scan(self: &Rc<Self>) {
        if self.scanner.borrow().is_some() || !self.st.borrow().powered {
            return;
        }
        let Some(p) = util::spawn_handle(&["bluetoothctl", "--timeout", "60", "scan", "on"], true) else { return };
        let w = Rc::downgrade(self);
        let pc = p.clone();
        glib::spawn_future_local(async move {
            let _ = pc.wait_future().await;
            if let Some(b) = w.upgrade() {
                let same = b.scanner.borrow().as_ref() == Some(&pc);
                if same {
                    b.scanner.borrow_mut().take();
                }
                b.load();
                b.render();
            }
        });
        *self.scanner.borrow_mut() = Some(p);
        self.render();
    }

    fn stop_scan(&self) {
        if let Some(p) = self.scanner.borrow().as_ref() {
            p.send_signal(15);
        }
    }

    fn run(self: &Rc<Self>, d: &BtDev, verb: &str, args: Vec<String>) {
        if !self.working.borrow().is_empty() {
            return;
        }
        self.error_for.borrow_mut().clear();
        self.confirm.borrow_mut().clear();
        *self.working.borrow_mut() = d.address.clone();
        *self.working_verb.borrow_mut() = verb.to_string();
        self.render();
        let w = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let (out, ok) = util::run(args, None).await;
            let Some(b) = w.upgrade() else { return };
            if ok && *b.working_verb.borrow() == "Pairing…" {
                b.pairing.set(false);
                b.stop_scan();
            }
            if !ok {
                *b.error_for.borrow_mut() = b.working.borrow().clone();
                *b.error_text.borrow_mut() = if out.contains("could not connect") {
                    "Paired, but couldn't connect"
                } else if *b.working_verb.borrow() == "Pairing…" {
                    "Pairing failed · is it in pairing mode?"
                } else {
                    "Couldn't connect · is it nearby and on?"
                }
                .into();
            }
            b.working.borrow_mut().clear();
            b.working_verb.borrow_mut().clear();
            b.load();
            b.render();
        });
    }

    fn activate(self: &Rc<Self>, d: &BtDev) {
        if !self.working.borrow().is_empty() {
            return;
        }
        let a = d.address.clone();
        if !d.paired {
            self.run(d, "Pairing…", vec!["python3".into(), util::home_str(".local/lib/rice/bar_panels.py"), "bt-pair".into(), a]);
        } else if d.connected {
            self.run(d, "Disconnecting…", vec!["bluetoothctl".into(), "disconnect".into(), a]);
        } else {
            self.run(d, "Connecting…", vec!["bluetoothctl".into(), "--timeout".into(), "15".into(), "connect".into(), a]);
        }
    }

    fn forget_click(self: &Rc<Self>, addr: &str) {
        let armed = *self.confirm.borrow() == addr;
        if !armed {
            *self.confirm.borrow_mut() = addr.to_string();
            if let Some(id) = self.disarm.borrow_mut().take() {
                id.remove();
            }
            let w = Rc::downgrade(self);
            *self.disarm.borrow_mut() = Some(glib::timeout_add_local_once(Duration::from_secs(5), move || {
                if let Some(b) = w.upgrade() {
                    b.disarm.borrow_mut().take();
                    b.confirm.borrow_mut().clear();
                    b.render();
                }
            }));
            self.render();
            return;
        }
        let d = self.rows.borrow().get(addr).map(|r| r.dev.borrow().clone());
        if let Some(d) = d {
            self.run(&d, "Removing…", vec!["bluetoothctl".into(), "remove".into(), addr.into()]);
        }
    }

    fn dev_row(self: &Rc<Self>, d: &BtDev) -> Rc<DevRow> {
        if let Some(r) = self.rows.borrow().get(&d.address) {
            *r.dev.borrow_mut() = d.clone();
            return r.clone();
        }
        let row = Row::new(icon_for(d.kind), &d.name, false);
        let trailing = ui::hbox(8);
        let batt = ui::hbox(3);
        batt.set_valign(gtk::Align::Center);
        let batt_icon = ui::icon("", 13);
        batt_icon.add_css_class("muted");
        let batt_text = ui::label("", &["s11", "muted", "tnum"]);
        batt.append(&batt_icon);
        batt.append(&batt_text);
        trailing.append(&batt);
        let addr = d.address.clone();
        let w = Rc::downgrade(self);
        let forget = ui::Pill::new("Forget", move || {
            if let Some(b) = w.upgrade() {
                b.forget_click(&addr)
            }
        });
        forget.root.add_css_class("reveal");
        trailing.append(&forget.root);
        row.add_trailing(&trailing);
        let addr = d.address.clone();
        let w = Rc::downgrade(self);
        row.on_click(move || {
            if let Some(b) = w.upgrade() {
                let d = b.rows.borrow().get(&addr).map(|r| r.dev.borrow().clone());
                if let Some(d) = d {
                    b.activate(&d)
                }
            }
        });
        let r = Rc::new(DevRow { row, batt, batt_icon, batt_text, forget, dev: RefCell::new(d.clone()) });
        self.rows.borrow_mut().insert(d.address.clone(), r.clone());
        r
    }

    fn update_row(&self, r: &DevRow) {
        let d = r.dev.borrow();
        let working = *self.working.borrow() == d.address;
        let err = *self.error_for.borrow() == d.address;
        let armed = *self.confirm.borrow() == d.address;
        r.row.set_icon(icon_for(d.kind));
        r.row.set_title(&d.name);
        r.row.set_detail(&if working {
            self.working_verb.borrow().clone()
        } else if err {
            self.error_text.borrow().clone()
        } else if armed {
            "Click Forget again to remove".into()
        } else if d.connected {
            "Connected".into()
        } else if d.paired {
            "Not connected".into()
        } else {
            "Click to pair".into()
        });
        r.row.set_danger(err);
        r.row.set_selected(d.connected);
        r.row.set_busy(working);
        r.batt.set_visible(d.battery.is_some());
        if let Some(b) = d.battery {
            r.batt_icon.set_text(battery_icon(b));
            r.batt_text.set_text(&format!("{b}%"));
        }
        r.forget.root.set_visible(d.paired && !working);
        r.forget.set_text(if armed { "Forget?" } else { "Forget" });
        r.forget.set_kind(false, armed);
        ui::set_class(&r.forget.root, "armed", armed);
    }

    fn sync(self: &Rc<Self>, list: &gtk::Box, devs: &[BtDev], after: Option<&gtk::Widget>) {
        let mut prev: Option<gtk::Widget> = after.cloned();
        for d in devs {
            let r = self.dev_row(d);
            let w: gtk::Widget = r.row.root.clone().upcast();
            if w.parent().as_ref() != Some(list.upcast_ref()) {
                if let Some(p) = w.parent() {
                    p.downcast::<gtk::Box>().unwrap().remove(&w);
                }
                list.append(&w);
            }
            list.reorder_child_after(&w, prev.as_ref());
            self.update_row(&r);
            prev = Some(w);
        }
    }

    fn render(self: &Rc<Self>) {
        let st = self.st.borrow().clone();
        let loaded = self.loaded.get();
        let conn: Vec<BtDev> = st.devices.iter().filter(|d| d.connected).cloned().collect();
        let paired: Vec<BtDev> = st.devices.iter().filter(|d| d.paired && !d.connected).cloned().collect();
        let fresh: Vec<BtDev> = st.devices.iter().filter(|d| !d.paired).cloned().collect();
        self.head.set_sub(if !st.available {
            "Unavailable"
        } else if !st.powered {
            "Off"
        } else {
            ""
        });
        if st.available && st.powered {
            self.head.set_sub(&if conn.is_empty() { "On".into() } else { format!("{} connected", conn.len()) });
        }
        self.power_sw.area.set_visible(st.available);
        self.power_sw.set(st.powered);
        let off = !loaded || !st.available || !st.powered;
        self.empty.root.set_visible(off);
        self.empty.set(
            !loaded || self.powering.get(),
            if !loaded {
                "Checking"
            } else if !st.available {
                "No Bluetooth adapter"
            } else if self.powering.get() {
                "Turning on"
            } else {
                "Bluetooth is off"
            },
        );
        // drop rows of vanished devices
        let keep: std::collections::HashSet<&str> = st.devices.iter().map(|d| d.address.as_str()).collect();
        self.rows.borrow_mut().retain(|a, r| {
            let k = keep.contains(a.as_str());
            if !k {
                if let Some(p) = r.row.root.parent() {
                    p.downcast::<gtk::Box>().unwrap().remove(&r.row.root);
                }
            }
            k
        });
        let on = loaded && st.powered;
        self.sec_conn.root.set_visible(on && !conn.is_empty());
        self.sec_paired.root.set_visible(on && !paired.is_empty());
        let pairing = on && self.pairing.get();
        self.sec_new.root.set_visible(pairing);
        self.add_row.root.set_visible(on && !pairing);
        self.sync(&self.sec_conn.list, &conn, None);
        self.sync(&self.sec_paired.list, &paired, None);
        let ne: gtk::Widget = self.new_empty.root.clone().upcast();
        self.sync(&self.sec_new.list, &fresh, Some(&ne));
        let scanning = self.scanner.borrow().is_some();
        self.searching.set_visible(scanning);
        self.search_btn.root.set_visible(!scanning);
        self.new_empty.root.set_visible(fresh.is_empty());
        self.new_empty.set(scanning, if scanning { "Looking for devices in pairing mode" } else { "Nothing found · tap \u{21BB} to look again" });
    }
}

impl Panel for Bluetooth {
    fn name(&self) -> &'static str {
        "bluetooth"
    }
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }
    fn opened(self: Rc<Self>) {
        self.error_for.borrow_mut().clear();
        self.confirm.borrow_mut().clear();
        self.pairing.set(false);
        self.shown.set(true);
        self.load();
        if self.timer.borrow().is_none() {
            let w = Rc::downgrade(&self);
            *self.timer.borrow_mut() = Some(glib::timeout_add_local(Duration::from_secs(1), move || {
                let Some(b) = w.upgrade() else { return glib::ControlFlow::Break };
                b.load();
                glib::ControlFlow::Continue
            }));
        }
    }
    fn closed(&self) {
        self.shown.set(false);
        if let Some(id) = self.timer.borrow_mut().take() {
            id.remove();
        }
        self.pairing.set(false);
        self.stop_scan();
    }
}

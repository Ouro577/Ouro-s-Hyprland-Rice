// Wi-Fi + Ethernet. Current network expands with details; saved and new networks are listed
// apart; a new secured network asks for its password inline and explains failures.
// Data comes from NetworkManager over D-Bus every second while open; active scans only run
// while the "Find networks" page is showing.
use crate::app::app;
use crate::dbus::{self, Net, WifiState};
use crate::host::{header, Header, Panel};
use crate::ui::{self, Empty, IconButton, Pill, Row, Switch};
use crate::util;
use gtk4 as gtk;
use gtk::{glib, prelude::*};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

struct NetRow {
    root: gtk::Box,
    row: Rc<Row>,
    forget: Pill,
    lock: gtk::Label,
    pw_box: gtk::Box,
    pw: ui::Field,
    join: Pill,
    net: RefCell<Net>,
}

struct Detail {
    root: gtk::Box,
    value: gtk::Label,
}
fn detail(label: &str) -> Detail {
    let root = ui::hbox(0);
    let l = ui::label(label, &["s12", "muted"]);
    l.set_size_request(84, -1);
    let v = ui::elabel("", &["s12", "tnum"]);
    root.append(&l);
    root.append(&v);
    Detail { root, value: v }
}
impl Detail {
    fn set(&self, v: &str) {
        self.value.set_text(v);
        self.root.set_visible(!v.is_empty());
    }
}

pub struct Network {
    root: gtk::Box,
    head: Header,
    wifi_sw: Rc<Switch>,
    stack: gtk::Stack,
    eth: Rc<Row>,
    off_empty: Rc<Empty>,
    cur_card: gtk::Box,
    cur_row: Rc<Row>,
    cur_chev: gtk::Label,
    cur_details: gtk::Box,
    d_ip: Detail,
    d_sig: Detail,
    d_band: Detail,
    d_rate: Detail,
    d_sec: Detail,
    cur_forget: Pill,
    saved_sec: ui::Section,
    find_row: Rc<Row>,
    find_sub: gtk::Label,
    rescan: IconButton,
    others_list: gtk::Box,
    others_empty: Rc<Empty>,
    hidden_box: gtk::Box,
    hidden_row: Rc<Row>,
    hidden_form: gtk::Box,
    hidden_ssid: ui::Field,
    hidden_pw: ui::Field,
    hidden_err: gtk::Label,
    hidden_join: Pill,
    rows: RefCell<HashMap<String, Rc<NetRow>>>,
    st: RefCell<WifiState>,
    known: RefCell<HashMap<String, String>>,
    known_at: Cell<f64>,
    loaded: Cell<bool>,
    shown: Cell<bool>,
    reading: Cell<bool>,
    scanning: Cell<bool>,
    scan_from: Cell<i64>,
    scan_at: Cell<f64>,
    joining: RefCell<String>,
    ask_for: RefCell<String>,
    error_for: RefCell<String>,
    error_text: RefCell<String>,
    confirm: RefCell<String>,
    show_details: Cell<bool>,
    hidden_open: Cell<bool>,
    timer: RefCell<Option<glib::SourceId>>,
    disarm: RefCell<Option<glib::SourceId>>,
}

macro_rules! weak {
    ($w:expr, $n:ident, $body:expr) => {{
        let w: Weak<Network> = $w.clone();
        move || {
            if let Some($n) = w.upgrade() {
                $body
            }
        }
    }};
}

impl Network {
    pub fn new() -> Rc<Network> {
        let n = Self::build();
        NET.with(|x| *x.borrow_mut() = Rc::downgrade(&n));
        n
    }

    fn build() -> Rc<Network> {
        Rc::new_cyclic(|w: &Weak<Network>| {
            let root = ui::vbox(8);
            let head = header("Network");
            let wifi_sw = Switch::new(true);
            head.trailing.append(&wifi_sw.area);
            root.append(&head.root);

            let stack = gtk::Stack::new();
            stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
            stack.set_transition_duration(220);
            stack.set_interpolate_size(true);
            stack.set_vhomogeneous(false);
            stack.set_hhomogeneous(true);
            root.append(&stack);

            // ---- main page ----
            let main = ui::vbox(8);
            let eth = Row::new("\u{F0200}", "Ethernet", false);
            eth.set_selected(true);
            eth.set_interactive(false);
            main.append(&eth.root);
            let off_empty = Empty::new("\u{F092E}", "Wi-Fi is off");
            main.append(&off_empty.root);

            let cur_card = ui::vbox(4);
            cur_card.add_css_class("curcard");
            let inner = ui::vbox(4);
            inner.set_margin_top(4);
            inner.set_margin_bottom(4);
            cur_card.append(&inner);
            let cur_row = Row::new("", "", true);
            cur_row.set_detail("Connected");
            cur_row.set_selected(true);
            let cur_chev = ui::icon("\u{F0143}", 14);
            cur_chev.add_css_class("muted");
            cur_row.add_trailing(&cur_chev);
            cur_row.on_click(weak!(w, n, {
                n.show_details.set(!n.show_details.get());
                n.render();
            }));
            inner.append(&cur_row.root);
            let cur_details = ui::vbox(3);
            cur_details.set_margin_start(44);
            cur_details.set_margin_end(12);
            let (d_ip, d_sig, d_band, d_rate, d_sec) = (detail("IP address"), detail("Signal"), detail("Band"), detail("Link speed"), detail("Security"));
            for d in [&d_ip, &d_sig, &d_band, &d_rate, &d_sec] {
                cur_details.append(&d.root);
            }
            let pills = ui::hbox(6);
            pills.set_margin_top(4 + 3);
            pills.set_margin_bottom(6 + 3);
            let disc = Pill::new("Disconnect", weak!(w, n, {
                if let Some(c) = n.current() {
                    n.act(&["nmcli", "connection", "down", "uuid", &c.uuid]);
                }
            }));
            let cur_forget = Pill::new("Forget", weak!(w, n, {
                let Some(c) = n.current() else { return };
                if *n.confirm.borrow() != c.ssid {
                    n.arm(&c.ssid);
                    return;
                }
                n.confirm.borrow_mut().clear();
                n.act(&["nmcli", "connection", "delete", "uuid", &c.uuid]);
            }));
            pills.append(&disc.root);
            pills.append(&cur_forget.root);
            cur_details.append(&pills);
            inner.append(&cur_details);
            main.append(&cur_card);

            let saved_sec = ui::section("Saved networks");
            main.append(&saved_sec.root);
            let find_row = Row::new("\u{F0349}", "Find networks…", false);
            find_row.set_chevron(true);
            find_row.on_click(weak!(w, n, n.open_find()));
            main.append(&find_row.root);
            main.append(&ui::divider());
            let adv = Row::new("", "Advanced network settings", false);
            adv.set_height(32);
            adv.set_chevron(true);
            adv.on_click(|| {
                app().host.close();
                util::spawn(&["nm-connection-editor"]);
            });
            main.append(&adv.root);
            stack.add_named(&main, Some("main"));

            // ---- find page ----
            let find = ui::vbox(8);
            let fh = ui::hbox(6);
            fh.set_size_request(-1, 28);
            let back = IconButton::new("\u{F0141}", 28, 16, weak!(w, n, {
                n.go_back();
            }));
            fh.append(&back.root);
            let col = ui::vbox(0);
            col.set_valign(gtk::Align::Center);
            col.set_hexpand(true);
            col.append(&ui::label("Available networks", &["ptitle"]));
            let find_sub = ui::label("", &["psub"]);
            col.append(&find_sub);
            fh.append(&col);
            let rescan = IconButton::new("\u{F0450}", 28, 14, weak!(w, n, {
                if !n.scanning.get() {
                    n.request_scan()
                }
            }));
            fh.append(&rescan.root);
            find.append(&fh);
            let others_list = ui::vbox(2);
            let others_empty = Empty::new("\u{F092E}", "");
            others_list.append(&others_empty.root);
            find.append(&others_list);
            find.append(&ui::divider());
            let hidden_box = ui::vbox(6);
            let hidden_row = Row::new("", "Join hidden network…", false);
            hidden_row.set_height(32);
            hidden_row.set_chevron(true);
            hidden_row.on_click(weak!(w, n, {
                n.hidden_open.set(!n.hidden_open.get());
                n.render();
                if n.hidden_open.get() {
                    n.hidden_ssid.text.grab_focus();
                }
            }));
            hidden_box.append(&hidden_row.root);
            let hidden_form = ui::vbox(6);
            let hidden_ssid = ui::field("Network name", false);
            let hidden_pw = ui::field("Password (leave empty if open)", true);
            let hidden_err = ui::label("", &["errtext"]);
            hidden_err.set_margin_start(4);
            let hp = ui::hbox(6);
            hp.set_halign(gtk::Align::End);
            let cancel = Pill::new("Cancel", weak!(w, n, {
                n.hidden_open.set(false);
                n.render();
            }));
            let hidden_join = Pill::new("Join", weak!(w, n, n.join_hidden()));
            hidden_join.set_kind(true, false);
            hp.append(&cancel.root);
            hp.append(&hidden_join.root);
            hidden_form.append(&hidden_ssid.root);
            hidden_form.append(&hidden_pw.root);
            hidden_form.append(&hidden_err);
            hidden_form.append(&hp);
            hidden_box.append(&hidden_form);
            find.append(&hidden_box);
            stack.add_named(&find, Some("find"));

            let f = weak!(w, n, n.render_hidden());
            hidden_ssid.text.connect_changed(move |_| f());
            let f = weak!(w, n, {
                if !n.hidden_ssid.text.text().is_empty() {
                    n.join_hidden()
                }
            });
            hidden_pw.text.connect_activate(move |_| f());

            let ww = w.clone();
            wifi_sw.on_toggled(move |v| {
                let Some(n) = ww.upgrade() else { return };
                {
                    let mut st = n.st.borrow_mut();
                    st.enabled = v;
                    if !v {
                        st.networks.clear();
                    }
                }
                n.render();
                n.act(&["nmcli", "radio", "wifi", if v { "on" } else { "off" }]);
            });

            Network {
                root,
                head,
                wifi_sw,
                stack,
                eth,
                off_empty,
                cur_card,
                cur_row,
                cur_chev,
                cur_details,
                d_ip,
                d_sig,
                d_band,
                d_rate,
                d_sec,
                cur_forget,
                saved_sec,
                find_row,
                find_sub,
                rescan,
                others_list,
                others_empty,
                hidden_box,
                hidden_row,
                hidden_form,
                hidden_ssid,
                hidden_pw,
                hidden_err,
                hidden_join,
                rows: RefCell::new(HashMap::new()),
                st: RefCell::new(WifiState { enabled: true, ..Default::default() }),
                known: RefCell::new(HashMap::new()),
                known_at: Cell::new(0.0),
                loaded: Cell::new(false),
                shown: Cell::new(false),
                reading: Cell::new(false),
                scanning: Cell::new(false),
                scan_from: Cell::new(0),
                scan_at: Cell::new(0.0),
                joining: RefCell::new(String::new()),
                ask_for: RefCell::new(String::new()),
                error_for: RefCell::new(String::new()),
                error_text: RefCell::new(String::new()),
                confirm: RefCell::new(String::new()),
                show_details: Cell::new(true),
                hidden_open: Cell::new(false),
                timer: RefCell::new(None),
                disarm: RefCell::new(None),
            }
        })
    }

    fn page(&self) -> String {
        self.stack.visible_child_name().map(|s| s.to_string()).unwrap_or_default()
    }

    fn current(&self) -> Option<Net> {
        self.st.borrow().networks.iter().find(|n| n.active).cloned()
    }

    fn open_find(self: &Rc<Self>) {
        self.stack.set_visible_child_name("find");
        self.head.root.set_visible(false);
        self.ask_for.borrow_mut().clear();
        self.error_for.borrow_mut().clear();
        self.request_scan();
        self.render();
    }

    fn go_back(self: &Rc<Self>) -> bool {
        if !self.ask_for.borrow().is_empty() {
            self.ask_for.borrow_mut().clear();
            app().host.clear_focus();
            self.render();
            return true;
        }
        if self.page() == "find" {
            self.stack.set_visible_child_name("main");
            self.head.root.set_visible(true);
            self.hidden_open.set(false);
            app().host.clear_focus();
            self.render();
            return true;
        }
        false
    }

    fn arm(self: &Rc<Self>, ssid: &str) {
        *self.confirm.borrow_mut() = ssid.to_string();
        if let Some(id) = self.disarm.borrow_mut().take() {
            id.remove();
        }
        let w = Rc::downgrade(self);
        *self.disarm.borrow_mut() = Some(glib::timeout_add_local_once(Duration::from_secs(5), move || {
            if let Some(n) = w.upgrade() {
                n.disarm.borrow_mut().take();
                n.confirm.borrow_mut().clear();
                n.render();
            }
        }));
        self.render();
    }

    fn act(self: &Rc<Self>, args: &[&str]) {
        let w = Rc::downgrade(self);
        util::run_then(args, move |_, _| {
            if let Some(n) = w.upgrade() {
                n.known_at.set(0.0);
                n.load();
            }
        });
    }

    fn request_scan(self: &Rc<Self>) {
        self.scanning.set(true);
        self.scan_from.set(self.st.borrow().last_scan);
        self.scan_at.set(ui::now());
        self.render();
        glib::spawn_future_local(dbus::request_scan());
    }

    fn load(self: &Rc<Self>) {
        if self.reading.replace(true) {
            return;
        }
        let w = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let Some(n) = w.upgrade() else { return };
            if ui::now() - n.known_at.get() > 5000.0 {
                let k = dbus::saved_wifi().await;
                *n.known.borrow_mut() = k;
                n.known_at.set(ui::now());
            }
            let known = n.known.borrow().clone();
            let st = dbus::wifi(&known).await;
            n.reading.set(false);
            if let Some(st) = st {
                if n.scanning.get() && (st.last_scan != n.scan_from.get() || ui::now() - n.scan_at.get() > 12000.0) {
                    n.scanning.set(false);
                }
                *n.st.borrow_mut() = st;
                n.loaded.set(true);
                n.render();
            }
        });
    }

    fn pick(self: &Rc<Self>, net: &Net) {
        if net.active || !self.joining.borrow().is_empty() {
            return;
        }
        if !net.known && net.secure {
            let open = *self.ask_for.borrow() == net.ssid;
            *self.ask_for.borrow_mut() = if open { String::new() } else { net.ssid.clone() };
            self.error_for.borrow_mut().clear();
            self.render();
            if !open {
                if let Some(r) = self.rows.borrow().get(&net.ssid) {
                    r.pw.text.set_text("");
                    r.pw.text.grab_focus();
                }
            } else {
                app().host.clear_focus();
            }
        } else {
            self.connect(&net.ssid, "", false);
        }
    }

    fn connect(self: &Rc<Self>, ssid: &str, password: &str, hidden: bool) {
        self.error_for.borrow_mut().clear();
        self.ask_for.borrow_mut().clear();
        self.confirm.borrow_mut().clear();
        *self.joining.borrow_mut() = ssid.to_string();
        app().host.clear_focus();
        self.render();
        let mut args = vec!["python3".to_string(), util::home_str(".local/lib/rice/bar_panels.py"), "wifi-connect".into(), ssid.into()];
        if hidden {
            args.push("--hidden".into());
        }
        let input = format!("{password}\n"); // password on stdin, never in argv
        let w = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let (out, _) = util::run(args, Some(input)).await;
            let Some(n) = w.upgrade() else { return };
            if let Ok(r) = serde_json::from_str::<serde_json::Value>(out.trim()) {
                if r["ok"].as_bool() != Some(true) {
                    let reason = r["reason"].as_str().unwrap_or("");
                    *n.error_for.borrow_mut() = n.joining.borrow().clone();
                    *n.error_text.borrow_mut() = match reason {
                        "wrong-password" => "Wrong password · try again",
                        "not-found" => "Network not found",
                        _ => "Couldn't connect",
                    }
                    .into();
                    if reason == "wrong-password" {
                        *n.ask_for.borrow_mut() = n.joining.borrow().clone();
                    }
                }
            }
            n.joining.borrow_mut().clear();
            n.known_at.set(0.0);
            n.load();
            n.render();
        });
    }

    fn join_hidden(self: &Rc<Self>) {
        let ssid = self.hidden_ssid.text.text().to_string();
        if ssid.is_empty() || !self.joining.borrow().is_empty() {
            return;
        }
        let pw = self.hidden_pw.text.text().to_string();
        self.connect(&ssid, &pw, true);
    }

    fn net_row(self: &Rc<Self>, net: &Net) -> Rc<NetRow> {
        if let Some(r) = self.rows.borrow().get(&net.ssid) {
            *r.net.borrow_mut() = net.clone();
            return r.clone();
        }
        let root = ui::vbox(2);
        let row = Row::new("", &net.ssid, true);
        let trailing = ui::hbox(6);
        let ssid = net.ssid.clone();
        let w = Rc::downgrade(self);
        let forget = Pill::new("Forget", move || {
            let Some(n) = w.upgrade() else { return };
            if *n.confirm.borrow() != ssid {
                n.arm(&ssid);
                return;
            }
            n.confirm.borrow_mut().clear();
            let uuid = n.rows.borrow().get(&ssid).map(|r| r.net.borrow().uuid.clone()).unwrap_or_default();
            if !uuid.is_empty() {
                n.act(&["nmcli", "connection", "delete", "uuid", &uuid]);
            }
        });
        let lock = ui::icon("\u{F033E}", 12);
        lock.add_css_class("muted");
        trailing.append(&forget.root);
        trailing.append(&lock);
        row.add_trailing(&trailing);
        let ssid = net.ssid.clone();
        let w = Rc::downgrade(self);
        row.on_click(move || {
            let Some(n) = w.upgrade() else { return };
            let net = n.rows.borrow().get(&ssid).map(|r| r.net.borrow().clone());
            if let Some(net) = net {
                n.pick(&net)
            }
        });
        root.append(&row.root);
        let pw_box = ui::hbox(6);
        pw_box.set_size_request(-1, 40);
        let pw = ui::field("Password", true);
        pw_box.append(&pw.root);
        let ssid = net.ssid.clone();
        let w = Rc::downgrade(self);
        let join = Pill::new("Join", move || {
            let Some(n) = w.upgrade() else { return };
            let p = n.rows.borrow().get(&ssid).map(|r| r.pw.text.text().to_string()).unwrap_or_default();
            if p.len() >= 8 {
                n.connect(&ssid, &p, false);
            }
        });
        join.set_kind(true, false);
        join.set_enabled(false);
        pw_box.append(&join.root);
        pw_box.set_visible(false);
        root.append(&pw_box);
        let jc = join.clone();
        pw.text.connect_changed(move |t| jc.set_enabled(t.text().len() >= 8));
        let ssid = net.ssid.clone();
        let w = Rc::downgrade(self);
        pw.text.connect_activate(move |t| {
            if let Some(n) = w.upgrade() {
                let p = t.text().to_string();
                if p.len() >= 8 {
                    n.connect(&ssid, &p, false);
                }
            }
        });
        let r = Rc::new(NetRow { root, row, forget, lock, pw_box, pw, join, net: RefCell::new(net.clone()) });
        self.rows.borrow_mut().insert(net.ssid.clone(), r.clone());
        r
    }

    fn update_row(&self, r: &NetRow) {
        let n = r.net.borrow();
        let joining = *self.joining.borrow() == n.ssid;
        let err = *self.error_for.borrow() == n.ssid;
        let armed = *self.confirm.borrow() == n.ssid;
        r.row.set_level(n.signal);
        r.row.set_title(&n.ssid);
        r.row.set_detail(&if joining {
            "Connecting…".into()
        } else if err {
            self.error_text.borrow().clone()
        } else if armed {
            "Click Forget again to remove".into()
        } else if n.known {
            format!("Saved · {}", n.band)
        } else {
            format!("{}{}", if n.secure { "Secured · " } else { "Open · " }, n.band)
        });
        r.row.set_danger(err);
        r.row.set_busy(joining);
        r.forget.root.set_visible(n.known && !joining);
        r.forget.set_kind(false, armed);
        r.lock.set_visible(n.secure && !n.known);
        r.pw_box.set_visible(*self.ask_for.borrow() == n.ssid);
        let _ = &r.join;
    }

    fn sync(self: &Rc<Self>, list: &gtk::Box, nets: &[Net], after: Option<&gtk::Widget>) {
        let mut prev = after.cloned();
        for n in nets {
            let r = self.net_row(n);
            let w: gtk::Widget = r.root.clone().upcast();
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

    fn render_hidden(&self) {
        let open = self.hidden_open.get();
        let enabled = self.st.borrow().enabled;
        self.hidden_box.set_visible(enabled);
        self.hidden_row.set_chevron(!open);
        self.hidden_form.set_visible(open);
        let ssid = self.hidden_ssid.text.text().to_string();
        let ef = self.error_for.borrow().clone();
        self.hidden_err.set_visible(!ef.is_empty() && ef == ssid);
        self.hidden_err.set_text(&self.error_text.borrow());
        let joining = self.joining.borrow().clone();
        self.hidden_join.set_text(if !joining.is_empty() && joining == ssid { "Connecting…" } else { "Join" });
        self.hidden_join.set_enabled(!ssid.is_empty() && joining.is_empty());
    }

    fn render(self: &Rc<Self>) {
        let st = self.st.borrow().clone();
        let cur = st.networks.iter().find(|n| n.active).cloned();
        let saved: Vec<Net> = st.networks.iter().filter(|n| n.known && !n.active).cloned().collect();
        let others: Vec<Net> = st.networks.iter().filter(|n| !n.known && !n.active).cloned().collect();
        self.head.set_sub(&if st.wired.is_some() {
            "Ethernet connected".to_string()
        } else if let Some(c) = &cur {
            c.ssid.clone()
        } else if st.enabled {
            "Not connected".into()
        } else {
            "Wi-Fi off".into()
        });
        self.wifi_sw.set(st.enabled);
        self.eth.root.set_visible(st.wired.is_some());
        self.eth.set_detail(st.wired.as_deref().unwrap_or(""));
        self.off_empty.root.set_visible(!st.enabled);

        self.cur_card.set_visible(st.enabled && cur.is_some());
        if let Some(c) = &cur {
            self.cur_row.set_level(c.signal);
            self.cur_row.set_title(&c.ssid);
            self.cur_chev.set_text(if self.show_details.get() { "\u{F0143}" } else { "\u{F0140}" });
            self.cur_details.set_visible(self.show_details.get());
            self.d_ip.set(&c.ip);
            self.d_sig.set(&format!("{}%", c.signal));
            self.d_band.set(&format!("{} · {} MHz", c.band, c.freq));
            self.d_rate.set(&c.rate);
            self.d_sec.set(if c.security.is_empty() { "Open" } else { &c.security });
            let armed = *self.confirm.borrow() == c.ssid;
            self.cur_forget.set_text(if armed { "Forget network?" } else { "Forget" });
            self.cur_forget.set_kind(false, armed);
        }

        // drop rows for networks that disappeared (or became the current one)
        let keep: std::collections::HashSet<String> = saved.iter().chain(others.iter()).map(|n| n.ssid.clone()).collect();
        self.rows.borrow_mut().retain(|s, r| {
            let k = keep.contains(s) || *self.ask_for.borrow() == *s;
            if !k {
                if let Some(p) = r.root.parent() {
                    p.downcast::<gtk::Box>().unwrap().remove(&r.root);
                }
            }
            k
        });
        self.saved_sec.root.set_visible(st.enabled && !saved.is_empty());
        self.sync(&self.saved_sec.list, &saved, None);
        let oe: gtk::Widget = self.others_empty.root.clone().upcast();
        self.sync(&self.others_list, &others, Some(&oe));

        self.find_row.root.set_visible(st.enabled);
        self.find_row.set_trailing_text(&if others.is_empty() { String::new() } else { format!("{} available", others.len()) });
        let scanning = self.scanning.get();
        self.find_sub.set_text(&if scanning { "Searching…".to_string() } else { format!("{} found", others.len()) });
        self.rescan.set_spinning(scanning);
        self.rescan.set_enabled(!scanning);
        self.others_list.set_visible(st.enabled);
        self.others_empty.root.set_visible(others.is_empty());
        let busy = !self.loaded.get() || scanning;
        self.others_empty.set(busy, if busy { "Looking for networks" } else { "No other networks nearby" });
        self.render_hidden();
    }
}

thread_local! {
    static NET: RefCell<Weak<Network>> = RefCell::new(Weak::new());
}
/// IPC "find": jump to the "Find networks" page of the open network panel.
pub fn show_find() {
    if let Some(n) = NET.with(|x| x.borrow().upgrade()) {
        if n.shown.get() {
            n.open_find();
        }
    }
}

impl Panel for Network {
    fn name(&self) -> &'static str {
        "network"
    }
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }
    fn back(self: Rc<Self>) -> bool {
        self.go_back()
    }
    fn opened(self: Rc<Self>) {
        self.stack.set_transition_type(gtk::StackTransitionType::None);
        self.stack.set_visible_child_name("main");
        self.stack.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
        self.head.root.set_visible(true);
        self.ask_for.borrow_mut().clear();
        self.error_for.borrow_mut().clear();
        self.confirm.borrow_mut().clear();
        self.hidden_open.set(false);
        self.shown.set(true);
        self.known_at.set(0.0);
        self.render();
        self.load();
        if self.timer.borrow().is_none() {
            let w = Rc::downgrade(&self);
            let mut ticks = 0u32;
            *self.timer.borrow_mut() = Some(glib::timeout_add_local(Duration::from_secs(1), move || {
                let Some(n) = w.upgrade() else { return glib::ControlFlow::Break };
                ticks += 1;
                if n.joining.borrow().is_empty() && n.ask_for.borrow().is_empty() {
                    n.load();
                    // active scanning only while the "Find networks" page is open
                    if n.page() == "find" && ticks % 15 == 0 && !n.scanning.get() {
                        n.request_scan();
                    }
                }
                glib::ControlFlow::Continue
            }));
        }
    }
    fn closed(&self) {
        self.shown.set(false);
        if let Some(id) = self.timer.borrow_mut().take() {
            id.remove();
        }
    }
}

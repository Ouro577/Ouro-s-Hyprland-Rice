// Sound: volume, output routing, input, 150% boost. Data from bar_panels.py (pactl/wpctl logic).
use crate::host::{header, Header, Panel};
use crate::ui::{self, Row, Slider, Switch};
use crate::util;
use gtk4 as gtk;
use gtk::{glib, prelude::*};
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

pub struct Audio {
    root: gtk::Box,
    head: Header,
    vol: Rc<Slider>,
    out_sec: ui::Section,
    out_rows: RefCell<Vec<Rc<Row>>>,
    out_sig: RefCell<String>,
    in_sec: ui::Section,
    mic: Rc<Slider>,
    in_box: gtk::Box,
    in_rows: RefCell<Vec<Rc<Row>>>,
    in_sig: RefCell<String>,
    boost_row: Rc<Row>,
    boost_sw: Rc<Switch>,
    st: RefCell<Value>,
    shown: Cell<bool>,
    reading: Cell<bool>,
    routing: Cell<i32>,
    timer: RefCell<Option<glib::SourceId>>,
    settle: RefCell<Option<glib::SourceId>>,
}

fn backend() -> String {
    util::home_str(".local/lib/rice/bar_panels.py")
}
fn output_icon(kind: &str) -> &'static str {
    match kind {
        "headphones" => "\u{F02CB}",
        "bluetooth" => "\u{F00AF}",
        "display" => "\u{F0379}",
        _ => "\u{F04C3}",
    }
}

impl Audio {
    pub fn new() -> Rc<Audio> {
        let root = ui::vbox(8);
        let head = header("Sound");
        root.append(&head.root);
        let vol = Slider::new("\u{F057E}", true);
        root.append(&vol.root);
        let out_sec = ui::section("Output");
        root.append(&out_sec.root);
        let in_sec = ui::section("Input");
        let mic = Slider::new("\u{F036C}", true);
        in_sec.list.append(&mic.root);
        let in_box = ui::vbox(2);
        in_sec.list.append(&in_box);
        root.append(&in_sec.root);
        root.append(&ui::divider());
        let boost_row = Row::new("\u{F075D}", "Allow up to 150%", false);
        let boost_sw = Switch::new(false);
        boost_row.add_trailing(&boost_sw.area);
        root.append(&boost_row.root);

        let a = Rc::new(Audio {
            root,
            head,
            vol,
            out_sec,
            out_rows: RefCell::new(vec![]),
            out_sig: RefCell::new(String::new()),
            in_sec,
            mic,
            in_box,
            in_rows: RefCell::new(vec![]),
            in_sig: RefCell::new(String::new()),
            boost_row,
            boost_sw,
            st: RefCell::new(Value::Null),
            shown: Cell::new(false),
            reading: Cell::new(false),
            routing: Cell::new(-1),
            timer: RefCell::new(None),
            settle: RefCell::new(None),
        });

        let w = Rc::downgrade(&a);
        a.vol.on_moved(move |v| {
            if let Some(a) = w.upgrade() {
                let boost = a.boost();
                a.st.borrow_mut()["volume"] = v.into();
                a.run(&["wpctl", "set-volume", "-l", if boost { "1.5" } else { "1.0" }, "@DEFAULT_AUDIO_SINK@", &format!("{v}%")]);
            }
        });
        let w = Rc::downgrade(&a);
        *a.vol.icon_clicked.borrow_mut() = Some(Box::new(move || {
            if let Some(a) = w.upgrade() {
                a.run(&["wpctl", "set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
            }
        }));
        let w = Rc::downgrade(&a);
        a.mic.on_moved(move |v| {
            if let Some(a) = w.upgrade() {
                a.st.borrow_mut()["mic"] = v.into();
                a.run(&["wpctl", "set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SOURCE@", &format!("{v}%")]);
            }
        });
        let w = Rc::downgrade(&a);
        *a.mic.icon_clicked.borrow_mut() = Some(Box::new(move || {
            if let Some(a) = w.upgrade() {
                a.run(&["wpctl", "set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"])
            }
        }));
        let w = Rc::downgrade(&a);
        let toggle_boost = move || {
            if let Some(a) = w.upgrade() {
                let dm = util::home_str(".local/bin/desktop-menu");
                a.run(&[&dm, "audio", "boost"]);
            }
        };
        let tb = toggle_boost.clone();
        a.boost_row.on_click(move || tb());
        a.boost_sw.on_toggled(move |_| toggle_boost());
        a.render();
        a
    }

    fn boost(&self) -> bool {
        self.st.borrow()["boost"].as_bool().unwrap_or(false)
    }

    fn run(self: &Rc<Self>, args: &[&str]) {
        util::spawn(args);
        if let Some(id) = self.settle.borrow_mut().take() {
            id.remove();
        }
        let w = Rc::downgrade(self);
        *self.settle.borrow_mut() = Some(glib::timeout_add_local_once(Duration::from_millis(150), move || {
            if let Some(a) = w.upgrade() {
                a.settle.borrow_mut().take();
                a.refresh();
            }
        }));
    }

    fn refresh(self: &Rc<Self>) {
        if self.reading.replace(true) {
            return;
        }
        let w = Rc::downgrade(self);
        util::run_then(&["python3", &backend(), "audio"], move |out, _| {
            let Some(a) = w.upgrade() else { return };
            a.reading.set(false);
            if let Ok(v) = serde_json::from_str::<Value>(&out) {
                if v.get("error").is_none() {
                    *a.st.borrow_mut() = v;
                    a.render();
                }
            }
        });
    }

    fn render(self: &Rc<Self>) {
        let st = self.st.borrow().clone();
        let b = |k: &str| st[k].as_bool().unwrap_or(false);
        let n = |k: &str| st[k].as_f64().unwrap_or(0.0);
        let available = st.get("available").and_then(|v| v.as_bool()).unwrap_or(true);
        let outputs = st["outputs"].as_array().cloned().unwrap_or_default();
        let inputs = st["inputs"].as_array().cloned().unwrap_or_default();
        let out_name = outputs.iter().find(|o| o["selected"].as_bool() == Some(true)).and_then(|o| o["title"].as_str()).unwrap_or("");
        self.head.set_sub(&if !available {
            "No output".to_string()
        } else {
            format!("{}{}", if b("muted") { "Muted · " } else { "" }, out_name)
        });
        let vol = n("volume");
        let muted = b("muted");
        self.vol.set(vol, if b("boost") { 150.0 } else { 100.0 }, muted);
        if let Some(btn) = &self.vol.btn {
            btn.set_icon(if muted || vol == 0.0 {
                "\u{F075F}"
            } else if vol < 34.0 {
                "\u{F057F}"
            } else if vol < 67.0 {
                "\u{F0580}"
            } else {
                "\u{F057E}"
            });
        }

        // outputs
        self.out_sec.root.set_visible(!outputs.is_empty());
        let sig: String = outputs.iter().map(|o| format!("{}|{}|{};", o["title"], o["detail"], o["kind"])).collect();
        if *self.out_sig.borrow() != sig {
            *self.out_sig.borrow_mut() = sig;
            while let Some(c) = self.out_sec.list.first_child() {
                self.out_sec.list.remove(&c);
            }
            let mut rows = vec![];
            for (i, o) in outputs.iter().enumerate() {
                let r = Row::new(output_icon(o["kind"].as_str().unwrap_or("")), o["title"].as_str().unwrap_or(""), false);
                r.set_detail(o["detail"].as_str().unwrap_or(""));
                let w = Rc::downgrade(self);
                r.on_click(move || {
                    let Some(a) = w.upgrade() else { return };
                    let sel = a.st.borrow()["outputs"][i]["selected"].as_bool().unwrap_or(false);
                    if sel || a.routing.get() >= 0 {
                        return;
                    }
                    a.routing.set(i as i32);
                    a.render();
                    let w2 = Rc::downgrade(&a);
                    util::run_then(&["python3", &backend(), "audio-output", &i.to_string()], move |_, _| {
                        if let Some(a) = w2.upgrade() {
                            a.routing.set(-1);
                            a.refresh();
                        }
                    });
                });
                self.out_sec.list.append(&r.root);
                rows.push(r);
            }
            *self.out_rows.borrow_mut() = rows;
        }
        for (i, r) in self.out_rows.borrow().iter().enumerate() {
            r.set_selected(outputs.get(i).and_then(|o| o["selected"].as_bool()).unwrap_or(false));
            r.set_busy(self.routing.get() == i as i32);
        }

        // input
        self.in_sec.root.set_visible(b("mic_available"));
        let mm = b("mic_muted");
        self.mic.set(n("mic"), 100.0, mm);
        if let Some(btn) = &self.mic.btn {
            btn.set_icon(if mm { "\u{F036D}" } else { "\u{F036C}" });
        }
        let ins: Vec<Value> = if inputs.len() > 1 { inputs.clone() } else { vec![] };
        let sig: String = ins.iter().map(|o| format!("{}|{};", o["title"], o["detail"])).collect();
        if *self.in_sig.borrow() != sig {
            *self.in_sig.borrow_mut() = sig;
            while let Some(c) = self.in_box.first_child() {
                self.in_box.remove(&c);
            }
            let mut rows = vec![];
            for (i, o) in ins.iter().enumerate() {
                let r = Row::new("\u{F036C}", o["title"].as_str().unwrap_or(""), false);
                r.set_detail(o["detail"].as_str().unwrap_or(""));
                let w = Rc::downgrade(self);
                r.on_click(move || {
                    let Some(a) = w.upgrade() else { return };
                    let sel = a.st.borrow()["inputs"][i]["selected"].as_bool().unwrap_or(false);
                    if !sel {
                        a.run(&["python3", &backend(), "audio-input", &i.to_string()]);
                    }
                });
                self.in_box.append(&r.root);
                rows.push(r);
            }
            *self.in_rows.borrow_mut() = rows;
        }
        for (i, r) in self.in_rows.borrow().iter().enumerate() {
            r.set_selected(ins.get(i).and_then(|o| o["selected"].as_bool()).unwrap_or(false));
        }

        let boost = b("boost");
        self.boost_row.set_detail(if boost { "Volume can go past 100%" } else { "Volume stops at 100%" });
        self.boost_sw.set(boost);
    }
}

impl Panel for Audio {
    fn name(&self) -> &'static str {
        "audio"
    }
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }
    fn opened(self: Rc<Self>) {
        let a = self.clone();
        self.shown.set(true);
        a.refresh();
        if self.timer.borrow().is_none() {
            let w = Rc::downgrade(&a);
            *self.timer.borrow_mut() = Some(glib::timeout_add_local(Duration::from_millis(1500), move || match w.upgrade() {
                Some(a) if a.shown.get() => {
                    a.refresh();
                    glib::ControlFlow::Continue
                }
                Some(a) => {
                    a.timer.borrow_mut().take();
                    glib::ControlFlow::Break
                }
                None => glib::ControlFlow::Break,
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

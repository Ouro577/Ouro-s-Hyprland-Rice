// Panel chrome: one transparent full-screen overlay layer, the card docked
// to the right screen edge, fade + 6px slide (180/220ms in, 120ms out). Escape, click outside
// or the bar button close it; only one panel is open at a time.
use crate::theme::BAR_H;
use crate::ui::{self, ease_drawer, motion, motion_off, now, out_cubic};
use gtk4 as gtk;
use gtk::{gdk, glib, prelude::*};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub trait Panel {
    fn name(&self) -> &'static str;
    fn width(&self) -> i32 {
        crate::theme::PANEL_W
    }
    fn widget(&self) -> gtk::Widget;
    fn opened(self: Rc<Self>);
    fn closed(&self) {}
    /// Escape inside a sub-page; true when handled.
    fn back(self: Rc<Self>) -> bool {
        false
    }
    fn key(self: Rc<Self>, _k: gdk::Key) -> bool {
        false
    }
}

pub struct Host {
    win: gtk::Window,
    root: gtk::Box,
    card: gtk::Box,
    panels: RefCell<Vec<Rc<dyn Panel>>>,
    open: RefCell<String>,
    current: RefCell<Option<Rc<dyn Panel>>>,
    phase: Cell<u8>, // 0 hidden, 1 opening/open, 2 closing
    t0: Cell<f64>,
    ticking: Cell<bool>,
    pub on_change: RefCell<Option<Box<dyn Fn(&str)>>>,
}

impl Host {
    pub fn new() -> Rc<Host> {
        let win = gtk::Window::new();
        win.add_css_class("rb");
        win.set_decorated(false);
        win.init_layer_shell();
        win.set_layer(Layer::Overlay);
        win.set_namespace(Some("rice-panel"));
        for e in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            win.set_anchor(e, true);
        }
        win.set_exclusive_zone(-1);
        win.set_keyboard_mode(KeyboardMode::Exclusive);
        let root = ui::vbox(0);
        root.set_hexpand(true);
        root.set_vexpand(true);
        let card = ui::vbox(8);
        card.add_css_class("card");
        card.set_halign(gtk::Align::End);
        card.set_valign(gtk::Align::Start);
        card.set_margin_end(12);
        card.set_margin_top(BAR_H + 4 - 6);
        root.append(&card);
        win.set_child(Some(&root));
        let h = Rc::new(Host {
            win,
            root,
            card,
            panels: RefCell::new(vec![]),
            open: RefCell::new(String::new()),
            current: RefCell::new(None),
            phase: Cell::new(0),
            t0: Cell::new(0.0),
            ticking: Cell::new(false),
            on_change: RefCell::new(None),
        });

        // click anywhere outside the card closes
        let g = gtk::GestureClick::new();
        g.set_button(0);
        let w = Rc::downgrade(&h);
        g.connect_pressed(move |_, _, x, y| {
            if let Some(h) = w.upgrade() {
                let inside = h
                    .card
                    .compute_bounds(&h.root)
                    .map(|b| b.contains_point(&gtk::graphene::Point::new(x as f32, y as f32)))
                    .unwrap_or(false);
                if !inside {
                    h.close();
                }
            }
        });
        h.root.add_controller(g);

        let k = gtk::EventControllerKey::new();
        k.set_propagation_phase(gtk::PropagationPhase::Capture);
        let w = Rc::downgrade(&h);
        k.connect_key_pressed(move |_, key, _, _| {
            let Some(h) = w.upgrade() else { return glib::Propagation::Proceed };
            let Some(p) = h.current.borrow().clone() else { return glib::Propagation::Proceed };
            if h.phase.get() != 1 {
                return glib::Propagation::Proceed;
            }
            if p.clone().key(key) {
                return glib::Propagation::Stop;
            }
            if key == gdk::Key::Escape {
                if !p.clone().back() {
                    h.close();
                }
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        h.win.add_controller(k);
        h
    }

    pub fn add(&self, p: Rc<dyn Panel>) {
        self.panels.borrow_mut().push(p);
    }

    pub fn is_open(&self, name: &str) -> bool {
        self.phase.get() == 1 && *self.open.borrow() == name
    }
    pub fn open_name(&self) -> String {
        if self.phase.get() == 1 { self.open.borrow().clone() } else { String::new() }
    }

    pub fn toggle(self: &Rc<Self>, name: &str, mon: Option<gdk::Monitor>) {
        if self.is_open(name) {
            self.close()
        } else {
            self.open(name, mon)
        }
    }

    pub fn open(self: &Rc<Self>, name: &str, mon: Option<gdk::Monitor>) {
        let Some(p) = self.panels.borrow().iter().find(|p| p.name() == name).cloned() else { return };
        if let Some(m) = mon {
            if self.win.monitor().as_ref() != Some(&m) {
                if self.win.is_visible() {
                    self.win.set_visible(false);
                }
                self.win.set_monitor(Some(&m));
            }
        }
        if let Some(old) = self.current.borrow_mut().take() {
            if old.name() != name || self.phase.get() != 1 {
                old.closed();
            }
            self.card.remove(&old.widget());
        }
        self.card.set_size_request(p.width(), -1);
        self.card.append(&p.widget());
        *self.current.borrow_mut() = Some(p.clone());
        *self.open.borrow_mut() = name.to_string();
        let was_open = self.phase.get() == 1;
        self.phase.set(1);
        if !was_open {
            self.t0.set(now());
            self.card.set_opacity(0.0);
            self.card.set_margin_top(BAR_H + 4 - 6);
        }
        self.win.set_visible(true);
        p.clone().opened();
        GtkWindowExt::set_focus(&self.win, None::<&gtk::Widget>);
        self.kick();
        self.notify();
    }

    pub fn close(self: &Rc<Self>) {
        if self.phase.get() != 1 {
            return;
        }
        self.phase.set(2);
        self.t0.set(now());
        if let Some(p) = self.current.borrow().as_ref() {
            p.closed();
        }
        self.kick();
        self.notify();
    }

    fn notify(&self) {
        let n = self.open_name();
        if let Some(f) = self.on_change.borrow().as_ref() {
            f(&n)
        }
    }

    fn kick(self: &Rc<Self>) {
        if self.ticking.get() {
            return;
        }
        self.ticking.set(true);
        let w = Rc::downgrade(self);
        self.card.add_tick_callback(move |_, _| {
            let Some(h) = w.upgrade() else { return glib::ControlFlow::Break };
            let e = if motion_off() { 1e9 } else { now() - h.t0.get() };
            match h.phase.get() {
                1 => {
                    let o = out_cubic((e / motion::PANEL_FADE).min(1.0));
                    let y = ease_drawer((e / motion::PANEL_MOVE).min(1.0));
                    h.card.set_opacity(o);
                    h.card.set_margin_top(BAR_H + 4 - (8.0 * (1.0 - y)).round() as i32);
                    if e >= motion::PANEL_MOVE {
                        h.ticking.set(false);
                        return glib::ControlFlow::Break;
                    }
                }
                2 => {
                    let t = out_cubic((e / motion::PANEL_EXIT).min(1.0));
                    h.card.set_opacity(1.0 - t);
                    h.card.set_margin_top(BAR_H + 4 - (4.0 * t).round() as i32);
                    if e >= motion::PANEL_EXIT {
                        h.phase.set(0);
                        h.win.set_visible(false);
                        if let Some(p) = h.current.borrow_mut().take() {
                            h.card.remove(&p.widget());
                        }
                        h.ticking.set(false);
                        return glib::ControlFlow::Break;
                    }
                }
                _ => {
                    h.ticking.set(false);
                    return glib::ControlFlow::Break;
                }
            }
            glib::ControlFlow::Continue
        });
    }

    pub fn clear_focus(&self) {
        GtkWindowExt::set_focus(&self.win, None::<&gtk::Widget>);
    }
}

/// Header row: title + subtitle, optional trailing control (28px tall, 4px inset).
pub struct Header {
    pub root: gtk::Box,
    pub sub: gtk::Label,
    pub trailing: gtk::Box,
}
pub fn header(title: &str) -> Header {
    let root = ui::hbox(8);
    root.set_size_request(-1, 28);
    let col = ui::vbox(0);
    col.set_margin_start(4);
    col.add_css_class("hdrcol");
    col.set_valign(gtk::Align::Center);
    col.set_hexpand(true);
    let t = ui::elabel(title, &["ptitle"]);
    let s = ui::elabel("", &["psub"]);
    s.set_visible(false);
    col.append(&t);
    col.append(&s);
    let trailing = ui::hbox(8);
    trailing.set_valign(gtk::Align::Center);
    root.append(&col);
    root.append(&trailing);
    Header { root, sub: s, trailing }
}
impl Header {
    pub fn set_sub(&self, s: &str) {
        if self.sub.text() != s {
            self.sub.set_text(s)
        }
        self.sub.set_visible(!s.is_empty());
    }
}

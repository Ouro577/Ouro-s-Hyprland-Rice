// Widget kit: GTK ports of BarButton, PanelRow, Slider, Switch, Segmented, Section,
// Divider, IconButton, Icon, Tooltip, EmptyState, plus drawn signal bars and cover art.
use crate::theme::{self, Rgba};
use gtk4 as gtk;
use gtk::{cairo, gdk, glib, pango, prelude::*};
use std::cell::{Cell, RefCell};
use std::f64::consts::PI;
use std::rc::Rc;
use std::time::Duration;

pub type Cb = Rc<RefCell<Option<Box<dyn Fn()>>>>;
pub fn cb() -> Cb {
    Rc::new(RefCell::new(None))
}
pub fn fire(c: &Cb) {
    if let Some(f) = c.borrow().as_ref() {
        f()
    }
}

// ---------- drawn widgets: redraw on theme change ----------
thread_local! {
    static DRAWN: RefCell<Vec<glib::WeakRef<gtk::DrawingArea>>> = const { RefCell::new(Vec::new()) };
}
fn register(a: &gtk::DrawingArea) {
    DRAWN.with(|d| {
        let mut d = d.borrow_mut();
        d.retain(|w| w.upgrade().is_some());
        d.push(a.downgrade());
    });
}
pub fn redraw_all() {
    DRAWN.with(|d| d.borrow().iter().filter_map(|w| w.upgrade()).for_each(|a| a.queue_draw()));
}

// ---------- tweens ----------
pub fn now() -> f64 {
    glib::monotonic_time() as f64 / 1000.0
}
// Motion tokens (emilkowalski/skills review-animations/STANDARDS.md): ease-out for anything
// entering/exiting, never ease-in; UI under 300 ms; press 160 ms; popovers ~200 ms.
pub mod motion {
    pub const PRESS: f64 = 160.0;
    pub const CONTROL: f64 = 180.0; // switches, sliders, segmented
    pub const PANEL_FADE: f64 = 200.0;
    pub const PANEL_MOVE: f64 = 260.0;
    pub const PANEL_EXIT: f64 = 150.0;
}
/// cubic-bezier(x1,y1,x2,y2) evaluated at progress t (Newton + bisection on x).
pub fn bezier(x1: f64, y1: f64, x2: f64, y2: f64, t: f64) -> f64 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let c = |a: f64, b: f64, s: f64| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s * s * s;
    let (mut lo, mut hi, mut s) = (0.0, 1.0, t);
    for _ in 0..20 {
        let x = c(x1, x2, s) - t;
        if x.abs() < 1e-5 {
            break;
        }
        if x > 0.0 { hi = s } else { lo = s }
        s = (lo + hi) / 2.0;
    }
    c(y1, y2, s)
}
/// Strong UI ease-out: cubic-bezier(0.23, 1, 0.32, 1).
pub fn out_cubic(t: f64) -> f64 {
    bezier(0.23, 1.0, 0.32, 1.0, t)
}
/// iOS sheet/drawer curve: cubic-bezier(0.32, 0.72, 0, 1).
pub fn ease_drawer(t: f64) -> f64 {
    bezier(0.32, 0.72, 0.0, 1.0, t)
}
/// Animations disabled system-wide (reduced motion) -> durations collapse to 0.
pub fn motion_off() -> bool {
    gtk::Settings::default().map(|s| !s.is_gtk_enable_animations()).unwrap_or(false)
}

#[derive(Clone, Copy)]
pub struct Tween {
    from: f64,
    to: f64,
    t0: f64,
    dur: f64,
}
impl Tween {
    pub fn new(v: f64) -> Self {
        Tween { from: v, to: v, t0: 0.0, dur: 0.0 }
    }
    pub fn get(&self) -> f64 {
        if self.dur <= 0.0 {
            return self.to;
        }
        let t = ((now() - self.t0) / self.dur).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * out_cubic(t)
    }
    pub fn busy(&self) -> bool {
        self.dur > 0.0 && now() - self.t0 < self.dur
    }
    pub fn go(&mut self, to: f64, dur: f64) {
        if (to - self.to).abs() < 1e-9 {
            return;
        }
        self.from = self.get();
        self.to = to;
        self.t0 = now();
        self.dur = if motion_off() { 0.0 } else { dur };
    }
    pub fn set(&mut self, v: f64) {
        self.from = v;
        self.to = v;
        self.dur = 0.0;
    }
}

/// Keep redrawing `a` while `busy()` says so.
pub fn animate(a: &gtk::DrawingArea, ticking: &Rc<Cell<bool>>, busy: impl Fn() -> bool + 'static) {
    a.queue_draw();
    if ticking.get() {
        return;
    }
    ticking.set(true);
    let t = ticking.clone();
    a.add_tick_callback(move |w, _| {
        w.queue_draw();
        if busy() {
            glib::ControlFlow::Continue
        } else {
            t.set(false);
            glib::ControlFlow::Break
        }
    });
}

fn rrect(cr: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0);
    cr.new_sub_path();
    cr.arc(x + w - r, y + r, r, -PI / 2.0, 0.0);
    cr.arc(x + w - r, y + h - r, r, 0.0, PI / 2.0);
    cr.arc(x + r, y + h - r, r, PI / 2.0, PI);
    cr.arc(x + r, y + r, r, PI, 1.5 * PI);
    cr.close_path();
}

// ---------- basics ----------
pub fn label(text: &str, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    for c in classes {
        l.add_css_class(c);
    }
    l.set_xalign(0.0);
    l
}

/// Elided single-line label that never asks for more width than it gets.
pub fn elabel(text: &str, classes: &[&str]) -> gtk::Label {
    let l = label(text, classes);
    l.set_ellipsize(pango::EllipsizeMode::End);
    l.set_max_width_chars(1);
    l.set_hexpand(true);
    l.set_single_line_mode(true);
    l
}

pub fn icon(glyph: &str, size: i32) -> gtk::Label {
    let l = gtk::Label::new(Some(glyph));
    l.add_css_class("icon");
    l.add_css_class(&format!("i{size}"));
    l.set_xalign(0.5);
    l.set_yalign(0.5);
    l.set_halign(gtk::Align::Center);
    l.set_valign(gtk::Align::Center);
    l
}

pub fn hbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, spacing)
}
pub fn vbox(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

pub fn spinner(size: i32) -> gtk::Label {
    let l = icon("\u{F0450}", size);
    l.add_css_class("spin");
    l.add_css_class("muted");
    l
}

pub fn set_class(w: &impl IsA<gtk::Widget>, class: &str, on: bool) {
    if on {
        w.add_css_class(class)
    } else {
        w.remove_css_class(class)
    }
}

/// Click handling with a `pressed` class (Qt MouseArea.pressed). `f(button)` fires on release inside.
pub fn clickable(w: &impl IsA<gtk::Widget>, buttons_all: bool, f: impl Fn(u32) + 'static) {
    let w = w.as_ref().clone();
    w.set_cursor_from_name(Some("pointer"));
    let g = gtk::GestureClick::new();
    g.set_button(if buttons_all { 0 } else { 1 });
    let wp = w.clone();
    g.connect_pressed(move |g, _, _, _| {
        g.set_state(gtk::EventSequenceState::Claimed);
        wp.add_css_class("pressed");
    });
    let wr = w.clone();
    g.connect_released(move |g, _, x, y| {
        wr.remove_css_class("pressed");
        if wr.contains(x, y) && !wr.has_css_class("disabled") {
            f(g.current_button());
        }
    });
    let ws = w.clone();
    g.connect_stopped(move |_| ws.remove_css_class("pressed"));
    let wc = w.clone();
    g.connect_cancel(move |_, _| wc.remove_css_class("pressed"));
    w.add_controller(g);
}

pub fn on_scroll(w: &impl IsA<gtk::Widget>, f: impl Fn(f64) + 'static) {
    let s = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE);
    s.connect_scroll(move |_, _, dy| {
        if dy != 0.0 {
            f(-dy) // >0 = wheel up, like Qt angleDelta.y
        }
        glib::Propagation::Stop
    });
    w.add_controller(s);
}

// ---------- tooltip ----------
pub struct Tip {
    pop: gtk::Popover,
    label: gtk::Label,
    timer: RefCell<Option<glib::SourceId>>,
    pub text: RefCell<String>,
    pub blocked: Cell<bool>,
}
impl Tip {
    pub fn attach(target: &impl IsA<gtk::Widget>, align: &str, hover_driven: bool) -> Rc<Tip> {
        let pop = gtk::Popover::new();
        pop.add_css_class("tip");
        pop.set_autohide(false);
        pop.set_has_arrow(false);
        pop.set_can_target(false);
        pop.set_can_focus(false);
        pop.set_position(gtk::PositionType::Bottom);
        pop.set_offset(0, 8);
        pop.set_halign(match align {
            "left" => gtk::Align::Start,
            "right" => gtk::Align::End,
            _ => gtk::Align::Center,
        });
        let label = gtk::Label::new(None);
        label.set_wrap(true);
        label.set_max_width_chars(48);
        label.set_xalign(0.0);
        pop.set_child(Some(&label));
        pop.set_parent(target.as_ref());
        let tip = Rc::new(Tip { pop, label, timer: RefCell::new(None), text: RefCell::new(String::new()), blocked: Cell::new(false) });
        if hover_driven {
            let m = gtk::EventControllerMotion::new();
            let t = Rc::downgrade(&tip);
            m.connect_enter(move |_, _, _| {
                if let Some(t) = t.upgrade() {
                    t.arm()
                }
            });
            let t = Rc::downgrade(&tip);
            m.connect_leave(move |_| {
                if let Some(t) = t.upgrade() {
                    t.hide()
                }
            });
            target.add_controller(m);
        }
        tip
    }
    pub fn set_text(&self, s: &str) {
        if *self.text.borrow() != s {
            *self.text.borrow_mut() = s.to_string();
            self.label.set_text(s);
            if s.is_empty() {
                self.pop.popdown();
            }
        }
    }
    pub fn arm(self: &Rc<Self>) {
        self.cancel();
        let t = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(Duration::from_millis(400), move || {
            if let Some(t) = t.upgrade() {
                t.timer.borrow_mut().take();
                t.show_now();
            }
        });
        *self.timer.borrow_mut() = Some(id);
    }
    pub fn show_now(&self) {
        if !self.text.borrow().is_empty() && !self.blocked.get() {
            self.pop.popup();
        }
    }
    fn cancel(&self) {
        if let Some(id) = self.timer.borrow_mut().take() {
            id.remove();
        }
    }
    pub fn hide(&self) {
        self.cancel();
        self.pop.popdown();
    }
}

// ---------- bar button ----------
pub struct BarButton {
    pub root: gtk::Box,
    content: gtk::Box,
    icon: gtk::Label,
    text: gtk::Label,
    pub bars: Option<Bars>,
    pub tip: Rc<Tip>,
    interactive: bool,
}
pub struct BarOpts<'a> {
    pub icon: &'a str,
    pub text: &'a str,
    pub icon_size: i32,
    pub pad: i32,
    pub tabular: bool,
    pub interactive: bool,
    pub align: &'a str,
    pub min_width: i32,
    pub bars: bool,
}
impl Default for BarOpts<'_> {
    fn default() -> Self {
        BarOpts { icon: "", text: "", icon_size: 16, pad: 8, tabular: false, interactive: true, align: "center", min_width: 0, bars: false }
    }
}
impl BarButton {
    pub fn new(o: BarOpts) -> Rc<BarButton> {
        let root = hbox(0);
        root.add_css_class("bb");
        root.set_hexpand(false);
        root.set_valign(gtk::Align::Center);
        if o.pad != 8 {
            root.add_css_class(&format!("pad{}", o.pad));
        }
        if o.interactive {
            root.add_css_class("interactive");
        }
        if o.min_width > 0 {
            root.set_size_request(o.min_width, 28);
        }
        let content = hbox(0);
        content.add_css_class("content");
        content.set_halign(gtk::Align::Center);
        content.set_hexpand(true);
        let ic = icon(o.icon, o.icon_size);
        let text = label(o.text, &["txt"]);
        if o.tabular {
            text.add_css_class("tnum");
        }
        text.set_valign(gtk::Align::Center);
        content.append(&ic);
        let bars = if o.bars {
            let b = Bars::new(16);
            b.area.set_visible(false);
            content.append(&b.area);
            Some(b)
        } else {
            None
        };
        content.append(&text);
        root.append(&content);
        let tip = Tip::attach(&root, o.align, true);
        let b = Rc::new(BarButton { root, content, icon: ic, text, bars, tip, interactive: o.interactive });
        b.set_icon(o.icon);
        b.set_text(o.text);
        b
    }
    fn relayout(&self) {
        let has_icon = self.icon.is_visible() || self.bars.as_ref().is_some_and(|b| b.area.is_visible());
        self.content.set_spacing(if has_icon && self.text.is_visible() { 6 } else { 0 });
    }
    pub fn set_icon(&self, g: &str) {
        if self.icon.text() != g {
            self.icon.set_text(g);
        }
        self.icon.set_visible(!g.is_empty());
        self.relayout();
    }
    /// Show drawn signal bars (level 1..4) instead of the glyph; None = glyph.
    pub fn set_bars(&self, level: Option<u8>) {
        if let Some(b) = &self.bars {
            b.area.set_visible(level.is_some());
            if let Some(l) = level {
                b.set(l, BarInk::Fg);
                self.icon.set_visible(false);
            }
        }
        self.relayout();
    }
    pub fn set_text(&self, t: &str) {
        if self.text.text() != t {
            self.text.set_text(t);
        }
        self.text.set_visible(!t.is_empty());
        self.relayout();
    }
    pub fn set_hint(&self, h: &str) {
        self.tip.set_text(h);
    }
    pub fn set_muted(&self, m: bool) {
        set_class(&self.icon, "muted", m);
        set_class(&self.text, "muted", m);
    }
    pub fn set_active(&self, v: bool) {
        set_class(&self.root, "active", v);
    }
    pub fn set_attention(&self, v: bool) {
        set_class(&self.root, "attention", v);
    }
    pub fn set_open(&self, v: bool) {
        set_class(&self.root, "open", v);
        self.tip.blocked.set(v);
        if v {
            self.tip.hide();
        }
    }
    pub fn on_click(self: &Rc<Self>, f: impl Fn(u32) + 'static) {
        if !self.interactive {
            return;
        }
        let tip = self.tip.clone();
        clickable(&self.root, true, move |b| {
            tip.hide();
            f(b)
        });
    }
    pub fn on_wheel(&self, f: impl Fn(f64) + 'static) {
        on_scroll(&self.root, f);
    }
}

/// 8px | 1px | 8px group separator (with the 4px row spacing on each side).
pub fn rule() -> gtk::Box {
    let b = hbox(0);
    b.set_size_request(9, 28);
    b.set_valign(gtk::Align::Center);
    b.set_hexpand(false);
    let l = hbox(0);
    l.add_css_class("rule");
    l.set_halign(gtk::Align::Center);
    l.set_valign(gtk::Align::Center);
    l.set_hexpand(true);
    b.append(&l);
    b
}

// ---------- signal bars ----------
#[derive(Clone, Copy, PartialEq)]
pub enum BarInk {
    Fg,
    Ink,
}
#[derive(Clone)]
pub struct Bars {
    pub area: gtk::DrawingArea,
    st: Rc<Cell<(u8, BarInk)>>,
}
pub fn signal_level(s: u32) -> u8 {
    if s >= 75 {
        4
    } else if s >= 50 {
        3
    } else if s >= 25 {
        2
    } else {
        1
    }
}
impl Bars {
    pub fn new(size: i32) -> Bars {
        let area = gtk::DrawingArea::new();
        area.set_content_width(size);
        area.set_content_height(size);
        area.set_valign(gtk::Align::Center);
        area.set_halign(gtk::Align::Center);
        let st = Rc::new(Cell::new((4u8, BarInk::Fg)));
        let s = st.clone();
        area.set_draw_func(move |_, cr, w, h| {
            let th = theme::t();
            let (level, ink) = s.get();
            let c = if ink == BarInk::Ink { th.accent_ink } else { th.fg };
            let (w, h) = (w as f64, h as f64);
            // 4 bars, 1px gaps scaled, bottom aligned, heights 30/53/76/100% of the box.
            let gap = (w / 8.0).max(1.5).round();
            let bw = ((w - 3.0 * gap) / 4.0).floor();
            let total = bw * 4.0 + gap * 3.0;
            let x0 = ((w - total) / 2.0).round();
            let pad = (h * 0.1).round();
            let full = h - 2.0 * pad;
            for i in 0..4 {
                let bh = (full * (0.3 + 0.2333 * i as f64)).round();
                let x = x0 + i as f64 * (bw + gap);
                let y = pad + full - bh;
                if i < level as i32 {
                    c.cairo(cr)
                } else {
                    c.alpha(0.28 * c.a).cairo(cr)
                }
                rrect(cr, x, y, bw, bh, 1.0);
                let _ = cr.fill();
            }
        });
        register(&area);
        Bars { area, st }
    }
    pub fn set(&self, level: u8, ink: BarInk) {
        if self.st.get() != (level, ink) {
            self.st.set((level, ink));
            self.area.queue_draw();
        }
    }
}

// ---------- icon button ----------
#[derive(Clone)]
pub struct IconButton {
    pub root: gtk::Box,
    pub icon: gtk::Label,
}
impl IconButton {
    pub fn new(glyph: &str, size: i32, icon_size: i32, f: impl Fn() + 'static) -> IconButton {
        let root = hbox(0);
        root.add_css_class("ib");
        root.set_hexpand(false);
        root.set_size_request(size, size);
        root.set_valign(gtk::Align::Center);
        root.set_halign(gtk::Align::Start);
        let ic = icon(glyph, icon_size);
        ic.set_hexpand(true);
        root.append(&ic);
        clickable(&root, false, move |_| f());
        IconButton { root, icon: ic }
    }
    pub fn set_icon(&self, g: &str) {
        if self.icon.text() != g {
            self.icon.set_text(g)
        }
    }
    pub fn set_muted(&self, m: bool) {
        set_class(&self.icon, "muted", m)
    }
    pub fn set_enabled(&self, e: bool) {
        set_class(&self.root, "disabled", !e)
    }
    pub fn set_spinning(&self, s: bool) {
        set_class(&self.icon, "spin", s)
    }
}

// ---------- pill ----------
#[derive(Clone)]
pub struct Pill {
    pub root: gtk::Box,
    pub label: gtk::Label,
}
impl Pill {
    pub fn new(text: &str, f: impl Fn() + 'static) -> Pill {
        let root = hbox(0);
        root.add_css_class("pill");
        root.set_hexpand(false);
        root.set_valign(gtk::Align::Center);
        root.set_halign(gtk::Align::Start);
        let l = gtk::Label::new(Some(text));
        l.set_hexpand(true);
        root.append(&l);
        clickable(&root, false, move |_| f());
        Pill { root, label: l }
    }
    pub fn set_text(&self, t: &str) {
        if self.label.text() != t {
            self.label.set_text(t)
        }
    }
    pub fn set_kind(&self, primary: bool, danger: bool) {
        set_class(&self.root, "primary", primary);
        set_class(&self.root, "danger", danger);
    }
    pub fn set_enabled(&self, e: bool) {
        set_class(&self.root, "disabled", !e)
    }
}

// ---------- panel row ----------
pub struct Row {
    pub root: gtk::Box,
    well: gtk::Box,
    icon: gtk::Label,
    pub bars: Option<Bars>,
    title: gtk::Label,
    detail: gtk::Label,
    trailing_text: gtk::Label,
    spin: gtk::Label,
    check: gtk::Label,
    chevron: gtk::Label,
    pub tail: gtk::Box,
    pub has_trailing: Cell<bool>,
    selected: Cell<bool>,
    busy: Cell<bool>,
    fixed_h: Cell<i32>,
    pub click: Cb,
}
impl Row {
    pub fn new(icon_glyph: &str, title: &str, with_bars: bool) -> Rc<Row> {
        let root = hbox(0);
        root.add_css_class("row");
        root.add_css_class("interactive");
        let well = hbox(0);
        well.add_css_class("well");
        well.set_hexpand(false);
        well.set_valign(gtk::Align::Center);
        well.set_margin_start(6);
        well.set_size_request(28, 28);
        let ic = icon(icon_glyph, 14);
        ic.set_hexpand(true);
        well.append(&ic);
        let bars = if with_bars {
            let b = Bars::new(14);
            b.area.set_hexpand(true);
            well.append(&b.area);
            ic.set_visible(false);
            Some(b)
        } else {
            None
        };
        let col = vbox(1);
        col.set_valign(gtk::Align::Center);
        col.set_hexpand(true);
        col.set_margin_start(10);
        let t = elabel(title, &["rtitle"]);
        let d = elabel("", &["rdetail"]);
        d.set_visible(false);
        col.append(&t);
        col.append(&d);
        let tail = hbox(6);
        tail.set_margin_start(8);
        tail.set_margin_end(8);
        tail.set_valign(gtk::Align::Center);
        let tt = label("", &["s11", "muted"]);
        tt.set_visible(false);
        let spin = spinner(14);
        spin.set_visible(false);
        let check = icon("\u{F012C}", 14);
        check.set_visible(false);
        let chevron = icon("\u{F0142}", 14);
        chevron.add_css_class("muted");
        chevron.set_visible(false);
        let custom = hbox(6);
        custom.set_valign(gtk::Align::Center);
        tail.append(&tt);
        tail.append(&spin);
        tail.append(&check);
        tail.append(&chevron);
        tail.append(&custom);
        root.append(&well);
        root.append(&col);
        root.append(&tail);
        let r = Rc::new(Row {
            root,
            well,
            icon: ic,
            bars,
            title: t,
            detail: d,
            trailing_text: tt,
            spin,
            check,
            chevron,
            tail: custom,
            has_trailing: Cell::new(false),
            selected: Cell::new(false),
            busy: Cell::new(false),
            fixed_h: Cell::new(0),
            click: cb(),
        });
        r.set_icon(icon_glyph);
        r.size();
        let c = r.click.clone();
        clickable(&r.root, false, move |_| fire(&c));
        r
    }
    pub fn on_click(&self, f: impl Fn() + 'static) {
        *self.click.borrow_mut() = Some(Box::new(f));
    }
    fn size(&self) {
        let h = if self.fixed_h.get() > 0 {
            self.fixed_h.get()
        } else if self.detail.is_visible() {
            48
        } else {
            40
        };
        self.root.set_size_request(-1, h);
    }
    pub fn set_height(&self, h: i32) {
        self.fixed_h.set(h);
        self.size();
    }
    pub fn set_icon(&self, g: &str) {
        let show = !g.is_empty() || self.bars.is_some();
        self.well.set_visible(show);
        if self.icon.text() != g {
            self.icon.set_text(g);
        }
        self.title.parent().unwrap().set_margin_start(if show { 10 } else { 10 });
    }
    pub fn set_level(&self, s: u32) {
        if let Some(b) = &self.bars {
            b.set(signal_level(s), if self.selected.get() { BarInk::Ink } else { BarInk::Fg });
        }
    }
    pub fn set_title(&self, t: &str) {
        if self.title.text() != t {
            self.title.set_text(t)
        }
    }
    pub fn set_detail(&self, d: &str) {
        if self.detail.text() != d {
            self.detail.set_text(d)
        }
        if self.detail.is_visible() != !d.is_empty() {
            self.detail.set_visible(!d.is_empty());
            self.size();
        }
    }
    fn tails(&self) {
        self.check.set_visible(self.selected.get() && !self.busy.get() && !self.has_trailing.get());
        self.spin.set_visible(self.busy.get());
    }
    pub fn set_selected(&self, v: bool) {
        self.selected.set(v);
        set_class(&self.root, "selected", v);
        if let Some(b) = &self.bars {
            let (l, _) = b.st.get();
            b.set(l, if v { BarInk::Ink } else { BarInk::Fg });
        }
        self.tails();
    }
    pub fn set_busy(&self, v: bool) {
        self.busy.set(v);
        self.tails();
    }
    pub fn set_danger(&self, v: bool) {
        set_class(&self.root, "danger", v)
    }
    pub fn set_chevron(&self, v: bool) {
        self.chevron.set_visible(v)
    }
    pub fn set_trailing_text(&self, t: &str) {
        self.trailing_text.set_text(t);
        self.trailing_text.set_visible(!t.is_empty());
    }
    pub fn set_interactive(&self, v: bool) {
        set_class(&self.root, "interactive", v);
        self.root.set_cursor_from_name(if v { Some("pointer") } else { None });
        self.root.set_can_target(v);
    }
    pub fn add_trailing(&self, w: &impl IsA<gtk::Widget>) {
        self.has_trailing.set(true);
        self.tail.append(w);
        self.tails();
    }
}

// ---------- section / divider / empty state ----------
pub struct Section {
    pub root: gtk::Box,
    pub head: gtk::Box,
    pub list: gtk::Box,
}
pub fn section(text: &str) -> Section {
    let root = vbox(4);
    let head = hbox(0);
    head.set_size_request(-1, 20);
    let l = label(text, &["slabel"]);
    l.set_margin_start(4);
    l.set_hexpand(true);
    l.set_valign(gtk::Align::Center);
    head.append(&l);
    head.set_visible(!text.is_empty());
    let list = vbox(2);
    root.append(&head);
    root.append(&list);
    Section { root, head, list }
}

pub fn divider() -> gtk::Box {
    let b = hbox(0);
    b.add_css_class("divider");
    b.set_margin_start(4);
    b.set_margin_end(4);
    b.set_size_request(-1, 1);
    b
}

pub struct Empty {
    pub root: gtk::Box,
    icon: gtk::Label,
    text: gtk::Label,
    glyph: RefCell<String>,
}
impl Empty {
    pub fn new(glyph: &str, text: &str) -> Rc<Empty> {
        let root = vbox(6);
        root.set_size_request(-1, 64);
        let inner = vbox(6);
        inner.set_valign(gtk::Align::Center);
        inner.set_vexpand(true);
        let ic = icon(glyph, 18);
        ic.add_css_class("muted");
        let t = label(text, &["s12", "muted"]);
        t.set_halign(gtk::Align::Center);
        t.set_xalign(0.5);
        inner.append(&ic);
        inner.append(&t);
        root.append(&inner);
        Rc::new(Empty { root, icon: ic, text: t, glyph: RefCell::new(glyph.into()) })
    }
    pub fn set(&self, busy: bool, text: &str) {
        let g = if busy { "\u{F0450}".to_string() } else { self.glyph.borrow().clone() };
        if self.icon.text() != g {
            self.icon.set_text(&g)
        }
        set_class(&self.icon, "spin", busy);
        if self.text.text() != text {
            self.text.set_text(text)
        }
    }
}

// ---------- switch (36x20) ----------
pub struct Switch {
    pub area: gtk::DrawingArea,
    checked: Cell<bool>,
    pos: Rc<RefCell<Tween>>,
    ticking: Rc<Cell<bool>>,
    pub toggled: Rc<RefCell<Option<Box<dyn Fn(bool)>>>>,
}
impl Switch {
    pub fn new(checked: bool) -> Rc<Switch> {
        let area = gtk::DrawingArea::new();
        area.set_content_width(36);
        area.set_content_height(20);
        area.set_valign(gtk::Align::Center);
        let pos = Rc::new(RefCell::new(Tween::new(if checked { 1.0 } else { 0.0 })));
        let p = pos.clone();
        area.set_draw_func(move |_, cr, _, _| {
            let th = theme::t();
            let t = p.borrow().get();
            th.track().mix(th.accent, t).cairo(cr);
            rrect(cr, 0.0, 0.0, 36.0, 20.0, 10.0);
            let _ = cr.fill();
            th.fg.mix(th.accent_ink, t).cairo(cr);
            cr.arc(2.0 + 8.0 + t * 16.0, 10.0, 8.0, 0.0, 2.0 * PI);
            let _ = cr.fill();
        });
        register(&area);
        let s = Rc::new(Switch { area, checked: Cell::new(checked), pos, ticking: Rc::new(Cell::new(false)), toggled: Rc::new(RefCell::new(None)) });
        let w = Rc::downgrade(&s);
        clickable(&s.area, false, move |_| {
            if let Some(s) = w.upgrade() {
                let v = !s.checked.get();
                if let Some(f) = s.toggled.borrow().as_ref() {
                    f(v)
                }
            }
        });
        s
    }
    pub fn on_toggled(&self, f: impl Fn(bool) + 'static) {
        *self.toggled.borrow_mut() = Some(Box::new(f));
    }
    pub fn set(&self, v: bool) {
        if self.checked.get() == v {
            return;
        }
        self.checked.set(v);
        self.pos.borrow_mut().go(if v { 1.0 } else { 0.0 }, motion::CONTROL);
        let p = self.pos.clone();
        animate(&self.area, &self.ticking, move || p.borrow().busy());
    }
}

// ---------- slider ----------
struct SliderSt {
    value: f64,
    max: f64,
    step: f64,
    live: f64,
    muted: bool,
    hover: bool,
    pressed: bool,
    drag_x: f64,
    ratio: Tween,
    groove: Tween,
    knob: Tween,
    commit: Option<glib::SourceId>,
}
pub struct Slider {
    pub root: gtk::Box,
    pub btn: Option<IconButton>,
    area: gtk::DrawingArea,
    readout: gtk::Label,
    st: Rc<RefCell<SliderSt>>,
    ticking: Rc<Cell<bool>>,
    pub moved: Rc<RefCell<Option<Box<dyn Fn(i32)>>>>,
    pub icon_clicked: Cb,
}
impl Slider {
    pub fn new(glyph: &str, show_icon: bool) -> Rc<Slider> {
        let root = hbox(0);
        root.set_size_request(-1, 36);
        let icon_clicked = cb();
        let btn = if show_icon {
            let c = icon_clicked.clone();
            let b = IconButton::new(glyph, 28, 16, move || fire(&c));
            b.root.set_margin_end(8);
            root.append(&b.root);
            Some(b)
        } else {
            None
        };
        let area = gtk::DrawingArea::new();
        area.set_hexpand(true);
        area.set_content_height(36);
        area.set_cursor_from_name(Some("pointer"));
        if !show_icon {
            area.set_margin_start(4);
        }
        area.set_margin_end(10);
        let readout = label("0%", &["s12", "w5", "tnum"]);
        readout.set_xalign(1.0);
        readout.set_size_request(36, -1);
        readout.set_margin_end(4);
        root.append(&area);
        root.append(&readout);
        let st = Rc::new(RefCell::new(SliderSt {
            value: 0.0,
            max: 100.0,
            step: 5.0,
            live: 0.0,
            muted: false,
            hover: false,
            pressed: false,
            drag_x: 0.0,
            ratio: Tween::new(0.0),
            groove: Tween::new(4.0),
            knob: Tween::new(12.0),
            commit: None,
        }));
        let s = st.clone();
        area.set_draw_func(move |_, cr, w, h| {
            let th = theme::t();
            let st = s.borrow();
            let w = w as f64;
            let cy = h as f64 / 2.0;
            let ratio = st.ratio.get();
            let g = st.groove.get();
            th.track().cairo(cr);
            rrect(cr, 0.0, cy - g / 2.0, w, g, g / 2.0);
            let _ = cr.fill();
            let ink = if st.muted { th.muted } else { th.accent };
            ink.cairo(cr);
            rrect(cr, 0.0, cy - g / 2.0, (ratio * w).max(g), g, g / 2.0);
            let _ = cr.fill();
            let d = st.knob.get();
            let x = (ratio * w - d / 2.0).min(w - d).max(0.0);
            th.panel_bg().cairo(cr);
            cr.arc(x + d / 2.0, cy, d / 2.0, 0.0, 2.0 * PI);
            let _ = cr.fill();
            ink.cairo(cr);
            cr.arc(x + d / 2.0, cy, d / 2.0 - 2.0, 0.0, 2.0 * PI);
            let _ = cr.fill();
        });
        register(&area);
        let sl = Rc::new(Slider { root, btn, area, readout, st, ticking: Rc::new(Cell::new(false)), moved: Rc::new(RefCell::new(None)), icon_clicked });

        let m = gtk::EventControllerMotion::new();
        let w = Rc::downgrade(&sl);
        m.connect_enter(move |_, _, _| {
            if let Some(s) = w.upgrade() {
                s.st.borrow_mut().hover = true;
                s.sizes();
            }
        });
        let w = Rc::downgrade(&sl);
        m.connect_leave(move |_| {
            if let Some(s) = w.upgrade() {
                s.st.borrow_mut().hover = false;
                s.sizes();
            }
        });
        sl.area.add_controller(m);

        let d = gtk::GestureDrag::new();
        let w = Rc::downgrade(&sl);
        d.connect_drag_begin(move |g, x, _| {
            g.set_state(gtk::EventSequenceState::Claimed);
            if let Some(s) = w.upgrade() {
                {
                    let mut st = s.st.borrow_mut();
                    st.pressed = true;
                    st.drag_x = x;
                }
                s.sizes();
                s.set_from_x(x);
            }
        });
        let w = Rc::downgrade(&sl);
        d.connect_drag_update(move |_, dx, _| {
            if let Some(s) = w.upgrade() {
                let x = s.st.borrow().drag_x + dx;
                s.set_from_x(x);
            }
        });
        let w = Rc::downgrade(&sl);
        d.connect_drag_end(move |_, _, _| {
            if let Some(s) = w.upgrade() {
                s.st.borrow_mut().pressed = false;
                s.sizes();
                if let Some(id) = s.st.borrow_mut().commit.take() {
                    id.remove();
                }
                s.emit();
            }
        });
        sl.area.add_controller(d);

        let w = Rc::downgrade(&sl);
        on_scroll(&sl.area, move |dy| {
            if let Some(s) = w.upgrade() {
                let (live, step) = {
                    let st = s.st.borrow();
                    (st.live, st.step)
                };
                s.set_live(live + if dy > 0.0 { step } else { -step });
            }
        });
        sl
    }
    fn sizes(&self) {
        {
            let mut st = self.st.borrow_mut();
            let g = if st.hover || st.pressed { 6.0 } else { 4.0 };
            let k = if st.pressed { 16.0 } else if st.hover { 14.0 } else { 12.0 };
            st.groove.go(g, motion::PRESS);
            st.knob.go(k, motion::PRESS);
        }
        self.kick();
    }
    fn kick(&self) {
        let s = self.st.clone();
        animate(&self.area, &self.ticking, move || {
            let st = s.borrow();
            st.ratio.busy() || st.groove.busy() || st.knob.busy()
        });
    }
    fn set_from_x(self: &Rc<Self>, x: f64) {
        let w = self.area.width().max(1) as f64;
        let max = self.st.borrow().max;
        self.set_live(x / w * max);
    }
    fn show_live(&self) {
        let (live, max, pressed) = {
            let st = self.st.borrow();
            (st.live, st.max, st.pressed)
        };
        let r = if max > 0.0 { live / max } else { 0.0 };
        {
            let mut st = self.st.borrow_mut();
            if pressed {
                st.ratio.set(r)
            } else {
                st.ratio.go(r, motion::CONTROL)
            }
        }
        self.readout.set_text(&format!("{}%", live.round() as i64));
        self.kick();
    }
    fn set_live(self: &Rc<Self>, v: f64) {
        {
            let mut st = self.st.borrow_mut();
            st.live = v.round().clamp(0.0, st.max);
            if let Some(id) = st.commit.take() {
                id.remove();
            }
            let w = Rc::downgrade(self);
            st.commit = Some(glib::timeout_add_local_once(Duration::from_millis(60), move || {
                if let Some(s) = w.upgrade() {
                    s.st.borrow_mut().commit = None;
                    s.emit();
                }
            }));
        }
        self.show_live();
    }
    fn emit(&self) {
        let v = self.st.borrow().live.round() as i32;
        if let Some(f) = self.moved.borrow().as_ref() {
            f(v)
        }
    }
    pub fn on_moved(&self, f: impl Fn(i32) + 'static) {
        *self.moved.borrow_mut() = Some(Box::new(f));
    }
    pub fn set(&self, value: f64, max: f64, muted: bool) {
        let changed_muted;
        {
            let mut st = self.st.borrow_mut();
            changed_muted = st.muted != muted;
            st.value = value;
            st.max = max;
            st.muted = muted;
            if !st.pressed && st.commit.is_none() {
                st.live = value;
            }
        }
        set_class(&self.readout, "muted", muted);
        if let Some(b) = &self.btn {
            b.set_muted(muted);
        }
        if changed_muted {
            self.area.queue_draw();
        }
        self.show_live();
    }
}

// ---------- segmented ----------
pub struct Segmented {
    pub root: gtk::Overlay,
    labels: Vec<gtk::Label>,
    values: Vec<String>,
    st: Rc<RefCell<(i32, i32, Tween)>>, // (index, hover, x)
    area: gtk::DrawingArea,
    ticking: Rc<Cell<bool>>,
    pub picked: Rc<RefCell<Option<Box<dyn Fn(&str)>>>>,
}
impl Segmented {
    pub fn new(opts: &[(&str, &str)]) -> Rc<Segmented> {
        let root = gtk::Overlay::new();
        root.set_size_request(-1, 32);
        let area = gtk::DrawingArea::new();
        area.set_content_height(32);
        area.set_hexpand(true);
        root.set_child(Some(&area));
        let row = hbox(0);
        row.set_homogeneous(true);
        row.set_margin_start(2);
        row.set_margin_end(2);
        let mut labels = vec![];
        for (l, _) in opts {
            let lb = gtk::Label::new(Some(l));
            lb.add_css_class("s12");
            lb.add_css_class("w5");
            row.append(&lb);
            labels.push(lb);
        }
        row.set_can_target(false);
        root.add_overlay(&row);
        let n = opts.len() as f64;
        let st = Rc::new(RefCell::new((-1, -1, Tween::new(0.0))));
        let s = st.clone();
        area.set_draw_func(move |_, cr, w, h| {
            let th = theme::t();
            let (w, h) = (w as f64, h as f64);
            th.raised().cairo(cr);
            rrect(cr, 0.0, 0.0, w, h, 10.0);
            let _ = cr.fill();
            let cell = (w - 4.0) / n;
            let (idx, hov, x) = &*s.borrow();
            if *hov >= 0 && hov != idx {
                th.hover().cairo(cr);
                rrect(cr, 2.0 + *hov as f64 * cell, 2.0, cell, h - 4.0, 8.0);
                let _ = cr.fill();
            }
            if *idx >= 0 {
                th.accent.cairo(cr);
                rrect(cr, 2.0 + x.get() * cell, 2.0, cell, h - 4.0, 8.0);
                let _ = cr.fill();
            }
        });
        register(&area);
        let seg = Rc::new(Segmented {
            root,
            labels,
            values: opts.iter().map(|(_, v)| v.to_string()).collect(),
            st,
            area,
            ticking: Rc::new(Cell::new(false)),
            picked: Rc::new(RefCell::new(None)),
        });
        let m = gtk::EventControllerMotion::new();
        let w = Rc::downgrade(&seg);
        m.connect_motion(move |_, x, _| {
            if let Some(s) = w.upgrade() {
                let i = s.index_at(x);
                if s.st.borrow().1 != i {
                    s.st.borrow_mut().1 = i;
                    s.area.queue_draw();
                }
            }
        });
        let w = Rc::downgrade(&seg);
        m.connect_leave(move |_| {
            if let Some(s) = w.upgrade() {
                s.st.borrow_mut().1 = -1;
                s.area.queue_draw();
            }
        });
        seg.root.add_controller(m);
        let w = Rc::downgrade(&seg);
        let g = gtk::GestureClick::new();
        g.connect_released(move |_, _, x, _| {
            if let Some(s) = w.upgrade() {
                let i = s.index_at(x);
                if i >= 0 {
                    if let Some(f) = s.picked.borrow().as_ref() {
                        f(&s.values[i as usize])
                    }
                }
            }
        });
        seg.root.add_controller(g);
        seg.root.set_cursor_from_name(Some("pointer"));
        seg
    }
    fn index_at(&self, x: f64) -> i32 {
        let w = self.root.width() as f64;
        let cell = (w - 4.0) / self.values.len() as f64;
        let i = ((x - 2.0) / cell).floor() as i32;
        if i >= 0 && (i as usize) < self.values.len() { i } else { -1 }
    }
    pub fn on_picked(&self, f: impl Fn(&str) + 'static) {
        *self.picked.borrow_mut() = Some(Box::new(f));
    }
    pub fn set(&self, current: &str) {
        let i = self.values.iter().position(|v| v == current).map(|i| i as i32).unwrap_or(-1);
        {
            let mut st = self.st.borrow_mut();
            if st.0 == i {
                return;
            }
            if st.0 < 0 || i < 0 {
                st.2.set(i.max(0) as f64)
            } else {
                st.2.go(i as f64, motion::CONTROL)
            }
            st.0 = i;
        }
        for (k, l) in self.labels.iter().enumerate() {
            let sel = k as i32 == i;
            set_class(l, "w6", sel);
            set_class(l, "w5", !sel);
            if sel {
                l.add_css_class("seginked")
            } else {
                l.remove_css_class("seginked")
            }
        }
        let s = self.st.clone();
        animate(&self.area, &self.ticking, move || s.borrow().2.busy());
    }
}

// ---------- cover art (rounded, cover-cropped) ----------
pub struct Cover {
    pub area: gtk::DrawingArea,
    surf: Rc<RefCell<Option<cairo::ImageSurface>>>,
}
impl Cover {
    pub fn new(size: i32, radius: f64) -> Rc<Cover> {
        let area = gtk::DrawingArea::new();
        area.set_content_width(size);
        area.set_content_height(size);
        area.set_valign(gtk::Align::Center);
        area.set_halign(gtk::Align::Center);
        let surf: Rc<RefCell<Option<cairo::ImageSurface>>> = Rc::new(RefCell::new(None));
        let s = surf.clone();
        area.set_draw_func(move |_, cr, w, h| {
            let th = theme::t();
            let (w, h) = (w as f64, h as f64);
            rrect(cr, 0.0, 0.0, w, h, radius);
            cr.clip();
            th.raised().cairo(cr);
            let _ = cr.paint();
            if let Some(img) = s.borrow().as_ref() {
                let (iw, ih) = (img.width() as f64, img.height() as f64);
                let k = (w / iw).max(h / ih);
                cr.translate((w - iw * k) / 2.0, (h - ih * k) / 2.0);
                cr.scale(k, k);
                let _ = cr.set_source_surface(img, 0.0, 0.0);
                cr.source().set_filter(cairo::Filter::Good);
                let _ = cr.paint();
            }
        });
        register(&area);
        Rc::new(Cover { area, surf })
    }
    pub fn set_file(&self, path: Option<&str>) {
        let px = (self.area.content_width() * 2).max(40);
        *self.surf.borrow_mut() = path.and_then(|p| load_surface(p, px));
        self.area.queue_draw();
    }
}

fn load_surface(path: &str, px: i32) -> Option<cairo::ImageSurface> {
    let pb = gtk::gdk_pixbuf::Pixbuf::from_file_at_scale(path, px, px, true).ok()?;
    let (w, h) = (pb.width(), pb.height());
    let mut surf = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).ok()?;
    let stride = surf.stride() as usize;
    let n = pb.n_channels() as usize;
    let rs = pb.rowstride() as usize;
    let src = pb.read_pixel_bytes();
    {
        let mut data = surf.data().ok()?;
        for y in 0..h as usize {
            for x in 0..w as usize {
                let p = &src[y * rs + x * n..];
                let a = if n == 4 { p[3] as u32 } else { 255 };
                let pm = |c: u8| ((c as u32 * a + 127) / 255) as u8;
                let o = y * stride + x * 4;
                data[o] = pm(p[2]);
                data[o + 1] = pm(p[1]);
                data[o + 2] = pm(p[0]);
                data[o + 3] = a as u8;
            }
        }
    }
    Some(surf)
}

// ---------- text field ----------
pub struct Field {
    pub root: gtk::Box,
    pub text: gtk::Text,
}
pub fn field(placeholder: &str, secret: bool) -> Field {
    let root = hbox(0);
    root.add_css_class("field");
    root.set_hexpand(true);
    let text = gtk::Text::new();
    text.set_placeholder_text(Some(placeholder));
    text.set_visibility(!secret);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    root.append(&text);
    Field { root, text }
}

/// Theme chip / generic: a solid colour circle drawn with an optional ring.
pub fn chip(bg: Rgba, accent: Option<Rgba>, ring: Rc<Cell<u8>>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(32);
    area.set_content_height(32);
    area.set_draw_func(move |_, cr, _, _| {
        let th = theme::t();
        match ring.get() {
            2 => th.accent.cairo(cr),
            1 => th.border.cairo(cr),
            _ => Rgba::new(0.0, 0.0, 0.0, 0.0).cairo(cr),
        }
        cr.set_line_width(2.0);
        cr.arc(16.0, 16.0, 15.0, 0.0, 2.0 * PI);
        let _ = cr.stroke();
        bg.cairo(cr);
        cr.arc(16.0, 16.0, 12.0, 0.0, 2.0 * PI);
        let _ = cr.fill();
        th.fg.alpha(0.18).cairo(cr);
        cr.set_line_width(1.0);
        cr.arc(16.0, 16.0, 11.5, 0.0, 2.0 * PI);
        let _ = cr.stroke();
        if let Some(a) = accent {
            a.cairo(cr);
            cr.arc(16.0, 16.0, 5.0, 0.0, 2.0 * PI);
            let _ = cr.fill();
        }
    });
    register(&area);
    area
}

pub fn key_char(k: gdk::Key) -> Option<char> {
    k.to_unicode().map(|c| c.to_ascii_uppercase())
}

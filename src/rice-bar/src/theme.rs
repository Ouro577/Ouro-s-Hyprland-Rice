// Design tokens + the stylesheet. Palette is live from palette.json.
use std::cell::RefCell;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl Rgba {
    pub const fn new(r: f64, g: f64, b: f64, a: f64) -> Self {
        Rgba { r, g, b, a }
    }
    pub fn parse(s: &str) -> Option<Rgba> {
        let h = s.trim().strip_prefix('#')?;
        let n = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok().map(|v| v as f64 / 255.0);
        match h.len() {
            6 => Some(Rgba::new(n(0)?, n(2)?, n(4)?, 1.0)),
            8 => Some(Rgba::new(n(2)?, n(4)?, n(6)?, n(0)?)), // Qt #AARRGGBB
            3 => {
                let c = |i: usize| u8::from_str_radix(&h[i..i + 1].repeat(2), 16).ok().map(|v| v as f64 / 255.0);
                Some(Rgba::new(c(0)?, c(1)?, c(2)?, 1.0))
            }
            _ => None,
        }
    }
    pub fn alpha(self, a: f64) -> Rgba {
        Rgba { a, ..self }
    }
    pub fn css(self) -> String {
        format!(
            "rgba({},{},{},{:.4})",
            (self.r * 255.0).round(),
            (self.g * 255.0).round(),
            (self.b * 255.0).round(),
            self.a
        )
    }
    pub fn lightness(self) -> f64 {
        (self.r.max(self.g).max(self.b) + self.r.min(self.g).min(self.b)) / 2.0
    }
    pub fn mix(self, o: Rgba, t: f64) -> Rgba {
        Rgba::new(
            self.r + (o.r - self.r) * t,
            self.g + (o.g - self.g) * t,
            self.b + (o.b - self.b) * t,
            self.a + (o.a - self.a) * t,
        )
    }
    /// Qt.darker / Qt.lighter: scale HSV value.
    pub fn scale_value(self, f: f64) -> Rgba {
        let max = self.r.max(self.g).max(self.b);
        if max <= 0.0 {
            return self;
        }
        let target = (max * f).min(1.0);
        let k = target / max;
        Rgba::new((self.r * k).min(1.0), (self.g * k).min(1.0), (self.b * k).min(1.0), self.a)
    }
    pub fn cairo(self, cr: &gtk4::cairo::Context) {
        cr.set_source_rgba(self.r, self.g, self.b, self.a);
    }
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub bg: Rgba,
    pub fg: Rgba,
    pub muted: Rgba,
    pub border: Rgba,
    pub accent: Rgba,
    pub accent_ink: Rgba,
    pub light: bool,
    pub opacity: f64,
}

impl Theme {
    pub fn hover(&self) -> Rgba {
        self.fg.alpha(if self.light { 0.07 } else { 0.08 })
    }
    pub fn press(&self) -> Rgba {
        self.fg.alpha(if self.light { 0.13 } else { 0.14 })
    }
    pub fn track(&self) -> Rgba {
        self.fg.alpha(if self.light { 0.12 } else { 0.14 })
    }
    pub fn raised(&self) -> Rgba {
        self.fg.alpha(if self.light { 0.04 } else { 0.05 })
    }
    pub fn danger_fill(&self) -> Rgba {
        Rgba::parse(if self.light { "#c4342d" } else { "#e5484d" }).unwrap()
    }
    pub fn danger(&self) -> Rgba {
        Rgba::parse(if self.light { "#c4342d" } else { "#ff6b61" }).unwrap()
    }
    pub fn panel_bg(&self) -> Rgba {
        self.bg.alpha(self.opacity.max(0.96))
    }
    pub fn bar_bg(&self) -> Rgba {
        self.bg.alpha(self.opacity)
    }

    pub fn load() -> Theme {
        let path = crate::util::home().join(".local/state/rice/palette.json");
        let v: serde_json::Value = std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(serde_json::Value::Null);
        let col = |k: &str, d: &str| {
            v.get(k).and_then(|x| x.as_str()).and_then(Rgba::parse).unwrap_or_else(|| Rgba::parse(d).unwrap())
        };
        let bg = col("background", "#161616");
        let scheme = v.get("scheme").and_then(|x| x.as_str()).unwrap_or("dark");
        Theme {
            bg,
            fg: col("foreground", "#e4e4e4"),
            muted: col("muted", "#a3a3a3"),
            border: col("border", "#3b3b3b"),
            accent: col("accent", "#dedede"),
            accent_ink: col("accent_foreground", "#181818"),
            light: scheme == "light" || bg.lightness() > 0.5,
            opacity: v.get("opacity").and_then(|x| x.as_f64()).unwrap_or(1.0),
        }
    }

    pub fn css(&self) -> String {
        let mut s = String::new();
        let mut def = |n: &str, c: Rgba| s.push_str(&format!("@define-color {n} {};\n", c.css()));
        def("rb_bg", self.bg);
        def("rb_fg", self.fg);
        def("rb_muted", self.muted);
        def("rb_border", self.border);
        def("rb_accent", self.accent);
        def("rb_ink", self.accent_ink);
        def("rb_hover", self.hover());
        def("rb_press", self.press());
        def("rb_track", self.track());
        def("rb_raised", self.raised());
        def("rb_dangerfill", self.danger_fill());
        def("rb_dangerfill_hi", self.danger_fill().scale_value(1.08));
        def("rb_dangerfill_lo", self.danger_fill().scale_value(1.0 / 1.15));
        def("rb_accent_lo", self.accent.scale_value(1.0 / 1.1));
        def("rb_danger", self.danger());
        def("rb_danger_wash", self.danger().alpha(0.14));
        def("rb_panelbg", self.panel_bg());
        def("rb_barbg", self.bar_bg());
        def("rb_chipborder", self.fg.alpha(0.18));
        s.push_str(STYLE);
        s
    }
}

thread_local! {
    pub static THEME: RefCell<Theme> = RefCell::new(Theme::load());
}

pub fn t() -> Theme {
    THEME.with(|t| t.borrow().clone())
}

pub const BAR_H: i32 = 36;
pub const PANEL_W: i32 = 320;

// OutCubic / InCubic as CSS curves.
const STYLE: &str = r#"
window.rb, window.rb.background { background: none; background-color: transparent; color: @rb_fg;
  font-family: "Adwaita Sans"; font-size: 13px; box-shadow: none; }
window.rb label { transition: color 150ms ease; }
.barbg { background-color: @rb_barbg; box-shadow: inset 0 -1px @rb_border; transition: background-color 150ms ease; }

.icon { font-family: "JetBrainsMono Nerd Font Propo"; font-weight: 400; padding: 0; }
.i10 { font-size: 10px; } .i12 { font-size: 12px; min-width: 12px; min-height: 12px; }
.i13 { font-size: 13px; min-width: 13px; min-height: 13px; } .i14 { font-size: 14px; min-width: 14px; min-height: 14px; }
.i16 { font-size: 16px; min-width: 16px; min-height: 16px; } .i18 { font-size: 18px; min-width: 18px; min-height: 18px; }
.i20 { font-size: 20px; min-width: 20px; min-height: 20px; }
.muted { color: @rb_muted; }
.seginked { color: @rb_ink; }
.tnum { font-feature-settings: "tnum"; }
.txt { font-size: 13px; font-weight: 500; }
.s11 { font-size: 11px; } .s12 { font-size: 12px; } .s13 { font-size: 13px; } .s14 { font-size: 14px; }
.w5 { font-weight: 500; } .w6 { font-weight: 600; }
.spin { animation: rbspin 900ms linear infinite; }
@keyframes rbspin { from { transform: rotate(0deg); } to { transform: rotate(360deg); } }

/* bar button */
.bb { min-height: 28px; border-radius: 8px; padding: 0 8px; background-color: transparent;
  transition: background-color 150ms ease; }
.bb.pad0 { padding: 0; } .bb.pad4 { padding: 0 4px; } .bb.pad6 { padding: 0 6px; }
.bb.interactive:hover { background-color: @rb_hover; }
.bb.open { background-color: @rb_press; }
.bb.interactive.pressed { background-color: @rb_press; }
.bb.active { background-color: @rb_accent; }
.bb.active label { color: @rb_ink; }
.bb.active .txt { font-weight: 600; }
.bb.attention { box-shadow: inset 0 0 0 1px @rb_accent; }
.bb.active.attention { box-shadow: none; }
.bb > .content { transition: transform 160ms cubic-bezier(0.23,1,0.32,1); }
.bb.interactive.pressed > .content { transform: scale(0.97); }
.rule { background-color: @rb_border; min-width: 1px; min-height: 16px; }

/* tooltip */
popover.tip { background: none; padding: 0; margin: 0; box-shadow: none; }
popover.tip > contents { background-color: @rb_panelbg; border: 1px solid @rb_border; border-radius: 8px;
  padding: 6px 9px; box-shadow: none; color: @rb_fg; min-height: 0; min-width: 0; }
popover.tip > arrow { background: none; border: none; min-height: 0; min-width: 0; }
popover.tip label { font-family: "Adwaita Sans"; font-size: 12px; font-weight: 400; color: @rb_fg; }

/* panel chrome */
.card { background-color: @rb_panelbg; border: 1px solid @rb_border; border-radius: 14px; padding: 11px;
  transition: background-color 150ms ease; }
.ptitle { font-size: 14px; font-weight: 600; }
.hdrcol { margin-top: -1px; margin-bottom: -2px; }
.negm2 { margin-top: -2px; margin-bottom: -2px; }
.psub { font-size: 11px; color: @rb_muted; }
.slabel { font-size: 11px; font-weight: 600; color: @rb_muted; letter-spacing: 0.2px; }
.divider { min-height: 1px; background-color: @rb_border; opacity: 0.8; }

/* list row */
.row { border-radius: 8px; background-color: transparent; transition: background-color 150ms ease; }
.row.interactive:hover { background-color: @rb_hover; }
.row.interactive.pressed { background-color: @rb_press; }
.well { min-width: 28px; min-height: 28px; border-radius: 14px; background-color: @rb_raised;
  transition: background-color 150ms ease; }
.row.selected .well { background-color: @rb_accent; }
.row.selected .well label { color: @rb_ink; }
.row.danger .well { background-color: @rb_danger_wash; }
.row.danger .well label, .row.danger .rtitle { color: @rb_danger; }
.rtitle { font-size: 13px; font-weight: 500; }
.row.selected .rtitle { font-weight: 600; }
.rdetail { font-size: 11px; color: @rb_muted; }
.reveal { opacity: 0; transition: opacity 150ms ease; }
.row:hover .reveal, .reveal.armed, .reveal:hover { opacity: 1; }

/* icon button */
.ib { border-radius: 8px; background-color: transparent; transition: background-color 150ms ease; }
.ib:hover { background-color: @rb_hover; }
.ib.pressed, .ib.checked { background-color: @rb_press; }
.ib.disabled { opacity: 0.4; }
.ib.disabled:hover { background-color: transparent; }
.ib > label { transition: transform 160ms cubic-bezier(0.23,1,0.32,1); }
.ib.pressed > label { transform: scale(0.95); }

/* pill */
.pill { min-height: 26px; padding: 0 10px; border-radius: 8px; background-color: @rb_raised; transition: background-color 150ms ease; }
.pill label { font-size: 12px; font-weight: 600; color: @rb_fg; }
.pill:hover { background-color: @rb_hover; }
.pill.pressed { background-color: @rb_press; }
.pill.primary { background-color: @rb_accent; } .pill.primary label { color: @rb_ink; }
.pill.primary.pressed { background-color: @rb_accent_lo; }
.pill.danger { background-color: @rb_dangerfill; } .pill.danger label { color: #ffffff; }
.pill.danger.pressed { background-color: @rb_dangerfill_lo; }
.pill.confirm:hover { background-color: @rb_dangerfill_hi; }
.pill.disabled { opacity: 0.45; }
.pill.disabled:hover { background-color: @rb_raised; }
.pill.primary.disabled:hover { background-color: @rb_accent; }

.keycap { min-width: 18px; min-height: 18px; border-radius: 5px; border: 1px solid @rb_border; }
.keycap label { font-size: 10px; font-weight: 600; color: @rb_muted; }

/* text field */
.field { min-height: 38px; border-radius: 8px; background-color: @rb_raised; border: 1px solid @rb_border;
  padding: 0 11px; transition: border-color 150ms ease; }
.field:focus-within { border-color: @rb_accent; }
.field text { background: none; color: @rb_fg; font-size: 13px; caret-color: @rb_fg; min-height: 0; padding: 0; }
.field text placeholder { color: @rb_muted; }
.field text selection { background-color: @rb_accent; color: @rb_ink; }
.errtext { color: @rb_danger; font-size: 11px; }

.curcard { background-color: @rb_raised; border-radius: 10px; }
.playbtn { background-color: @rb_accent; border-radius: 22px; transition: transform 160ms cubic-bezier(0.23,1,0.32,1); }
.playbtn:hover { transform: scale(1.03); } .playbtn.pressed { transform: scale(0.96); }
.playbtn label { color: @rb_ink; }
.tile { border-radius: 8px; background-color: transparent; transition: background-color 150ms ease; }
.tile:hover { background-color: @rb_hover; }
.tile.pressed { background-color: @rb_press; }
.tile.current { background-color: @rb_press; box-shadow: inset 0 0 0 2px @rb_accent; }
"#;

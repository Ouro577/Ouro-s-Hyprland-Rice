//! Drawing and keys: rounded panels, one accent colour, a small rice bowl.
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::{cursor, execute, terminal};
use std::env;
use std::io::{self, IsTerminal, Write};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const TITLE: &str = "N E S T E A ' S   R I C E";
const TAGLINE: &str = "a Hyprland desktop, one bowl of it";
const SPIN: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const FRAME: Duration = Duration::from_millis(80);

fn color_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| io::stdout().is_terminal() && env::var_os("NO_COLOR").is_none())
}

fn sgr(code: &str, s: &str) -> String {
    if color_on() { format!("\x1b[{code}m{s}\x1b[0m") } else { s.to_string() }
}
pub fn orange(s: &str) -> String { sgr("38;5;173", s) }
pub fn grey(s: &str) -> String { sgr("38;5;245", s) }
pub fn faint(s: &str) -> String { sgr("38;5;239", s) }
pub fn green(s: &str) -> String { sgr("38;5;114", s) }
pub fn red(s: &str) -> String { sgr("38;5;167", s) }
pub fn bold(s: &str) -> String { sgr("1", s) }
fn selected(s: &str) -> String {
    if color_on() { sgr("48;5;173;38;5;234;1", s) } else { format!("[{}]", s.get(1..s.len().saturating_sub(1)).unwrap_or(s)) }
}

/// A block in any "#rrggbb" colour.
pub fn chip(hex: &str) -> String {
    let part = |i: usize| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok());
    match (part(1), part(3), part(5)) {
        (Some(r), Some(g), Some(b)) => sgr(&format!("38;2;{r};{g};{b}"), "██"),
        _ => String::new(),
    }
}

/// Visible width: colour codes take no room.
fn vlen(s: &str) -> usize {
    let (mut n, mut code) = (0, false);
    for c in s.chars() {
        match (code, c) {
            (false, '\x1b') => code = true,
            (false, _) => n += 1,
            (true, c) => code = !c.is_ascii_alphabetic(),
        }
    }
    n
}

fn pad(s: &str, width: usize) -> String {
    format!("{s}{}", " ".repeat(width.saturating_sub(vlen(s))))
}

fn center(s: &str, width: usize) -> String {
    let gap = width.saturating_sub(vlen(s));
    format!("{}{s}{}", " ".repeat(gap / 2), " ".repeat(gap - gap / 2))
}

fn clip(s: &str, width: usize) -> String {
    if s.chars().count() <= width { s.to_string() } else { s.chars().take(width.saturating_sub(1)).chain(['…']).collect() }
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = vec![];
    for line in text.lines() {
        let clean: Vec<char> = line.trim_end().chars().filter(|c| !c.is_control()).collect();
        out.extend(clean.chunks(width.max(1)).map(|c| c.iter().collect()));
    }
    out
}

fn size() -> (usize, usize) {
    terminal::size().map_or((80, 24), |(w, h)| (w as usize, h as usize))
}

fn width() -> usize {
    size().0.saturating_sub(4).clamp(46, 74)
}

fn panel(lines: &[String], w: usize, title: &str, footer: &str, edge: fn(&str) -> String) -> Vec<String> {
    let inner = w - 2;
    let mut out = vec![if title.is_empty() {
        edge(&format!("╭{}╮", "─".repeat(inner)))
    } else {
        let label = format!(" {} {} ", orange("◆"), orange(&bold(title)));
        edge("╭─") + &label + &edge(&format!("{}╮", "─".repeat(inner.saturating_sub(1 + vlen(&label)))))
    }];
    out.extend(lines.iter().map(|l| format!("{}  {}  {}", edge("│"), pad(l, inner - 4), edge("│"))));
    out.push(if footer.is_empty() {
        edge(&format!("╰{}╯", "─".repeat(inner)))
    } else {
        let label = format!(" {} ", grey(footer));
        edge(&format!("╰{}", "─".repeat(inner.saturating_sub(2 + vlen(&label))))) + &label + &edge("──╯")
    });
    out
}

#[derive(PartialEq, Clone, Copy)]
pub enum Key { Up, Down, Left, Right, Enter, Esc, Char(char) }

/// One line of the settings form.
pub struct Row {
    pub label: &'static str,
    pub value: String,
    pub note: String,
}

#[derive(Clone)]
struct Log { ok: Option<bool>, label: String, detail: String }

pub struct Ui {
    /// Full-screen menu. Without it every step is a plain printed line.
    pub tty: bool,
    /// Answer yes to every question.
    pub yes: bool,
    open: bool,
    start: Instant,
    plan: Vec<String>,
    log: Vec<Log>,
    pub status: String,
    trouble: String,
}

impl Drop for Ui {
    fn drop(&mut self) {
        self.close();
    }
}

impl Ui {
    pub fn new(yes: bool) -> Self {
        let tty = io::stdin().is_terminal() && io::stdout().is_terminal() && !yes;
        Ui { tty, yes, open: false, start: Instant::now(), plan: vec![], log: vec![], status: String::new(), trouble: String::new() }
    }

    pub fn open(&mut self) {
        if self.tty && !self.open && terminal::enable_raw_mode().is_ok() {
            self.open = true;
            let _ = execute!(io::stdout(), terminal::EnterAlternateScreen, cursor::Hide);
        }
    }

    /// Give the terminal back, for pacman or on the way out.
    pub fn close(&mut self) {
        if self.open {
            self.open = false;
            let _ = execute!(io::stdout(), cursor::Show, terminal::LeaveAlternateScreen);
            let _ = terminal::disable_raw_mode();
        }
    }

    pub fn clear(&mut self) {
        self.plan.clear();
        self.log.clear();
        self.status.clear();
        self.trouble.clear();
    }

    // ---- pieces ----

    fn bowl(&self, busy: bool) -> [String; 4] {
        let beat = (self.start.elapsed().as_millis() / 125) as usize;
        let steam = if beat / if busy { 2 } else { 5 } % 2 == 0 { "( ( (" } else { ") ) )" };
        let blink = matches!(beat % 48, 20 | 21 | 36);
        let face = if blink { "▜███████▛" } else { "▜█▀███▀█▛" };
        let sway = if busy { [0, 1, 2, 1][beat / 3 % 4] } else { 1 };
        let shift = |s: String| format!("{}{s}{}", " ".repeat(sway), " ".repeat(2 - sway));
        [shift(faint(steam)), shift(bold("▗▟███▙▖")), shift(orange(face)), shift(orange("▝▀▀▀▀▀▘"))]
    }

    fn hero(&self, compact: bool, busy: bool) -> Vec<String> {
        let w = width();
        let mut lines = vec![];
        if !compact {
            lines.push(String::new());
            lines.extend(self.bowl(busy));
            lines.push(String::new());
        }
        lines.push(bold(TITLE));
        if !compact {
            lines.extend([grey(TAGLINE), String::new()]);
        }
        let lines: Vec<String> = lines.iter().map(|l| center(l, w - 6)).collect();
        panel(&lines, w, "", &format!("v{VERSION}"), orange)
    }

    fn panels(&self) -> Vec<String> {
        let w = width();
        let mut out = vec![];
        if !self.plan.is_empty() {
            let lines: Vec<String> = self.plan.iter().map(|l| format!("{} {}", orange("▸"), clip(l, w - 8))).collect();
            out.extend(panel(&lines, w, "THIS WILL", "", faint));
        }
        if !self.log.is_empty() {
            let spin = SPIN[(self.start.elapsed().as_millis() / 80) as usize % SPIN.len()];
            let lines: Vec<String> = self.log.iter().map(|l| {
                let mark = match l.ok { Some(true) => green("✔"), Some(false) => red("✘"), None => orange(spin) };
                let detail = clip(&l.detail, (w - 12).saturating_sub(l.label.chars().count()));
                let used = 2 + l.label.chars().count() + detail.chars().count() + 2;
                format!("{mark} {} {} {}", l.label, faint(&"·".repeat((w - 6).saturating_sub(used).max(1))), grey(&detail))
            }).collect();
            out.extend(panel(&lines, w, "PROGRESS", "", faint));
        }
        if !self.trouble.is_empty() {
            let mut lines = wrap(&self.trouble, w - 6);
            let skip = lines.len().saturating_sub(8);
            out.extend(panel(&lines.split_off(skip), w, "WHAT WENT WRONG", "", red));
        }
        out
    }

    /// Draw one frame. Short terminals get the small header; what still does not fit is cut
    /// from the top, so the choices and hints stay visible.
    fn draw(&self, body: Vec<String>, hint: &str, busy: bool) {
        if !self.open {
            return;
        }
        let (cols, rows) = size();
        let tail = ["".to_string(), faint(hint)];
        let build = |compact| -> Vec<String> {
            let mut l = self.hero(compact, busy);
            l.extend(body.iter().cloned());
            l.extend(tail.iter().cloned());
            l
        };
        let mut lines = build(false);
        if lines.len() + 1 > rows {
            lines = build(true);
        }
        let skip = (lines.len() + 1).saturating_sub(rows);
        let text: Vec<String> = lines[skip..].iter().map(|l| format!("{}\x1b[K", center(l, cols.saturating_sub(1)).trim_end())).collect();
        let mut out = io::stdout().lock();
        let _ = write!(out, "\x1b[?2026h\x1b[H{}\r\n\x1b[J\x1b[?2026l", text.join("\r\n"));
        let _ = out.flush();
    }

    /// The next key, or None after one animation frame. Ctrl+C counts as Esc.
    fn key(&self) -> Option<Key> {
        if !event::poll(FRAME).unwrap_or(false) {
            return None;
        }
        let Ok(Event::Key(k)) = event::read() else { return None };
        if k.kind != KeyEventKind::Press {
            return None;
        }
        Some(match k.code {
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => Key::Esc,
            KeyCode::Up | KeyCode::Char('k') | KeyCode::BackTab => Key::Up,
            KeyCode::Down | KeyCode::Char('j') | KeyCode::Tab => Key::Down,
            KeyCode::Left | KeyCode::Char('h') => Key::Left,
            KeyCode::Right | KeyCode::Char('l') => Key::Right,
            KeyCode::Enter => Key::Enter,
            KeyCode::Esc => Key::Esc,
            KeyCode::Char(c) => Key::Char(c),
            _ => return None,
        })
    }

    // ---- screens ----

    /// Pick one entry. None on Esc or q.
    pub fn menu(&mut self, title: &str, items: &[(String, String)], at: usize, strip: &str) -> Option<usize> {
        let mut now = at.min(items.len().saturating_sub(1));
        loop {
            let w = items.iter().map(|i| i.0.chars().count() + 14).max().unwrap_or(0).clamp(42, width());
            let room = (size().1.saturating_sub(12)).clamp(3, 10);
            let first = (now + 1).saturating_sub(room);
            let lines: Vec<String> = items.iter().enumerate().skip(first).take(room).map(|(i, (label, _))| {
                let label = clip(label, w - 12);
                if i == now { selected(&pad(&format!("  ❯  {label}"), w - 6)) } else { grey(&format!("     {label}")) }
            }).collect();
            let more = if items.len() > room { format!("{}/{}", now + 1, items.len()) } else { String::new() };
            let mut body = vec![String::new()];
            body.extend(panel(&lines, w, title, &more, faint));
            if !strip.is_empty() {
                body.push(strip.to_string());
            }
            body.extend(self.panels());
            let note = if self.status.is_empty() { grey(&items[now].1) } else { self.status.clone() };
            body.extend([String::new(), note]);
            self.draw(body, "↑↓ move  ·  enter choose  ·  esc back", false);
            let Some(key) = self.key() else { continue };
            match key {
                Key::Up => now = (now + items.len() - 1) % items.len(),
                Key::Down => now = (now + 1) % items.len(),
                Key::Enter => return Some(now),
                Key::Esc | Key::Char('q') => return None,
                Key::Char(c) => match c.to_digit(10) {
                    Some(d) if d > 0 && d as usize <= items.len() => return Some(d as usize - 1),
                    _ => continue,
                },
                _ => continue,
            }
            self.clear();
        }
    }

    /// Rows changed with left and right. `rows` rebuilds them, `turn` changes one. False on Esc.
    pub fn form(&mut self, title: &str, go: &str, rows: impl Fn() -> Vec<Row>, turn: impl Fn(usize, bool)) -> bool {
        let mut now = 0;
        loop {
            let list = rows();
            let w = width();
            let mut lines: Vec<String> = list.iter().enumerate().map(|(i, r)| {
                let label = pad(r.label, 18);
                if i == now {
                    format!("{} {}{} {} {}", orange("❯"), bold(&label), orange("‹"), bold(&r.value), orange("›"))
                } else {
                    format!("  {}  {}", grey(&label), r.value)
                }
            }).collect();
            lines.push(String::new());
            let button = format!("  {go}  ");
            lines.push(center(&if now == list.len() { selected(&button) } else { grey(&button) }, w - 6));
            let mut body = vec![String::new()];
            body.extend(panel(&lines, w, title, "", faint));
            body.extend([String::new(), grey(list.get(now).map_or("next screen shows what happens, nothing starts yet", |r| &r.note))]);
            self.draw(body, "↑↓ move  ·  ←→ change  ·  enter next  ·  esc back", false);
            match self.key() {
                Some(Key::Up) => now = (now + list.len()) % (list.len() + 1),
                Some(Key::Down) => now = (now + 1) % (list.len() + 1),
                Some(Key::Left) if now < list.len() => turn(now, false),
                Some(Key::Right) if now < list.len() => turn(now, true),
                Some(Key::Enter) if now == list.len() => return true,
                Some(Key::Enter) => now += 1,
                Some(Key::Esc) => return false,
                _ => {}
            }
        }
    }

    pub fn confirm(&mut self, question: &str, plan: Vec<String>, default: bool) -> bool {
        self.plan = plan;
        let answer = if self.open { self.ask(question, default) } else {
            println!("\n{question}");
            self.plan.iter().for_each(|l| println!("  - {l}"));
            self.yes || {
                eprintln!("Add --yes to go ahead.");
                false
            }
        };
        self.plan.clear();
        answer
    }

    fn ask(&mut self, question: &str, default: bool) -> bool {
        let mut yes = default;
        loop {
            let b = |on: bool, s: &str| if on { selected(s) } else { grey(s) };
            let mut body = vec![String::new()];
            body.extend(self.panels());
            body.extend([String::new(), bold(question), String::new(), format!("{}   {}", b(yes, "  Yes  "), b(!yes, "  No  "))]);
            self.draw(body, "←→ choose  ·  enter confirm  ·  esc back", false);
            match self.key() {
                Some(Key::Left | Key::Right | Key::Up | Key::Down) => yes = !yes,
                Some(Key::Char('y')) => return true,
                Some(Key::Char('n')) | Some(Key::Esc) => return false,
                Some(Key::Enter) => return yes,
                _ => {}
            }
        }
    }

    /// Run `work` with a spinner. Keys are swallowed: stopping halfway helps nobody.
    pub fn task<T: Send>(&mut self, label: &str, work: impl FnOnce() -> Result<(T, String), String> + Send) -> Option<T> {
        self.log.push(Log { ok: None, label: label.into(), detail: String::new() });
        let result = if self.open {
            std::thread::scope(|s| {
                let job = s.spawn(work);
                while !job.is_finished() {
                    let mut body = vec![String::new()];
                    body.extend(self.panels());
                    self.draw(body, "working…", true);
                    let _ = self.key();
                }
                job.join().unwrap_or_else(|_| Err("the installer hit a bug here".into()))
            })
        } else {
            work()
        };
        let (value, ok, detail) = match result {
            Ok((v, d)) => (Some(v), true, d),
            Err(e) => {
                self.trouble = e.clone();
                (None, false, e.lines().next().unwrap_or("failed").to_string())
            }
        };
        if !self.open {
            println!("{} {label}  {detail}", if ok { "ok  " } else { "FAIL" });
            if !ok {
                self.trouble.lines().skip(1).for_each(|l| println!("     {l}"));
            }
        }
        *self.log.last_mut().unwrap() = Log { ok: Some(ok), label: label.into(), detail };
        value
    }

    /// Fixed lines in the progress panel, for the check screen.
    pub fn report(&mut self, rows: Vec<(bool, String, String)>) {
        for (ok, label, detail) in rows {
            if !self.open {
                println!("{} {label}: {detail}", if ok { "ok   " } else { "CHECK" });
            }
            self.log.push(Log { ok: Some(ok), label, detail });
        }
    }

    /// Show the result until a key is pressed.
    pub fn finish(&mut self, good: bool, text: &str) {
        self.status = if good { green(text) } else { red(text) };
        if !self.open {
            println!("\n{}", self.status);
            return;
        }
        while self.key().is_some() {}
        loop {
            let mut body = vec![String::new()];
            body.extend(self.panels());
            body.extend([String::new(), self.status.clone()]);
            self.draw(body, "enter back to the menu", false);
            if matches!(self.key(), Some(Key::Enter | Key::Esc | Key::Char(' ' | 'q'))) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_line_up() {
        assert_eq!(vlen("\x1b[38;5;173mabc\x1b[0m"), 3);
        for (title, footer) in [("", ""), ("MENU", ""), ("", "v2.0.0"), ("A", "B")] {
            let lines = panel(&["one".into(), "◆ two".into()], 50, title, footer, faint);
            assert!(lines.iter().all(|l| vlen(l) == 50), "{lines:?}");
        }
        assert_eq!(clip("abcdef", 4), "abc…");
        assert_eq!(wrap("abcde\nf", 3), ["abc", "de", "f"]);
    }
}

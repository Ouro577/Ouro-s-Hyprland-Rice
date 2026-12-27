// Process + D-Bus helpers. Everything runs on the GLib main loop; no threads, no shells.
use gtk4 as gtk;
use gtk::{gio, glib, prelude::*};
use std::ffi::OsStr;
use std::path::PathBuf;

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/".into()))
}

pub fn home_str(rel: &str) -> String {
    home().join(rel).to_string_lossy().into_owned()
}

pub fn runtime_dir() -> PathBuf {
    std::env::var("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir())
}

pub fn socket_path() -> PathBuf {
    runtime_dir().join(if std::env::var_os("RICE_BAR_TEST").is_some() { "rice-bar-test.sock" } else { "rice-bar.sock" })
}

fn argv<'a>(args: &[&'a str]) -> Vec<&'a OsStr> {
    args.iter().map(|s| OsStr::new(*s)).collect()
}

/// Fire and forget (GSubprocess reaps the child).
pub fn spawn(args: &[&str]) {
    if let Err(e) = gio::Subprocess::newv(&argv(args), gio::SubprocessFlags::NONE) {
        eprintln!("rice-bar: spawn {:?}: {e}", args.first());
    }
}

/// Same, but returns the handle (to signal it later).
pub fn spawn_handle(args: &[&str], quiet: bool) -> Option<gio::Subprocess> {
    let flags = if quiet {
        gio::SubprocessFlags::STDOUT_SILENCE | gio::SubprocessFlags::STDERR_SILENCE
    } else {
        gio::SubprocessFlags::NONE
    };
    gio::Subprocess::newv(&argv(args), flags).ok()
}

/// Run, capture stdout (optionally feed stdin). Result: (stdout, success).
pub async fn run(args: Vec<String>, stdin: Option<String>) -> (String, bool) {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let mut flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE;
    if stdin.is_some() {
        flags |= gio::SubprocessFlags::STDIN_PIPE;
    }
    let Ok(p) = gio::Subprocess::newv(&argv(&a), flags) else { return (String::new(), false) };
    let input = stdin;
    match p.communicate_utf8_future(input).await {
        Ok((out, _)) => (out.map(|s| s.to_string()).unwrap_or_default(), p.is_successful()),
        Err(_) => (String::new(), false),
    }
}

pub fn run_then(args: &[&str], f: impl FnOnce(String, bool) + 'static) {
    let v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    glib::spawn_future_local(async move {
        let (o, ok) = run(v, None).await;
        f(o, ok);
    });
}

/// Long-running line stream; `on_exit` is called when it ends.
pub fn stream_lines(args: &[&str], on_line: impl Fn(&str) + 'static, on_exit: impl FnOnce() + 'static) {
    let a = argv(args);
    let p = match gio::Subprocess::newv(&a, gio::SubprocessFlags::STDOUT_PIPE) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("rice-bar: {:?}: {e}", args.first());
            glib::timeout_add_local_once(std::time::Duration::from_secs(1), on_exit);
            return;
        }
    };
    let input = gio::DataInputStream::new(&p.stdout_pipe().unwrap());
    glib::spawn_future_local(async move {
        loop {
            match input.read_line_utf8_future(glib::Priority::DEFAULT).await {
                Ok(Some(line)) => on_line(&line),
                _ => break,
            }
        }
        let _ = p.wait_future().await;
        on_exit();
    });
}

// ---------- D-Bus (system bus) ----------
thread_local! {
    static SYSBUS: std::cell::RefCell<Option<gio::DBusConnection>> = const { std::cell::RefCell::new(None) };
}

pub async fn sysbus() -> Option<gio::DBusConnection> {
    if let Some(c) = SYSBUS.with(|b| b.borrow().clone()) {
        if !c.is_closed() {
            return Some(c);
        }
    }
    let c = gio::bus_get_future(gio::BusType::System).await.ok()?;
    SYSBUS.with(|b| *b.borrow_mut() = Some(c.clone()));
    Some(c)
}

pub async fn call(
    bus: &gio::DBusConnection,
    dest: &str,
    path: &str,
    iface: &str,
    method: &str,
    args: Option<glib::Variant>,
) -> Option<glib::Variant> {
    bus.call_future(Some(dest), path, iface, method, args.as_ref(), None, gio::DBusCallFlags::NONE, 3000)
        .await
        .ok()
}

/// org.freedesktop.DBus.Properties.GetAll -> a{sv}
pub async fn get_all(bus: &gio::DBusConnection, dest: &str, path: &str, iface: &str) -> Option<glib::Variant> {
    call(bus, dest, path, "org.freedesktop.DBus.Properties", "GetAll", Some((iface,).to_variant()))
        .await
        .map(|v| v.child_value(0))
}

/// Value of `key` in an a{sv} dict.
pub fn prop(d: &glib::Variant, key: &str) -> Option<glib::Variant> {
    for i in 0..d.n_children() {
        let e = d.child_value(i);
        if e.n_children() == 2 && e.child_value(0).str() == Some(key) {
            let v = e.child_value(1);
            return Some(if v.is_type(glib::VariantTy::VARIANT) { v.as_variant().unwrap_or(v) } else { v });
        }
    }
    None
}
pub fn prop_bool(d: &glib::Variant, key: &str) -> bool {
    prop(d, key).and_then(|v| v.get::<bool>()).unwrap_or(false)
}
pub fn prop_u32(d: &glib::Variant, key: &str) -> u32 {
    prop(d, key)
        .and_then(|v| v.get::<u32>().or_else(|| v.get::<u8>().map(u32::from)))
        .unwrap_or(0)
}
pub fn prop_str(d: &glib::Variant, key: &str) -> String {
    prop(d, key).and_then(|v| v.str().map(str::to_string)).unwrap_or_default()
}
pub fn prop_paths(d: &glib::Variant, key: &str) -> Vec<String> {
    prop(d, key).map(|v| paths(&v)).unwrap_or_default()
}
pub fn paths(v: &glib::Variant) -> Vec<String> {
    (0..v.n_children()).filter_map(|i| v.child_value(i).str().map(str::to_string)).collect()
}

// rice-bar: native top bar + panels for the rice desktop (GTK4 + layer-shell).
//   rice-bar                  run the bar (single instance)
//   rice-bar toggle <panel>   audio | network | bluetooth | settings | power | media | code
//   rice-bar open <panel> | rice-bar close
//   rice-bar open settings theme|cursor|bar
mod app;
mod bar;
mod dbus;
mod host;
mod panels;
mod theme;
mod ui;
mod util;

use gtk4 as gtk;
use gtk::glib;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};

thread_local! {
    pub static START: std::time::Instant = std::time::Instant::now();
}

fn client(args: &[String]) -> i32 {
    let cmd = args.join(" ");
    match UnixStream::connect(util::socket_path()) {
        Ok(mut s) => {
            let _ = s.write_all(format!("{cmd}\n").as_bytes());
            let mut reply = String::new();
            let _ = BufReader::new(&s).read_line(&mut reply);
            0
        }
        Err(e) => {
            eprintln!("rice-bar: not running ({e})");
            1
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        if args[0] == "-h" || args[0] == "--help" {
            println!("usage: rice-bar [toggle|open <panel> | close]");
            return;
        }
        std::process::exit(client(&args));
    }
    START.with(|_| ());
    let sock = util::socket_path();
    if UnixStream::connect(&sock).is_ok() {
        eprintln!("rice-bar: already running");
        std::process::exit(1);
    }
    let _ = std::fs::remove_file(&sock);
    let listener = UnixListener::bind(&sock).expect("bind socket");
    gtk::init().expect("gtk init");
    app::start();
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let mut line = String::new();
            let mut r = BufReader::new(&s);
            if r.read_line(&mut line).is_ok() {
                let cmd = line.trim().to_string();
                glib::MainContext::default().invoke(move || app::ipc(&cmd));
            }
            let _ = (&s).write_all(b"ok\n");
        }
    });
    glib::MainLoop::new(None, false).run();
}

// VS Code: continue in the most recent window, open a folder, recent projects.
use crate::app::app;
use crate::host::{header, Header, Panel};
use crate::ui::{self, Empty, Row};
use crate::util;
use gtk4 as gtk;
use gtk::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

const CLASSES: [&str; 5] = ["code", "code-oss", "code - oss", "vscodium", "code-insiders"];
const RECENT_PY: &str = "import json,runpy,sys; m=runpy.run_path(sys.argv[1]); print(json.dumps(m['recent_projects']()[:6]))";

pub struct Code {
    root: gtk::Box,
    head: Header,
    list: gtk::Box,
    empty: Rc<Empty>,
    rows: RefCell<Vec<Rc<Row>>>,
}

fn vscode_menu() -> String {
    util::home_str(".local/bin/vscode-menu")
}

impl Code {
    pub fn new() -> Rc<Code> {
        let root = ui::vbox(8);
        let head = header("VS Code");
        root.append(&head.root);
        let open = ui::vbox(2);
        let cont = Row::new("\u{F0A1E}", "Continue in VS Code", false);
        cont.set_detail("Focus your most recent window");
        cont.on_click(|| {
            app().host.close();
            util::spawn(&[&vscode_menu(), "focus"]);
        });
        let folder = Row::new("\u{F0770}", "Open folder…", false);
        folder.set_detail("Choose a project on this computer");
        folder.on_click(|| {
            app().host.close();
            util::spawn(&[&vscode_menu(), "folder"]);
        });
        open.append(&cont.root);
        open.append(&folder.root);
        root.append(&open);
        let sec = ui::section("Recent projects");
        let empty = Empty::new("\u{F024B}", "No recent projects yet");
        sec.list.append(&empty.root);
        let list = ui::vbox(2);
        sec.list.append(&list);
        root.append(&sec.root);
        Rc::new(Code { root, head, list, empty, rows: RefCell::new(vec![]) })
    }

    fn set_projects(&self, paths: Vec<String>) {
        while let Some(c) = self.list.first_child() {
            self.list.remove(&c);
        }
        let home = util::home().to_string_lossy().into_owned();
        let mut rows = vec![];
        for p in &paths {
            let path = std::path::Path::new(p);
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone());
            let parent = path.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
            let short = if parent.starts_with(&home) { format!("~{}", &parent[home.len()..]) } else { parent };
            let r = Row::new("\u{F024B}", &name, false);
            r.set_detail(&short);
            let p = p.clone();
            r.on_click(move || {
                app().host.close();
                util::spawn(&["code", "--new-window", &p]);
            });
            self.list.append(&r.root);
            rows.push(r);
        }
        *self.rows.borrow_mut() = rows;
        self.empty.root.set_visible(paths.is_empty());
        self.list.set_visible(!paths.is_empty());
    }
}

impl Panel for Code {
    fn name(&self) -> &'static str {
        "code"
    }
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }
    fn opened(self: Rc<Self>) {
        let w = Rc::downgrade(&self);
        util::run_then(&["python3", "-I", "-c", RECENT_PY, &vscode_menu()], move |out, _| {
            if let Some(c) = w.upgrade() {
                c.set_projects(serde_json::from_str::<Vec<String>>(out.trim()).unwrap_or_default());
            }
        });
        let w = Rc::downgrade(&self);
        util::run_then(&["hyprctl", "-j", "clients"], move |out, _| {
            let Some(c) = w.upgrade() else { return };
            let n = serde_json::from_str::<serde_json::Value>(&out)
                .ok()
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default()
                .iter()
                .filter(|x| CLASSES.contains(&x["class"].as_str().unwrap_or("").to_lowercase().as_str()))
                .count();
            c.head.set_sub(&match n {
                0 => "Not running".to_string(),
                1 => "Running · 1 window".to_string(),
                n => format!("Running · {n} windows"),
            });
        });
    }
}

// Now playing: cover, title/artist, transport controls.
use crate::app::Status;
use crate::host::Panel;
use crate::ui::{self, Cover, IconButton};
use crate::util;
use gtk4 as gtk;
use gtk::prelude::*;
use std::rc::Rc;

pub struct Media {
    root: gtk::Box,
    cover: Rc<Cover>,
    placeholder: gtk::Label,
    song: gtk::Label,
    artist: gtk::Label,
    shuffle: IconButton,
    repeat: IconButton,
    play_icon: gtk::Label,
}

fn media(a: &str) {
    util::spawn(&["rice-media", a]);
}

impl Media {
    pub fn new() -> Rc<Media> {
        let root = ui::vbox(8);
        let top = ui::hbox(12);
        let ov = gtk::Overlay::new();
        let cover = Cover::new(64, 10.0);
        ov.set_child(Some(&cover.area));
        let placeholder = ui::icon("\u{F075A}", 20);
        placeholder.add_css_class("muted");
        placeholder.set_can_target(false);
        ov.add_overlay(&placeholder);
        top.append(&ov);
        let col = ui::vbox(2);
        col.set_valign(gtk::Align::Center);
        col.set_hexpand(true);
        let song = ui::elabel("Nothing playing", &["s14", "w6"]);
        let artist = ui::elabel("", &["s13", "muted"]);
        col.append(&song);
        col.append(&artist);
        top.append(&col);
        root.append(&top);

        let ctl = ui::hbox(8);
        ctl.set_halign(gtk::Align::Center);
        ctl.set_valign(gtk::Align::Center);
        let holder = ui::hbox(0);
        holder.set_size_request(-1, 48);
        let shuffle = IconButton::new("", 28, 14, || media("shuffle"));
        let prev = IconButton::new("\u{F04AE}", 36, 16, || media("previous"));
        let play = ui::hbox(0);
        play.add_css_class("playbtn");
        play.set_hexpand(false);
        play.set_size_request(44, 44);
        play.set_valign(gtk::Align::Center);
        let play_icon = ui::icon("\u{F040A}", 20);
        play_icon.set_hexpand(true);
        play.append(&play_icon);
        ui::clickable(&play, false, |_| media("toggle"));
        let next = IconButton::new("\u{F04AD}", 36, 16, || media("next"));
        let repeat = IconButton::new("", 28, 14, || media("repeat"));
        for w in [&shuffle.root, &prev.root, &play, &next.root, &repeat.root] {
            ctl.append(w);
        }
        ctl.set_hexpand(true);
        holder.append(&ctl);
        root.append(&holder);
        Rc::new(Media { root, cover, placeholder, song, artist, shuffle, repeat, play_icon })
    }

    pub fn set_cover(&self, path: Option<&str>) {
        self.cover.set_file(path);
        self.placeholder.set_visible(path.is_none());
    }

    pub fn update(&self, st: &Status) {
        let parts: Vec<&str> = st.track.split(" — ").collect();
        let (artist, song) = if parts.len() > 1 { (parts[0].to_string(), parts[1..].join(" — ")) } else { (String::new(), st.track.clone()) };
        self.song.set_text(if song.is_empty() { "Nothing playing" } else { &song });
        self.artist.set_text(&artist);
        self.artist.set_visible(!artist.is_empty());
        self.shuffle.root.set_visible(!st.shuffle.is_empty());
        self.shuffle.set_icon(&st.shuffle);
        self.shuffle.set_muted(st.shuffle_tooltip.contains("off"));
        self.repeat.root.set_visible(!st.repeat.is_empty());
        self.repeat.set_icon(&st.repeat);
        self.repeat.set_muted(st.repeat_tooltip.contains("off"));
        self.play_icon.set_text(if st.spotify.is_empty() { "\u{F040A}" } else { &st.spotify });
    }
}

impl Panel for Media {
    fn name(&self) -> &'static str {
        "media"
    }
    fn width(&self) -> i32 {
        304
    }
    fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }
    fn opened(self: Rc<Self>) {}
}

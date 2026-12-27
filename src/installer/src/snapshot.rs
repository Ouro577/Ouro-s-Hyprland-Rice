//! Snapshots of the desktop, taken before anything changes.
//!
//! `manifest` lists each path as present, absent or extra. "extra" folders are full copies
//! kept for safety; a restore only puts them back when the original is gone.
use crate::files;
use crate::plan;
use crate::system::Ctx;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const FOLDER_LIMIT: u64 = 300 * 1024 * 1024;

pub struct Snapshot {
    pub name: String,
    pub reason: String,
    pub dir: PathBuf,
}

type Res<T> = Result<T, String>;

fn at<T>(r: std::io::Result<T>, what: &Path) -> Res<T> {
    r.map_err(|e| format!("{}: {e}", what.display()))
}

/// Oldest first. The backup made by the old shell installer counts as the first one.
pub fn list(home: &Path) -> Vec<Snapshot> {
    let state = home.join(".local/state/rice");
    let mut out = vec![];
    if state.join("pre-install/manifest").is_file() {
        out.push(Snapshot {
            name: "original".into(),
            reason: "before the first install".into(),
            dir: state.join("pre-install"),
        });
    }
    let mut dirs: Vec<PathBuf> = fs::read_dir(state.join("snapshots"))
        .map(|d| d.flatten().map(|e| e.path()).filter(|p| p.join("manifest").is_file()).collect())
        .unwrap_or_default();
    dirs.sort();
    for dir in dirs {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let reason = fs::read_to_string(dir.join("reason")).unwrap_or_default().trim().to_string();
        out.push(Snapshot { name, reason, dir });
    }
    out
}

fn manifest(s: &Snapshot) -> Res<Vec<(String, String)>> {
    let path = s.dir.join("manifest");
    let mut out = vec![];
    for line in at(fs::read_to_string(&path), &path)?.lines() {
        let Some((kind, rel)) = line.split_once('\t') else { continue };
        let safe = !rel.is_empty() && !rel.starts_with('/') && !rel.split('/').any(|p| p == ".." || p == "." || p.is_empty());
        if !safe {
            return Err(format!("{}: unsafe path {rel:?}", path.display()));
        }
        out.push((kind.to_string(), rel.to_string()));
    }
    Ok(out)
}

/// `~/.config/hypr` can itself be a link into someone's dotfiles repo. Then the link is what
/// gets saved and replaced, so their repo is never written to.
pub fn anchor(home: &Path, rel: &str) -> String {
    let mut parts = rel.splitn(3, '/');
    if let (Some(".config"), Some(app), Some(_)) = (parts.next(), parts.next(), parts.next()) {
        let folder = format!(".config/{app}");
        if app != "systemd" && home.join(&folder).is_symlink() {
            return folder;
        }
    }
    rel.to_string()
}

pub fn take(ctx: &Ctx, reason: &str, touched: &[String]) -> Res<Snapshot> {
    let home = &ctx.home;
    let root = home.join(".local/state/rice/snapshots");
    at(fs::create_dir_all(&root), &root)?;
    at(fs::set_permissions(&root, fs::Permissions::from_mode(0o700)), &root)?;
    let stamp = ctx.read("date", &["+%Y-%m-%d_%H-%M-%S"]).ok_or("cannot read the date")?;
    let mut name = stamp.clone();
    let mut n = 1;
    while root.join(&name).exists() {
        n += 1;
        name = format!("{stamp}_{n}");
    }
    let tmp = root.join(format!(".{name}"));
    at(files::remove(&tmp), &tmp)?;
    let store = tmp.join("files");
    at(fs::create_dir_all(&store), &store)?;

    // Paths from earlier snapshots stay tracked even if this version dropped them.
    let mut paths: BTreeSet<String> = touched.iter().map(|p| anchor(home, p)).collect();
    for old in list(home) {
        paths.extend(manifest(&old)?.into_iter().filter(|(k, _)| k != "extra").map(|(_, p)| anchor(home, &p)));
    }
    let inside = |rel: &str| rel.match_indices('/').any(|(i, _)| paths.contains(&rel[..i]));
    let mut lines = String::new();
    for rel in paths.iter().filter(|p| !inside(p)) {
        let from = home.join(rel);
        if files::exists(&from) {
            at(files::copy_tree(&from, &store.join(rel)), &from)?;
            lines += &format!("present\t{rel}\n");
        } else {
            lines += &format!("absent\t{rel}\n");
        }
    }
    for app in plan::DESKTOP_FOLDERS {
        let rel = format!(".config/{app}");
        let from = home.join(&rel);
        if !from.is_dir() || from.is_symlink() || files::size(&from) > FOLDER_LIMIT {
            continue;
        }
        // Separate from files/ so the exact copies above are not mixed with these.
        at(files::copy_tree(&from, &tmp.join("folders").join(&rel)), &from)?;
        lines += &format!("extra\t{rel}\n");
    }
    let write = |file: &str, text: &str| at(fs::write(tmp.join(file), text), &tmp.join(file));
    write("reason", reason)?;
    write("services.tsv", &ctx.services())?;
    write("gsettings.tsv", &ctx.gsettings())?;
    write("manifest", &lines)?;
    let dir = root.join(&name);
    at(fs::rename(&tmp, &dir), &dir)?;
    Ok(Snapshot { name, reason: reason.into(), dir })
}

/// What each path looked like at snapshot `index`. A path that snapshot did not know about
/// yet is taken from the first later one that did: nothing touched it in between.
fn state_at(all: &[Snapshot], index: usize) -> Res<BTreeMap<String, Option<PathBuf>>> {
    let mut out: BTreeMap<String, Option<PathBuf>> = BTreeMap::new();
    for s in &all[index..] {
        for (kind, rel) in manifest(s)? {
            if kind == "extra" || out.contains_key(&rel) {
                continue;
            }
            // Already covered by a linked folder from an earlier snapshot, or the other way round.
            if out.keys().any(|k| rel.starts_with(&format!("{k}/")) || k.starts_with(&format!("{rel}/"))) {
                continue;
            }
            let saved = s.dir.join("files").join(&rel);
            let value = if kind == "present" {
                if !files::exists(&saved) {
                    return Err(format!("backup {} is incomplete: {rel} is missing", s.name));
                }
                Some(saved)
            } else {
                None
            };
            out.insert(rel, value);
        }
    }
    Ok(out)
}

/// Put the files back as they were at the named snapshot.
pub fn restore(ctx: &Ctx, name: &str) -> Res<()> {
    let all = list(&ctx.home);
    let index = all.iter().position(|s| s.name == name).ok_or(format!("no backup called {name}"))?;
    let state = state_at(&all, index)?;
    // Everything is read and checked by now; only then change files.
    for (rel, saved) in &state {
        let to = ctx.home.join(rel);
        // Inside a folder that is now a link into someone's dotfiles: not ours.
        if anchor(&ctx.home, rel) != *rel {
            continue;
        }
        at(files::remove(&to), &to)?;
        if let Some(from) = saved {
            at(files::copy_tree(from, &to), &to)?;
        } else {
            // Tidy folders this leaves empty, but never ~/.config or ~/.local/bin themselves.
            let mut dir = Path::new(rel).parent();
            while let Some(d) = dir.filter(|d| d.components().count() >= 2 && *d != Path::new(".local/bin")) {
                if fs::remove_dir(ctx.home.join(d)).is_err() {
                    break;
                }
                dir = d.parent();
            }
        }
    }
    let s = &all[index];
    for (kind, rel) in manifest(s)? {
        let to = ctx.home.join(&rel);
        if kind == "extra" && !files::exists(&to) {
            at(files::copy_tree(&s.dir.join("folders").join(&rel), &to), &to)?;
        }
    }
    Ok(())
}

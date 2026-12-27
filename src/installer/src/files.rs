//! Small file helpers. Nothing here follows a symlink by accident.
use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

pub fn exists(p: &Path) -> bool {
    p.symlink_metadata().is_ok()
}

/// Remove a file, link or folder. Links are unlinked, never followed.
pub fn remove(p: &Path) -> io::Result<()> {
    match p.symlink_metadata() {
        Ok(m) if m.is_dir() => fs::remove_dir_all(p),
        Ok(_) => fs::remove_file(p),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Copy a file, link or whole folder, keeping links, modes and times. Sockets and pipes are skipped.
pub fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    let meta = from.symlink_metadata()?;
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    if meta.is_symlink() {
        symlink(fs::read_link(from)?, to)
    } else if meta.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()))?;
        }
        fs::set_permissions(to, meta.permissions())
    } else if meta.is_file() {
        fs::copy(from, to)?;
        if let Ok(time) = meta.modified() {
            let _ = fs::File::open(to).and_then(|f| f.set_modified(time));
        }
        Ok(())
    } else {
        Ok(())
    }
}

/// Put a file in place in one step, so a running program never sees half of it.
pub fn place(from: &Path, to: &Path, mode: u32) -> io::Result<()> {
    let tmp = staging(to)?;
    fs::copy(from, &tmp)?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
    swap(&tmp, to)
}

pub fn link(target: &Path, to: &Path) -> io::Result<()> {
    let tmp = staging(to)?;
    symlink(target, &tmp)?;
    swap(&tmp, to)
}

pub fn write(to: &Path, text: &str) -> io::Result<()> {
    let tmp = staging(to)?;
    fs::write(&tmp, text)?;
    swap(&tmp, to)
}

fn staging(to: &Path) -> io::Result<std::path::PathBuf> {
    let parent = to.parent().ok_or_else(|| io::Error::other("no parent folder"))?;
    fs::create_dir_all(parent)?;
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    let tmp = parent.join(format!(".{name}.rice-new"));
    remove(&tmp)?;
    Ok(tmp)
}

fn swap(tmp: &Path, to: &Path) -> io::Result<()> {
    // A real folder in the way cannot be replaced by rename.
    if to.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        fs::remove_dir_all(to)?;
    }
    fs::rename(tmp, to)
}

pub fn size(p: &Path) -> u64 {
    match p.symlink_metadata() {
        Ok(m) if m.is_dir() => fs::read_dir(p).map_or(0, |d| d.flatten().map(|e| size(&e.path())).sum()),
        Ok(m) if m.is_file() => m.len(),
        _ => 0,
    }
}

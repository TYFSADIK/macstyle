// Putting files in place so that the uninstall can take them out again: every path the install
// writes is listed in installed.list, and whatever was there before is kept in original/files.
// (The same record as the shell version's lib/files.sh.)
use crate::paths;
use crate::sys::{Ctx, R};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// rm -rf: a file, a link (not what it points to) or a folder.
pub fn rm_rf(p: &Path) -> R<()> {
    match fs::symlink_metadata(p) {
        Err(_) => Ok(()),
        Ok(m) if m.is_dir() => fs::remove_dir_all(p).ctx(p.display()),
        Ok(_) => fs::remove_file(p).ctx(p.display()),
    }
}

fn set_mtime(p: &Path, m: &fs::Metadata) {
    if let Ok(f) = fs::File::open(p) {
        let t = m.modified();
        if let Ok(t) = t {
            let _ = f.set_modified(t);
        }
    }
}

/// cp -a: a copy with links, permissions and times kept.
pub fn copy_a(src: &Path, dest: &Path) -> R<()> {
    let m = fs::symlink_metadata(src).ctx(src.display())?;
    if m.file_type().is_symlink() {
        let target = fs::read_link(src).ctx(src.display())?;
        std::os::unix::fs::symlink(&target, dest).ctx(dest.display())?;
    } else if m.is_dir() {
        fs::create_dir(dest).or_else(|e| if dest.is_dir() { Ok(()) } else { Err(e) }).ctx(dest.display())?;
        let mut names: Vec<_> = fs::read_dir(src).ctx(src.display())?.filter_map(|e| e.ok()).map(|e| e.file_name()).collect();
        names.sort();
        for n in names {
            copy_a(&src.join(&n), &dest.join(&n))?;
        }
        fs::set_permissions(dest, fs::Permissions::from_mode(m.mode() & 0o7777)).ctx(dest.display())?;
        set_mtime(dest, &m);
    } else {
        fs::copy(src, dest).ctx(format!("copy {} to {}", src.display(), dest.display()))?;
        fs::set_permissions(dest, fs::Permissions::from_mode(m.mode() & 0o7777)).ctx(dest.display())?;
        set_mtime(dest, &m);
    }
    Ok(())
}

pub fn mkdir_p(p: &Path) -> R<()> {
    fs::create_dir_all(p).ctx(p.display())
}

fn parent(p: &Path) -> PathBuf {
    p.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("/"))
}

/// The paths in installed.list, in the order they were added.
pub fn installed_list() -> Vec<PathBuf> {
    fs::read_to_string(&paths::get().installed).unwrap_or_default().lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect()
}

pub fn is_installed(p: &Path) -> bool {
    let s = p.to_string_lossy();
    fs::read_to_string(&paths::get().installed).unwrap_or_default().lines().any(|l| l == s)
}

/// Remember a path the install put in place.
pub fn mark_installed(p: &Path) -> R<()> {
    let ps = paths::get();
    mkdir_p(&ps.state)?;
    if is_installed(p) {
        return Ok(());
    }
    use std::io::Write;
    let mut f = fs::OpenOptions::new().create(true).append(true).open(&ps.installed).ctx(ps.installed.display())?;
    writeln!(f, "{}", p.display()).ctx(ps.installed.display())
}

/// Take paths out of installed.list.
pub fn unmark(remove: &[PathBuf]) -> R<()> {
    let ps = paths::get();
    let keep: Vec<String> = installed_list().into_iter().filter(|p| !remove.contains(p)).map(|p| p.to_string_lossy().into_owned() + "\n").collect();
    fs::write(&ps.installed, keep.concat()).ctx(ps.installed.display())
}

/// Where the saved copy of a path in the home folder lives.
pub fn original_of(path: &Path) -> PathBuf {
    let ps = paths::get();
    let rel = path.strip_prefix(&ps.home).unwrap_or(path);
    let rel = rel.strip_prefix("/").unwrap_or(rel);
    ps.original.join("files").join(rel)
}

/// Save PATH as it was before the first install, once.
pub fn keep_original(path: &Path) -> R<()> {
    if !exists(path) || is_installed(path) {
        return Ok(());
    }
    let saved = original_of(path);
    if exists(&saved) {
        return Ok(());
    }
    mkdir_p(&parent(&saved))?;
    copy_a(path, &saved)
}

/// Put SRC at DEST (a file or a folder), keeping the original.
pub fn put(src: &Path, dest: &Path) -> R<()> {
    keep_original(dest)?;
    rm_rf(dest)?;
    mkdir_p(&parent(dest))?;
    copy_a(src, dest)?;
    mark_installed(dest)
}

/// Write TEXT to DEST (mode 644), keeping the original.
pub fn write_file(dest: &Path, text: &str) -> R<()> {
    write_mode(dest, text, 0o644)
}

pub fn write_mode(dest: &Path, text: &str, mode: u32) -> R<()> {
    keep_original(dest)?;
    let dir = parent(dest);
    mkdir_p(&dir)?;
    let tmp = dir.join(format!(".{}.macstyle-tmp", dest.file_name().unwrap_or_default().to_string_lossy()));
    fs::write(&tmp, text).ctx(tmp.display())?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode)).ctx(tmp.display())?;
    rm_rf(dest)?;
    fs::rename(&tmp, dest).ctx(dest.display())?;
    mark_installed(dest)
}

/// Write a file of the user's own (not put in place by macstyle), atomically, keeping its mode.
pub fn write_atomic(path: &Path, text: &str, mode: Option<u32>) -> R<()> {
    let tmp = PathBuf::from(format!("{}.macstyle-tmp", path.display()));
    fs::write(&tmp, text).ctx(tmp.display())?;
    let mode = mode.or_else(|| fs::metadata(path).ok().map(|m| m.mode() & 0o7777)).unwrap_or(0o644);
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode)).ctx(tmp.display())?;
    fs::rename(&tmp, path).ctx(path.display())
}

pub fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_default()
}

pub fn chmod(p: &Path, mode: u32) -> R<()> {
    fs::set_permissions(p, fs::Permissions::from_mode(mode)).ctx(p.display())
}

pub fn touch(p: &Path) -> R<()> {
    if let Some(d) = p.parent() {
        mkdir_p(d)?;
    }
    fs::OpenOptions::new().create(true).append(true).open(p).map(|_| ()).ctx(p.display())
}

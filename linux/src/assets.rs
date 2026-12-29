// The files macstyle puts in place travel inside the program (build.rs packs them). They are
// unpacked once per run into a temporary folder, which then stands where the repository folder
// stood for the shell version.
use crate::sys::{Ctx, R};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static ARCHIVE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/assets.tar.gz"));
static TEMPS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub fn register_temp(p: &Path) {
    TEMPS.lock().unwrap().push(p.to_path_buf());
}

/// Remove every temporary folder of this run.
pub fn cleanup() {
    let dirs: Vec<PathBuf> = TEMPS.lock().unwrap().drain(..).collect();
    for d in dirs {
        let _ = std::fs::remove_dir_all(d);
    }
}

pub fn unpack_to(dest: &Path) -> R<()> {
    let gz = flate2::read::GzDecoder::new(ARCHIVE);
    let mut tar = tar::Archive::new(gz);
    tar.set_preserve_permissions(true);
    tar.set_preserve_mtime(true);
    tar.set_unpack_xattrs(false);
    tar.unpack(dest).ctx("unpacking macstyle's files")
}

/// The unpacked files (the "repository" of this run).
pub fn repo() -> &'static Path {
    static REPO: OnceLock<PathBuf> = OnceLock::new();
    REPO.get_or_init(|| {
        let dir = crate::sys::temp_dir("files").unwrap_or_else(|e| crate::ui::die(&e));
        unpack_to(&dir).unwrap_or_else(|e| crate::ui::die(&e));
        dir
    })
}

/// One embedded file, read without unpacking everything.
pub fn read(rel: &str) -> R<Vec<u8>> {
    use std::io::Read;
    let gz = flate2::read::GzDecoder::new(ARCHIVE);
    let mut tar = tar::Archive::new(gz);
    for e in tar.entries().ctx("macstyle's files")? {
        let mut e = e.ctx("macstyle's files")?;
        if e.path().map(|p| p == Path::new(rel)).unwrap_or(false) {
            let mut v = Vec::new();
            e.read_to_end(&mut v).ctx(rel)?;
            return Ok(v);
        }
    }
    Err(format!("{rel} is not among macstyle's files"))
}

pub fn read_string(rel: &str) -> R<String> {
    read(rel).map(|v| String::from_utf8_lossy(&v).into_owned())
}

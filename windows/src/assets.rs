//! The files macstyle carries inside macstyle.exe (see build.rs).
use std::{fs, path::Path};

include!(concat!(env!("OUT_DIR"), "/assets.rs"));

/// One embedded file, by its path in the repository ("windows/terminal/starship.toml").
pub fn get(path: &str) -> Option<&'static [u8]> {
    FILES.iter().find(|(p, _)| *p == path).map(|(_, b)| *b)
}

pub fn text(path: &str) -> String {
    String::from_utf8_lossy(get(path).unwrap_or_else(|| panic!("{path} is not built into macstyle.exe"))).into_owned()
}

/// Every embedded file under `prefix/`, written below `dest` with the rest of its path.
/// Returns how many were written.
pub fn extract(prefix: &str, dest: &Path) -> std::io::Result<usize> {
    let pre = format!("{}/", prefix.trim_end_matches('/'));
    let mut n = 0;
    for (p, bytes) in FILES {
        if let Some(rest) = p.strip_prefix(&pre) {
            let to = dest.join(rest.replace('/', "\\"));
            if let Some(d) = to.parent() { fs::create_dir_all(d)?; }
            fs::write(&to, bytes)?;
            n += 1;
        }
    }
    Ok(n)
}

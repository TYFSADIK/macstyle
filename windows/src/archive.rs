//! Zip files (fonts, the cursor, the PSReadLine package)
use crate::sys::{Ctx, Res};
use std::path::{Path, PathBuf};

/// Extracts the entries `keep` accepts (by their path in the zip, with /) below `dest`
pub fn extract_where(zip: &Path, dest: &Path, keep: impl Fn(&str) -> bool) -> Res<usize> {
    let f = std::fs::File::open(zip).ctx(&zip.display().to_string())?;
    let mut a = zip::ZipArchive::new(f).ctx("not a zip file")?;
    let mut n = 0;
    for i in 0..a.len() {
        let mut e = a.by_index(i).ctx("zip")?;
        if e.is_dir() { continue; }
        let Some(rel) = e.enclosed_name() else { continue };
        let name = rel.to_string_lossy().replace('\\', "/");
        if !keep(&name) { continue; }
        let to = dest.join(&rel);
        if let Some(d) = to.parent() { std::fs::create_dir_all(d).ctx(&d.display().to_string())?; }
        let mut out = std::fs::File::create(&to).ctx(&to.display().to_string())?;
        std::io::copy(&mut e, &mut out).ctx(&to.display().to_string())?;
        n += 1;
    }
    Ok(n)
}

/// The first entry whose file name is `name`, anywhere in the zip, written to `to`
pub fn extract_named(zip: &Path, name: &str, to: &Path) -> Res<bool> {
    let f = std::fs::File::open(zip).ctx(&zip.display().to_string())?;
    let mut a = zip::ZipArchive::new(f).ctx("not a zip file")?;
    for i in 0..a.len() {
        let mut e = a.by_index(i).ctx("zip")?;
        let Some(rel) = e.enclosed_name() else { continue };
        if rel.file_name().map(|f| f.to_string_lossy() == name).unwrap_or(false) && !e.is_dir() {
            if let Some(d) = to.parent() { std::fs::create_dir_all(d).ctx(&d.display().to_string())?; }
            let mut out = std::fs::File::create(to).ctx(&to.display().to_string())?;
            std::io::copy(&mut e, &mut out).ctx(&to.display().to_string())?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// Entries below the folder `folder` (anywhere in the zip), written below `dest` without that prefix
pub fn extract_folder(zip: &Path, folder: &str, dest: &Path) -> Res<usize> {
    let f = std::fs::File::open(zip).ctx(&zip.display().to_string())?;
    let mut a = zip::ZipArchive::new(f).ctx("not a zip file")?;
    let mut n = 0;
    let needle = format!("{folder}/");
    for i in 0..a.len() {
        let mut e = a.by_index(i).ctx("zip")?;
        if e.is_dir() { continue; }
        let Some(rel) = e.enclosed_name() else { continue };
        let name = rel.to_string_lossy().replace('\\', "/");
        let Some(pos) = name.find(&needle) else { continue };
        let rest: PathBuf = name[pos + needle.len()..].split('/').collect();
        let to = dest.join(rest);
        if let Some(d) = to.parent() { std::fs::create_dir_all(d).ctx(&d.display().to_string())?; }
        let mut out = std::fs::File::create(&to).ctx(&to.display().to_string())?;
        std::io::copy(&mut e, &mut out).ctx(&to.display().to_string())?;
        n += 1;
    }
    Ok(n)
}

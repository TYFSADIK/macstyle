// Unpacking downloads: .tar.gz, .tar.xz and .zip.
use crate::sys::{Ctx, R};
use std::io::Read;
use std::path::Path;

fn untar<T: Read>(reader: T, dest: &Path, only: &[&str]) -> R<()> {
    let mut tar = tar::Archive::new(reader);
    tar.set_preserve_permissions(true);
    tar.set_preserve_mtime(true);
    tar.set_unpack_xattrs(false);
    if only.is_empty() {
        return tar.unpack(dest).ctx(format!("unpacking into {}", dest.display()));
    }
    let mut found = 0;
    for e in tar.entries().ctx("archive")? {
        let mut e = e.ctx("archive")?;
        let name = e.path().ctx("archive")?.to_string_lossy().into_owned();
        if only.iter().any(|o| *o == name) {
            e.unpack_in(dest).ctx(&name)?;
            found += 1;
        }
    }
    if found < only.len() {
        return Err(format!("the archive lacks some of: {}", only.join(", ")));
    }
    Ok(())
}

pub fn untar_gz(data: &[u8], dest: &Path) -> R<()> {
    untar(flate2::read::GzDecoder::new(data), dest, &[])
}

/// Unpack a .tar.xz; with `only`, just those members (as `tar -xJf A NAMES...`).
pub fn untar_xz(data: &[u8], dest: &Path, only: &[&str]) -> R<()> {
    let mut raw = Vec::new();
    lzma_rs::xz_decompress(&mut std::io::BufReader::new(data), &mut raw).map_err(|e| format!("xz: {e:?}"))?;
    untar(raw.as_slice(), dest, only)
}

/// Unpack a zip, keeping executable bits (zipfile's extractall drops them; macstyle puts them back).
pub fn unzip(data: &[u8], dest: &Path) -> R<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).ctx("zip")?;
    for i in 0..z.len() {
        let mut f = z.by_index(i).ctx("zip")?;
        let Some(rel) = f.enclosed_name() else { continue };
        let out = dest.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out).ctx(out.display())?;
            continue;
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).ctx(p.display())?;
        }
        let mut buf = Vec::new();
        f.read_to_end(&mut buf).ctx(out.display())?;
        std::fs::write(&out, &buf).ctx(out.display())?;
        if let Some(mode) = f.unix_mode() {
            let mode = mode & 0o777;
            if mode != 0 {
                std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode)).ctx(out.display())?;
            }
        }
    }
    Ok(())
}

/// A file inside a zip, read without unpacking.
pub fn zip_member(data: &[u8], name: &str) -> Option<Vec<u8>> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).ok()?;
    let mut f = z.by_name(name).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    Some(buf)
}

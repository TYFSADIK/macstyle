// GNOME Shell extensions made for this exact GNOME version: the bundled copy when it declares the
// version, otherwise a download (the project's GitHub releases first, for extensions published
// there ahead of extensions.gnome.org, then extensions.gnome.org). A download is used only if its
// metadata.json lists this GNOME version: an extension made for another version can stop GNOME
// Shell from starting.
use crate::sys::{self, R};
use crate::{archive, net};
use std::path::Path;

const EGO: &str = "https://extensions.gnome.org";

/// (uuid, GitHub repository, asset name with {tag})
const GITHUB: &[(&str, &str, &str)] = &[("unite@hardpixel.eu", "hardpixel/unite-shell", "unite-{tag}.zip")];

fn major_of(v: &serde_json::Value) -> String {
    let s = match v {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    s.split('.').next().unwrap_or("").to_string()
}

fn declares(meta: &serde_json::Value, major: &str) -> bool {
    meta.get("shell-version").and_then(|v| v.as_array()).map(|a| a.iter().any(|v| major_of(v) == major)).unwrap_or(false)
}

/// Does the extension in DIR declare this GNOME version?
pub fn declares_gnome(dir: &Path, major: &str) -> bool {
    std::fs::read_to_string(dir.join("metadata.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .map(|m| declares(&m, major))
        .unwrap_or(false)
}

/// The metadata of a zip, if it declares this GNOME major version.
fn fits(data: &[u8], major: &str) -> Option<serde_json::Value> {
    let meta = archive::zip_member(data, "metadata.json")?;
    let meta: serde_json::Value = serde_json::from_slice(&meta).ok()?;
    declares(&meta, major).then_some(meta)
}

fn from_github(repo: &str, pattern: &str, major: &str) -> R<Option<(Vec<u8>, serde_json::Value, String)>> {
    // The release list page, not the API: no token needed and no API rate limit.
    let html = net::get_text(&format!("https://github.com/{repo}/releases"))?;
    let marker = format!("href=\"/{repo}/releases/tag/");
    let mut tags: Vec<String> = Vec::new();
    for part in html.split(&marker).skip(1) {
        let tag = part.split('"').next().unwrap_or("").to_string();
        if !tag.is_empty() && !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    for tag in tags.iter().take(6) {
        let url = format!("https://github.com/{repo}/releases/download/{tag}/{}", pattern.replace("{tag}", tag));
        let Ok(data) = net::get(&url) else { continue };
        if let Some(meta) = fits(&data, major) {
            return Ok(Some((data, meta, format!("GitHub {tag}"))));
        }
    }
    Ok(None)
}

fn from_ego(uuid: &str, major: &str) -> R<Option<(Vec<u8>, serde_json::Value, String)>> {
    let url = format!("{EGO}/extension-info/?uuid={}&shell_version={major}", uuid.replace('@', "%40"));
    let Ok(info) = net::get_text(&url) else { return Ok(None) };
    let Ok(info) = serde_json::from_str::<serde_json::Value>(&info) else { return Ok(None) };
    let Some(dl) = info.get("download_url").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) else { return Ok(None) };
    let data = net::get(&format!("{EGO}{dl}"))?;
    Ok(fits(&data, major).map(|m| (data, m, "extensions.gnome.org".to_string())))
}

fn unpack(data: &[u8], dest: &Path) -> R<()> {
    crate::files::rm_rf(dest)?;
    crate::files::mkdir_p(dest)?;
    archive::unzip(data, dest)?;
    let schemas = dest.join("schemas");
    if schemas.is_dir() {
        sys::quiet("glib-compile-schemas", &[schemas.as_os_str()]);
    }
    Ok(())
}

pub enum Fetched {
    Ok,
    None(String),
}

/// Download one extension for GNOME MAJOR into DEST_DIR/UUID.
pub fn fetch(uuid: &str, major: &str, dest_dir: &Path) -> Fetched {
    let found = (|| -> R<Option<(Vec<u8>, serde_json::Value, String)>> {
        if let Some((_, repo, pattern)) = GITHUB.iter().find(|(u, _, _)| *u == uuid)
            && let Some(f) = from_github(repo, pattern, major)?
        {
            return Ok(Some(f));
        }
        from_ego(uuid, major)
    })();
    match found {
        Err(e) => Fetched::None(format!("download failed: {e}")),
        Ok(None) => Fetched::None(format!("no release for GNOME {major}")),
        Ok(Some((data, _meta, _source))) => match unpack(&data, &dest_dir.join(uuid)) {
            Ok(()) => Fetched::Ok,
            Err(e) => Fetched::None(format!("could not unpack: {e}")),
        },
    }
}

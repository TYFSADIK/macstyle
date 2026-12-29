// A whole frosted icon theme from a MacTahoe theme folder.
use super::battery::{is_battery_charging_icon, transform_battery_svg};
use super::engine::Engine;
use super::folder::{is_folder_icon, transform_folder_svg};
use crate::sys::{Ctx, R};
use std::path::{Path, PathBuf};

const FINDER_CLEAR: &str = include_str!("finder-clear.svg");
const FINDER_DARK: &str = include_str!("finder-dark.svg");

#[derive(Default, Debug)]
pub struct Stats {
    pub converted: u32,
    pub copied: u32,
    pub overridden: u32,
    pub failed: u32,
}

fn finder_override(src: &Path, mode: &str) -> Option<String> {
    let parent = src.parent()?;
    if src.file_name()? != "file-manager.svg" || parent.file_name()? != "scalable" || parent.parent()?.file_name()? != "apps" {
        return None;
    }
    match mode {
        "clear" | "light" => Some(FINDER_CLEAR.to_string()),
        "frosted-dark" | "dark-frosted" => Some(FINDER_CLEAR.replace(
            "stop-color=\"#b8b8be\" stop-opacity=\"0.2\"/><stop offset=\"0.52\" stop-color=\"#96969c\" stop-opacity=\"0.25\"/><stop offset=\"1\" stop-color=\"#7e7e84\" stop-opacity=\"0.3\"",
            "stop-color=\"#000000\" stop-opacity=\"0.2\"/><stop offset=\"0.52\" stop-color=\"#000000\" stop-opacity=\"0.25\"/><stop offset=\"1\" stop-color=\"#000000\" stop-opacity=\"0.3\"",
        )),
        "dark" => Some(FINDER_DARK.to_string()),
        _ => None,
    }
}

fn copy2(src: &Path, dest: &Path) -> R<()> {
    std::fs::copy(src, dest).ctx(src.display())?;
    if let Ok(m) = std::fs::metadata(src)
        && let (Ok(t), Ok(f)) = (m.modified(), std::fs::File::options().write(true).open(dest))
    {
        let _ = f.set_modified(t);
    }
    Ok(())
}

struct Gen<'a> {
    src: PathBuf,
    src_root: PathBuf,
    dest_root: &'a Path,
    mode: &'a str,
    engine: Engine,
    overrides: bool,
    stats: Stats,
}

impl Gen<'_> {
    fn walk(&mut self, cur_src: &Path, cur_dest: &Path) -> R<()> {
        let mut entries: Vec<_> = std::fs::read_dir(cur_src).ctx(cur_src.display())?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let source = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let target = cur_dest.join(&name);
            let ft = entry.file_type().ctx(source.display())?;
            if ft.is_symlink() {
                let raw = std::fs::read_link(&source).ctx(source.display())?;
                if source.is_dir() {
                    let resolved = std::fs::canonicalize(&source).unwrap_or(source.clone());
                    if !resolved.starts_with(&self.src_root) {
                        std::fs::create_dir_all(&target).ctx(target.display())?;
                        self.walk(&resolved, &target)?;
                        continue;
                    }
                }
                std::os::unix::fs::symlink(&raw, &target).ctx(target.display())?;
                continue;
            }
            if ft.is_dir() {
                std::fs::create_dir(&target).ctx(target.display())?;
                self.walk(&source, &target)?;
                continue;
            }
            if name == "icon-theme.cache" {
                continue;
            }
            let rel: Vec<String> = match source.strip_prefix(&self.src) {
                Ok(r) => r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect(),
                Err(_) => target
                    .strip_prefix(self.dest_root)
                    .map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect())
                    .unwrap_or_default(),
            };
            let context = rel.first().cloned().unwrap_or_default();
            let lower = name.to_lowercase();
            let is_svg = source.extension().map(|e| e.to_string_lossy().to_lowercase() == "svg").unwrap_or(false);
            if is_battery_charging_icon(&name) && is_svg {
                let text = String::from_utf8_lossy(&std::fs::read(&source).ctx(source.display())?).into_owned();
                if let Ok(out) = transform_battery_svg(&text, matches!(self.mode, "dark" | "frosted-dark")) {
                    std::fs::write(&target, out).ctx(target.display())?;
                    self.stats.converted += 1;
                    continue;
                }
            }
            if context == "status" || context == "actions" || lower.contains("symbolic") {
                copy2(&source, &target)?;
                self.stats.copied += 1;
                continue;
            }
            if self.overrides
                && let Some(o) = finder_override(&source, self.engine.mode.as_str())
            {
                std::fs::write(&target, o).ctx(target.display())?;
                self.stats.overridden += 1;
                self.stats.converted += 1;
                continue;
            }
            if is_svg {
                let text = String::from_utf8_lossy(&std::fs::read(&source).ctx(source.display())?).into_owned();
                let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                let is_app_scalable = context == "apps" && rel.iter().any(|p| p == "scalable") && !lower.contains("symbolic");
                let is_places_scalable = context == "places" && rel.iter().any(|p| p == "scalable") && is_folder_icon(&name);
                let result = if is_places_scalable { transform_folder_svg(&text, self.mode) } else { self.engine.transform(&text, is_app_scalable, &stem) };
                match result {
                    Ok(Some(out)) => {
                        std::fs::write(&target, out).ctx(target.display())?;
                        self.stats.converted += 1;
                        continue;
                    }
                    Ok(None) => {}
                    Err(_) => self.stats.failed += 1,
                }
            }
            copy2(&source, &target)?;
            self.stats.copied += 1;
        }
        Ok(())
    }
}

/// Make DEST (replacing what is there) from SRC in MODE: light, dark, frosted-dark, clear or tint.
pub fn generate(src: &Path, dest: &Path, mode: &str, cache: bool, overrides: bool) -> R<Stats> {
    if !["light", "clear", "dark", "frosted-dark", "dark-frosted", "tint"].contains(&mode) {
        return Err(format!("unknown mode {mode}"));
    }
    if !src.is_dir() {
        return Err(format!("source icon theme folder not found: {}", src.display()));
    }
    let src_root = std::fs::canonicalize(src).ctx(src.display())?;
    if std::fs::canonicalize(dest).map(|d| d == src_root).unwrap_or(false) {
        return Err("source and destination theme paths must differ".into());
    }
    crate::files::rm_rf(dest)?;
    std::fs::create_dir_all(dest).ctx(dest.display())?;
    // Python's walk compared resolved paths with the resolved source; the walk itself starts at SRC
    let mut g = Gen { src: src.to_path_buf(), src_root, dest_root: dest, mode, engine: Engine::new(mode), overrides, stats: Stats::default() };
    let start = src.to_path_buf();
    g.walk(&start, dest)?;
    let index = dest.join("index.theme");
    if index.exists() {
        let text = std::fs::read_to_string(&index).ctx(index.display())?;
        let name = dest.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let variant = match mode {
            "dark" => "dark",
            "frosted-dark" | "dark-frosted" => "frosted dark",
            _ => "frosted light",
        };
        let t = regex::Regex::new(r"(?m)^Name=.*$").unwrap().replace_all(&text, format!("Name={name}").as_str()).into_owned();
        let t = regex::Regex::new(r"(?m)^Comment=.*$")
            .unwrap()
            .replace_all(&t, format!("Comment=macOS Tahoe {variant} icon theme for Linux.").as_str())
            .into_owned();
        std::fs::write(&index, t).ctx(index.display())?;
    }
    if cache && crate::sys::have("gtk-update-icon-cache") {
        crate::sys::quiet("gtk-update-icon-cache", &[std::ffi::OsStr::new("-f"), "-t".as_ref(), dest.as_os_str()]);
    }
    Ok(g.stats)
}

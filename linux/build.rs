// Packs the files macstyle puts on a desktop (GNOME extensions, themes, wallpapers, settings, the
// terminal setup, the KDE widgets and layout) into one compressed archive inside the program, so a
// single file is all a computer needs. Links and executable bits are kept as they are.
use std::fs;
use std::path::{Path, PathBuf};

const PARTS: &[&str] = &[
    "extensions",
    "extensions-50",
    "extensions-51",
    "themes",
    "wallpapers",
    "settings",
    "terminal",
    "kde/layout.js",
    "kde/plasmoids",
    "lib/map-softer.json",
    "LICENSE",
    "CREDITS.md",
];

fn walk(root: &Path, rel: &Path, out: &mut Vec<PathBuf>) {
    let path = root.join(rel);
    let meta = fs::symlink_metadata(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    out.push(rel.to_path_buf());
    if meta.is_dir() {
        let mut names: Vec<_> = fs::read_dir(&path).unwrap().map(|e| e.unwrap().file_name()).collect();
        names.sort();
        for n in names {
            walk(root, &rel.join(n), out);
        }
    }
}

fn main() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("assets.tar.gz");
    let mut files = Vec::new();
    for p in PARTS {
        println!("cargo:rerun-if-changed={}", repo.join(p).display());
        walk(&repo, Path::new(p), &mut files);
    }
    let gz = flate2::write::GzEncoder::new(fs::File::create(&out).unwrap(), flate2::Compression::best());
    let mut tar = tar::Builder::new(gz);
    tar.follow_symlinks(false);
    tar.mode(tar::HeaderMode::Complete);
    for rel in &files {
        let full = repo.join(rel);
        let meta = fs::symlink_metadata(&full).unwrap();
        if meta.is_dir() {
            tar.append_dir(rel, &full).unwrap();
        } else {
            tar.append_path_with_name(&full, rel).unwrap();
        }
    }
    tar.into_inner().unwrap().finish().unwrap();
}

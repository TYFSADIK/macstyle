// Embeds the files macstyle needs on Windows (icons, wallpapers, the dock theme, terminal configs)
// into macstyle.exe, so the program is one file. Also adds the Windows manifest and the icon.
use std::{env, fs, path::Path, path::PathBuf};

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).flatten().collect();
    entries.sort_by_key(|e| e.path());
    for e in entries {
        let p = e.path();
        if p.is_dir() { walk(&p, out) } else { out.push(p) }
    }
}

fn main() {
    let here = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let repo = here.parent().unwrap().to_path_buf();
    // (folder or file in the repository, keep only files ending in one of these; empty: all)
    let parts: &[(&str, &[&str])] = &[
        ("wallpapers", &[".jpg", "CREDITS.txt"]),
        ("terminal/fastfetch.jsonc", &[]),
        ("terminal/lsd", &[".yaml"]),
        ("terminal/macstyle.palette", &[]),
        ("windows/icons/ico", &[".ico"]),
        ("windows/icons/svg", &[".svg"]),
        ("windows/icons/COPYING", &[]),
        ("windows/seelen-theme", &[]),
        ("windows/terminal", &[]),
        ("LICENSE", &[]),
        ("CREDITS.md", &[]),
    ];
    let mut files = Vec::new();
    for (part, ends) in parts {
        let p = repo.join(part);
        let mut found = Vec::new();
        if p.is_dir() { walk(&p, &mut found) } else { found.push(p.clone()) }
        for f in found {
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            if ends.is_empty() || ends.iter().any(|e| name.ends_with(e)) { files.push(f) }
        }
        println!("cargo:rerun-if-changed={}", p.display());
    }
    let mut code = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for f in &files {
        let rel = f.strip_prefix(&repo).unwrap().to_string_lossy().replace('\\', "/");
        code += &format!("    ({rel:?}, include_bytes!({:?})),\n", f.to_string_lossy());
    }
    code += "];\n";
    fs::write(PathBuf::from(env::var("OUT_DIR").unwrap()).join("assets.rs"), code).unwrap();

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=res/macstyle.rc");
        println!("cargo:rerun-if-changed=res/macstyle.manifest");
        let _ = embed_resource::compile("res/macstyle.rc", embed_resource::NONE);
    }
}

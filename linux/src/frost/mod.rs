// Frosted-glass icons: light and dark variants made from the MacTahoe icon theme (the Rust form of
// lib/frosted-icons, the converter of the shell version).
pub mod battery;
pub mod color;
pub mod defs;
pub mod engine;
pub mod folder;
pub mod geometry;
pub mod theme;
pub mod tile;
pub mod util;

/// macstyle frostify --src DIR --dest DIR [--mode MODE] [--no-cache] [--no-overrides]
/// macstyle frostify --file SVG [--mode MODE] [-o OUT]
pub fn cli(args: &[String]) -> crate::sys::R<()> {
    let val = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
    let mode = val("--mode").unwrap_or_else(|| "light".into());
    if let Some(file) = val("--file") {
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
        let name = std::path::Path::new(&file).file_name().unwrap_or_default().to_string_lossy().into_owned();
        let out =
            if folder::is_folder_icon(&name) { folder::transform_folder_svg(&text, &mode) } else { engine::Engine::new(&mode).transform(&text, true, "") }
                .map_err(|e| e.0)?
                .ok_or_else(|| format!("failed to transform {file}"))?;
        match val("--output").or_else(|| val("-o")) {
            Some(o) => std::fs::write(&o, out).map_err(|e| format!("{o}: {e}"))?,
            None => print!("{out}"),
        }
        return Ok(());
    }
    let home = crate::paths::get().icons_dir.clone();
    let dest = val("--dest").map(std::path::PathBuf::from).unwrap_or_else(|| {
        home.join(match mode.as_str() {
            "dark" => "MacTahoe-dark",
            "frosted-dark" | "dark-frosted" => "MacTahoe-Frosted-Dark",
            _ => "MacTahoe-Frosted-Light",
        })
    });
    let src = val("--src").map(std::path::PathBuf::from).unwrap_or_else(|| home.join("MacTahoe"));
    println!("Generating frosted icon theme from {} -> {} (mode={mode})...", src.display(), dest.display());
    let st = theme::generate(&src, &dest, &mode, !args.iter().any(|a| a == "--no-cache"), !args.iter().any(|a| a == "--no-overrides"))?;
    println!("\nSuccess! Generated {}:", dest.file_name().unwrap_or_default().to_string_lossy());
    println!("  {} icons converted to frosted glass", st.converted);
    if st.overridden > 0 {
        println!("  {} custom icons integrated (Finder clear face, etc.)", st.overridden);
    }
    println!("  {} non-convertible files and links copied", st.copied);
    if st.failed > 0 {
        println!("  {} icons failed conversion and were copied as they are", st.failed);
    }
    Ok(())
}

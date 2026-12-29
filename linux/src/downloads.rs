// macstyle downloads: the Downloads icon in the dock.
//   toggle         fan out the newest downloads (Downloads Fan extension); open the folder when
//                  the extension is off
//   open-folder    open the Downloads folder
//   open-latest    open the newest finished download with its default app
//   reveal-latest  show the newest finished download in Files
//   print-latest   print its path (for testing)
// Partial downloads (*.part, *.crdownload) and hidden files are skipped. DOWNLOADS_STACK_DIR
// overrides the folder (for testing).
use crate::sys;
use std::path::PathBuf;

fn folder() -> PathBuf {
    if let Ok(d) = std::env::var("DOWNLOADS_STACK_DIR")
        && !d.is_empty()
    {
        return PathBuf::from(d);
    }
    let d = sys::out("xdg-user-dir", &["DOWNLOAD"]);
    let p = PathBuf::from(&d);
    if !d.is_empty() && p.is_dir() { p } else { crate::paths::get().home.join("Downloads") }
}

fn latest(dir: &std::path::Path) -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name.ends_with(".part") || name.ends_with(".crdownload") {
            continue;
        }
        let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
        if !m.is_file() {
            continue;
        }
        let t = m.modified().unwrap_or(std::time::UNIX_EPOCH);
        if best.as_ref().map(|(bt, _)| t > *bt).unwrap_or(true) {
            best = Some((t, e.path()));
        }
    }
    best.map(|(_, p)| p)
}

pub fn run(args: &[String]) -> i32 {
    let dir = folder();
    let open = |p: &std::path::Path| -> i32 {
        let e = sys::exec("gio", &[std::ffi::OsStr::new("open"), p.as_os_str()]);
        eprintln!("gio: {e}");
        1
    };
    match args.first().map(String::as_str) {
        Some("toggle") => {
            if sys::quiet(
                "gdbus",
                &[
                    "call",
                    "--session",
                    "--timeout",
                    "3",
                    "--dest",
                    "org.macstyle.DownloadsFan",
                    "--object-path",
                    "/org/macstyle/DownloadsFan",
                    "--method",
                    "org.macstyle.DownloadsFan.Toggle",
                ],
            ) {
                0
            } else {
                open(&dir)
            }
        }
        Some("open-folder") => open(&dir),
        Some("open-latest") => open(&latest(&dir).unwrap_or(dir.clone())),
        Some("reveal-latest") => match latest(&dir) {
            Some(f) => {
                let e = sys::exec("nautilus", &[std::ffi::OsStr::new("--select"), f.as_os_str()]);
                eprintln!("nautilus: {e}");
                1
            }
            None => open(&dir),
        },
        Some("print-latest") => {
            println!("{}", latest(&dir).map(|p| p.display().to_string()).unwrap_or_default());
            0
        }
        _ => {
            eprintln!("usage: macstyle downloads toggle|open-folder|open-latest|reveal-latest|print-latest");
            2
        }
    }
}

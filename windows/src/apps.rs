//! The free, open-source apps macstyle sets up with winget, and starting them at every sign-in.
use crate::shell::{self, Shortcut, StartApp};
use crate::store::Store;
use crate::sys;
use crate::{reg, tasks, ui};
use std::time::Duration;

/// winget packages: id, what it is
pub const APPS: &[(&str, &str)] = &[
    ("Seelen.SeelenUI", "Seelen UI: a dock and a top bar"),
    ("QL-Win.QuickLook", "QuickLook: press Space on a file to preview it"),
    ("Microsoft.PowerToys", "PowerToys: Alt+Space searches apps and files, like Spotlight"),
];
pub const STORE_APPS: &[(&str, &str)] = &[("XP8JK4HZBVF435", "Auto Dark Mode: dark mode at sunset, and a tray switch")];

enum How { Shortcut,Self_ }
/// How each app starts at sign-in: Start menu name, text that identifies its own startup entry,
/// how, its process, arguments. Shortcut: macstyle puts one in the Startup folder. Self_: the app
/// registers itself the first time it runs; a shortcut is added only if it does not.
const AUTOSTART: &[(&str, &str, How, &str, &str)] = &[
    ("Seelen UI", "Seelen", How::Shortcut, "seelen-ui", ""),
    ("QuickLook", "QuickLook", How::Shortcut, "QuickLook", "/autorun"),
    ("PowerToys", "PowerToys", How::Self_, "PowerToys", ""),
    ("Auto Dark Mode", "AutoDarkMode", How::Self_, "AutoDarkModeSvc", ""),
];

pub fn winget() -> Option<std::path::PathBuf> { sys::find_exe("winget") }

pub fn winget_listed(id: &str, source: &str) -> bool {
    let Some(w) = winget() else { return false };
    sys::run(&w.to_string_lossy(), &["list", "--id", id, "-e", "--source", source, "--accept-source-agreements", "--disable-interactivity"])
        .map(|(_, out)| out.to_lowercase().contains(&id.to_lowercase())).unwrap_or(false)
}

const IN_PROGRESS: i32 = 0x8A15_0102u32 as i32;
const IN_USE: i32 = 0x8A15_0101u32 as i32;

/// `user`: for you only, without administrator (fzf, for one, became an all-users .msi in 2026 and
/// keeps its portable zip for this scope); the default scope is tried when there is no such installer
pub fn winget_install(st: &Store, id: &str, what: &str, source: &str, user: bool) {
    let Some(w) = winget() else { return };
    if winget_listed(id, source) { ui::ok(&format!("{what} (already installed)")); return; }
    ui::info(&format!("installing {what}..."));
    let mut scope_user = user;
    let mut code = 0;
    let mut tries = 0;
    while tries < 4 {
        let mut args = vec!["install", "--id", id, "-e", "--source", source];
        if scope_user { args.extend(["--scope", "user"]); }
        args.extend(["--silent", "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"]);
        code = sys::run(&w.to_string_lossy(), &args).map(|(c, _)| c).unwrap_or(-1);
        if code != 0 && scope_user && code != IN_PROGRESS && code != IN_USE { scope_user = false; continue; }
        tries += 1;
        if (code != IN_PROGRESS && code != IN_USE) || tries == 4 { break; }
        ui::info(&format!("another installation is running; trying again in 30 seconds ({tries} of 3)..."));
        std::thread::sleep(Duration::from_secs(30));
    }
    if code == 0 { st.add_winget(id); ui::ok(what); } else { ui::warn(&format!("{what} did not install (winget exit code {code})")); }
}

pub fn install(st: &Store) {
    for (id, what) in APPS { winget_install(st, id, what, "winget", false); }
    for (id, what) in STORE_APPS { winget_install(st, id, what, "msstore", false); }
}

/// Does the app start at sign-in by itself (a Run entry or a scheduled task of its own)?
fn starts_itself(m: &str, task_text: &mut Option<Vec<String>>) -> bool {
    let m = m.to_lowercase();
    let run = r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Run";
    for n in reg::value_names(run) {
        let v = reg::get_string(run, &n).unwrap_or_default();
        if format!("{n} {v}").to_lowercase().contains(&m) { return true; }
    }
    let t = task_text.get_or_insert_with(tasks::all_text);
    t.iter().any(|x| x.to_lowercase().contains(&m))
}

pub fn start_at_sign_in(st: &Store, apps: &[StartApp]) {
    let startup = sys::startup();
    let explorer = sys::windir().join("explorer.exe");
    for (name, m, how, proc_, arg) in AUTOSTART {
        let Some(app) = apps.iter().find(|a| a.name.starts_with(name)) else { ui::warn(&format!("{name} is not installed: skipped")); continue };
        // A desktop app is started by its file, a Store app through the Apps folder
        let (mut target, mut args) = (explorer.clone(), format!("shell:AppsFolder\\{}", app.id));
        if let Some(f) = app.file() {
            target = f.clone();
            args = arg.to_string();
            if *proc_ == "AutoDarkModeSvc" {
                if let Some(svc) = f.parent().and_then(|p| p.parent()).map(|p| p.join(r"core\AutoDarkModeSvc.exe")).filter(|p| p.is_file()) { target = svc; }
            }
        }
        if !sys::running(proc_) { let _ = sys::start(&target, &args); }
        let mut tt = None;
        let mut own = starts_itself(m, &mut tt);
        if matches!(how, How::Self_) && !own {
            for _ in 0..15 {
                std::thread::sleep(Duration::from_secs(1));
                tt = None;
                own = starts_itself(m, &mut tt);
                if own { break; }
            }
        }
        if own { ui::ok(&format!("{name} (starts at sign-in by itself)")); continue; }
        let lnk = startup.join(format!("{name} (macstyle).lnk"));
        match shell::create_shortcut(&lnk, &Shortcut { target: &target, args: &args, description: &format!("macstyle: starts {name} at sign-in"), minimized: true }) {
            Ok(()) => { st.add_installed_path(&lnk); ui::ok(&format!("{name} (starts at sign-in)")); }
            Err(e) => ui::warn(&format!("{name}: {e}")),
        }
    }
}

/// The apps macstyle installed, brought up to date (the automatic update)
pub fn upgrade(st: &Store) {
    let Some(w) = winget() else { ui::warn("winget is missing: apps not updated"); return };
    for id in st.winget() {
        let source = if id.chars().all(|c| c.is_ascii_alphanumeric()) && id.len() == 12 { "msstore" } else { "winget" };
        let r = sys::run(&w.to_string_lossy(), &["upgrade", "--id", &id, "-e", "--source", source, "--silent",
            "--accept-package-agreements", "--accept-source-agreements", "--disable-interactivity"]);
        match r {
            Ok((0, _)) => ui::ok(&format!("{id} is up to date")),
            Ok((c, _)) if c == 0x8A15_002Bu32 as i32 => ui::ok(&format!("{id}: no newer version")),
            Ok((c, _)) => ui::warn(&format!("{id}: winget exit code {c}")),
            Err(e) => ui::warn(&e),
        }
    }
}

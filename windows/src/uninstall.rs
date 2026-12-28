//! Puts everything back as it was before the first install: the registry values and files the
//! install changed, removes what it added (fonts, cursor, wallpapers, the dark-mode watcher, the
//! profile lines, the Windows Terminal profile, the update task) and, unless --keep-apps, the apps
//! it installed with winget. Also undoes an install made by the PowerShell version.
use crate::store::Store;
use crate::sys::{self, Res};
use crate::{apps, deploy, lockscreen, powertoys, reg, seelen, shell, tasks, terminal, text, ui};
use std::path::PathBuf;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

pub struct Opts { pub yes: bool, pub keep_apps: bool }

/// One line of installed.txt: a file or folder, a registry key, or a scheduled task
pub fn remove_installed(p: &str) {
    if let Some(t) = p.strip_prefix("task:") {
        let (folder, name) = t.rsplit_once('\\').map(|(f, n)| (if f.is_empty() { "\\" } else { f }, n)).unwrap_or(("\\", t));
        tasks::delete(folder, name);
        return;
    }
    if reg::is_reg_path(p) { let _ = reg::delete_tree(p); return; }
    let path = PathBuf::from(p);
    if !path.exists() { return; }
    let fonts = sys::localappdata().join(r"Microsoft\Windows\Fonts");
    if path.starts_with(&fonts) { sys::remove_font(&path); }
    let _ = sys::remove(&path);
}

/// A program inside %LOCALAPPDATA%\macstyle cannot move that folder away while it runs: run a copy
/// from the temporary folder instead. Returns Some(exit code) when the copy did the work.
fn from_outside(st: &Store) -> Option<i32> {
    let me = std::env::current_exe().ok()?;
    let me_c = std::fs::canonicalize(&me).ok()?;
    let state_c = std::fs::canonicalize(&st.state).ok()?;
    if !me_c.starts_with(&state_c) { return None; }
    let copy = sys::temp().join(format!("macstyle-uninstall-{}.exe", &sys::guid_n()[..8]));
    let bytes = sys::self_bytes().ok()?;
    std::fs::write(&copy, sys::with_subsystem(&bytes, false)).ok()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = std::process::Command::new(&copy).args(&args).status().ok()?.code().unwrap_or(1);
    let _ = std::fs::remove_file(&copy);
    Some(code)
}

pub fn run(o: Opts) -> i32 {
    let st = Store::user();
    if let Some(c) = from_outside(&st) { return c; }
    if !st.original.exists() { ui::plain("Nothing to undo: macstyle has not been installed for this user."); return 0; }
    let when = text::read(&st.orig("date.txt")).unwrap_or_default().trim().to_string();
    if !o.yes && !ui::ask(&format!("Put Windows back as it was on {when}? [y/N]"), false) { ui::plain("Nothing changed."); return 0; }
    ui::open_log(&st.path(&format!("uninstall-{}.log", sys::now().stamp())));
    let r = all(&st, &o);
    ui::close_log();
    match r {
        Ok(keep) => {
            ui::step("Done");
            ui::plain(&format!("    Sign out and back in once to finish.\n    The saved copy of your old settings stays in {} (delete it when you are happy).", keep.display()));
            0
        }
        Err(e) => { ui::error(&format!("Error: {e}")); 1 }
    }
}

fn all(st: &Store, o: &Opts) -> Res<PathBuf> {
    ui::step("Stopping the dark-mode watcher, the window buttons and the automatic update");
    deploy::stop_background();
    sys::kill("macstyle-update");
    tasks::delete("\\", &deploy::update_task_name());
    ui::ok("stopped");

    ui::step("Icons");
    // Seelen UI stays stopped until its settings and layouts are all back (it writes them when it closes)
    let seelen_root = seelen::root();
    let seelen_on = seelen::while_stopped(|| {
        seelen::set_icon_pack(false)?;
        seelen::restore_look(st)?;
        for (path, backup) in st.saved_files() {
            if !path.starts_with(&seelen_root) { continue; }
            let _ = crate::store::restore_one(&path, backup.as_deref());
        }
        Ok(())
    }).unwrap_or(false);
    ui::ok("dock icon pack switched off; top bar and dock settings as they were");
    if st.path("machine-icons.txt").exists() {
        let me = sys::temp().join(format!("macstyle-admin-{}.exe", &sys::guid_n()[..8]));
        let r = sys::self_bytes().and_then(|b| std::fs::write(&me, sys::with_subsystem(&b, true)).map_err(|e| e.to_string()))
            .and_then(|_| sys::shell_run(&me, "machine-icons --remove", SW_HIDE, Some("runas"), true));
        match r {
            Ok(Some(0)) | Ok(None) => ui::ok("folder, drive and shared shortcut icons back as they were"),
            Ok(Some(c)) => ui::warn(&format!("folder and drive icons: exit code {c}, see {}", sys::programdata().join(r"macstyle\machine-icons.log").display())),
            Err(_) => ui::warn("folder and drive icons stay: administrator was not approved (run the uninstall again to retry)"),
        }
        let _ = std::fs::remove_file(&me);
    }

    ui::step("PowerShell profiles");
    let mut keep_profiles = Vec::new();   // changed by you since the install: not replaced by the old copy
    for p in terminal::profiles() { if terminal::remove_profile_block(st, &p) { keep_profiles.push(p); } }
    ui::ok("the macstyle lines are out (your own lines stay)");
    terminal::restore_old_exec_policy(st);

    ui::step("Files and settings");
    st.restore_files(&keep_profiles);
    // Folders that became read-only for their icon (Windows reads desktop.ini only then)
    let mut ro = text::lines(&st.orig("readonly-folders.txt"));
    ro.dedup();
    for f in ro {
        let p = PathBuf::from(&f);
        if let Some(a) = sys::attrs(&p) { if !p.join("desktop.ini").exists() { let _ = sys::set_attrs(&p, a & !sys::A_READONLY); } }
    }
    if seelen_on { seelen::start(&shell::start_apps().unwrap_or_default()); }   // the dock and top bar as they were before
    let mut paths = st.installed();
    paths.reverse();
    let mut removed = 0;
    for p in &paths {
        let there = if p.starts_with("task:") || reg::is_reg_path(p) { true } else { PathBuf::from(p).exists() };
        if !there { continue; }
        remove_installed(p);
        removed += 1;
    }
    // The old lock screen picture first: setting a picture switches Windows Spotlight off, and the
    // registry, restored next, switches it back on if it was on
    if let Some(lock) = lockscreen::saved(&st.original) {
        match lockscreen::set(&lock) { Ok(()) => ui::ok("lock screen picture as before"), Err(e) => ui::warn(&format!("lock screen picture: {e}")) }
    }
    st.restore_registry();
    if sys::running("PowerToys") {   // rereads its restored settings
        sys::kill("PowerToys");
        std::thread::sleep(std::time::Duration::from_secs(2));
        if let Some(exe) = powertoys::exe() { let _ = sys::start(&exe, ""); }
    }
    sys::icons_changed();
    sys::reload_cursors();   // the cursors as they were
    if let Some(w) = reg::get_string(r"HKCU:\Control Panel\Desktop", "WallPaper") { if !w.is_empty() { sys::set_wallpaper(std::path::Path::new(&w)); } }
    ui::ok(&format!("{removed} added files, folders and settings removed; registry values and files as they were"));

    if !o.keep_apps {
        let ids = st.winget();
        if let (false, Some(w)) = (ids.is_empty(), apps::winget()) {
            ui::step("Apps macstyle installed");
            for id in ids {
                if !o.yes && !ui::ask(&format!("Uninstall {id}? [Y/n]"), true) { continue; }
                match sys::run(&w.to_string_lossy(), &["uninstall", "--id", &id, "-e", "--silent", "--disable-interactivity"]) {
                    Ok((0, _)) => ui::ok(&format!("{id} uninstalled")),
                    Ok((c, _)) => ui::warn(&format!("{id}: winget exit code {c}")),
                    Err(e) => ui::warn(&e),
                }
            }
        }
    }

    ui::close_log();
    let keep = st.state.with_file_name(format!("macstyle-uninstalled-{}", sys::now().stamp()));
    std::fs::rename(&st.state, &keep).map_err(|e| format!("{} could not be moved to {}: {e}", st.state.display(), keep.display()))?;
    Ok(keep)
}

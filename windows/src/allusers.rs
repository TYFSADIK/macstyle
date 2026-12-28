//! macstyle for every account on the computer, now and for people who sign in later. Run once as
//! administrator: copies macstyle to C:\Program Files\macstyle, sets the icons Windows keeps for the
//! whole computer, and registers two tasks: \macstyle\macstyle at every sign-in, as the person
//! signing in (sets macstyle up for them once for each version), and \macstyle\macstyle-update
//! every 5 days (a new version for everyone).
use crate::sys::{self, Ctx, Res};
use crate::{deploy, icons, tasks, text, ui};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;

const FOLDER: &str = "\\macstyle";
const TASK: &str = "macstyle";
const UPDATE_TASK: &str = "macstyle-update";

pub fn app_dir() -> PathBuf { sys::programfiles().join("macstyle") }

pub struct Opts { pub remove: bool, pub purge: bool, pub no_auto_update: bool, pub from_update: bool }

pub fn run(o: Opts) -> i32 {
    if !sys::self_elevated() {
        ui::error("Run it as administrator: right-click Terminal or PowerShell, \"Run as administrator\".");
        return 1;
    }
    match all(&o) { Ok(()) => 0, Err(e) => { ui::error(&format!("Error: {e}")); 1 } }
}

fn all(o: &Opts) -> Res {
    let app = app_dir();
    if o.remove {
        ui::step("Putting every account back");
        if app.exists() {
            text::write(&app.join("remove.txt"), &sys::now().iso()).ctx("remove.txt")?;
            ui::ok("each person gets their own settings back at their next sign-in");
        }
        match icons::machine_remove() { Ok(()) => ui::ok("folder, drive and shared shortcut icons back as they were"), Err(e) => ui::warn(&format!("machine icons: {e}")) }
        tasks::delete(FOLDER, UPDATE_TASK);
        if o.purge {
            tasks::delete(FOLDER, TASK);
            tasks::delete_folder_if_empty(FOLDER);
            if app.exists() { sys::remove(&app).ctx(&app.display().to_string())?; }
            ui::ok("sign-in task and C:\\Program Files\\macstyle removed");
        }
        return Ok(());
    }

    ui::step("Copying macstyle to C:\\Program Files\\macstyle");
    std::fs::create_dir_all(&app).ctx(&app.display().to_string())?;
    sys::clean_aside(&app);
    deploy::write_program(&app)?;
    for f in ["LICENSE", "CREDITS.md"] {
        if let Some(b) = crate::assets::get(f) { let _ = std::fs::write(app.join(f), b); }
    }
    // A new version makes everyone's sign-in task run the install again
    text::write(&app.join("version.txt"), env!("CARGO_PKG_VERSION")).ctx("version.txt")?;
    let _ = std::fs::remove_file(app.join("remove.txt"));
    ui::ok(&app.display().to_string());

    ui::step("Icons for every folder, the C: drive and shared shortcuts");
    match icons::machine_apply() { Ok(n) => ui::ok(&format!("folders, C: drive and {n} shared shortcuts")), Err(e) => ui::warn(&e) }

    ui::step("Sign-in task for every account");
    let agent = app.join("macstyle-agent.exe").display().to_string();
    tasks::register(FOLDER, TASK, &tasks::at_sign_in_xml("macstyle: sets up the macOS look for each person at sign-in", &agent, "logon"), tasks::Who::Users)?;
    ui::ok(&format!("task {FOLDER}\\{TASK}: runs at every sign-in, as that person"));
    if o.no_auto_update {
        tasks::delete(FOLDER, UPDATE_TASK);
        ui::ok("automatic updates off (--no-auto-update)");
    } else {
        let xml = tasks::every_five_days_xml("macstyle: every 5 days, a new macstyle version for everyone (when there is one)", None, &agent, "update --all-users");
        tasks::register(FOLDER, UPDATE_TASK, &xml, tasks::Who::System)?;
        ui::ok(&format!("task {FOLDER}\\{UPDATE_TASK}: a new version every 5 days, for everyone at their next sign-in"));
    }
    if !o.from_update {
        ui::step("Done");
        ui::plain(r"    Everyone who signs in from now on gets macstyle, set up in the background in a minute or two
    (the first time it also installs the apps for them). They see it fully after signing in again.

    Undo for everyone:  macstyle.exe all-users --remove   (then later --remove --purge)
    Each person's log:  %LOCALAPPDATA%\macstyle-allusers.log");
    }
    Ok(())
}

/// The sign-in task, as the person signing in: macstyle once for each version in Program Files
/// (or puts them back after all-users --remove). Nothing for a person who ran uninstall themselves.
pub fn logon() -> i32 {
    let app = app_dir();
    let marker = sys::localappdata().join("macstyle-allusers.txt");   // outside %LOCALAPPDATA%\macstyle: the uninstall moves that folder
    let log = sys::localappdata().join("macstyle-allusers.log");
    let say = |t: &str| {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log) { let _ = writeln!(f, "{}  {t}\r", sys::now().log()); }
    };
    let console = app.join("macstyle.exe");
    let run = |args: &[&str]| -> i32 {
        let out = std::fs::OpenOptions::new().create(true).append(true).open(&log);
        let mut c = std::process::Command::new(&console);
        c.args(args).creation_flags(sys::CREATE_NO_WINDOW);
        if let Ok(f) = out { if let Ok(f2) = f.try_clone() { c.stdout(f).stderr(f2); } }
        c.status().ok().and_then(|s| s.code()).unwrap_or(-1)
    };
    let version = text::read(&app.join("version.txt")).unwrap_or_default().trim().to_string();
    if version.is_empty() { say("error: no version.txt in Program Files\\macstyle"); return 1; }
    let had = text::read(&marker).ok().map(|s| s.lines().next().unwrap_or("").trim().to_string());

    if app.join("remove.txt").exists() {
        if had.is_none() { return 0; }
        say("putting this account back (all-users --remove)");
        let c = run(&["uninstall", "--yes"]);
        say(&format!("uninstall finished with exit code {c}"));
        let _ = std::fs::remove_file(&marker);
        return 0;
    }
    if had.as_deref() != Some(version.as_str()) {
        // Set up before, then removed by this person: leave them alone until there is a new version
        let state = sys::localappdata().join("macstyle");
        if had.is_some() && !state.join("original").exists() {
            let _ = text::write(&marker, &version);
            say("this account ran uninstall: not set up again");
            return 0;
        }
        // On a brand-new account winget can need a few minutes to register
        for _ in 0..30 {
            if crate::apps::winget().is_some() { break; }
            std::thread::sleep(std::time::Duration::from_secs(10));
        }
        say(&format!("setting up macstyle {version}"));
        let c = run(&["install", "--yes", "--no-admin", "--managed"]);
        say(&format!("install finished with exit code {c}"));
        // without winget the apps were skipped: try again next sign-in
        if c == 0 && crate::apps::winget().is_some() { let _ = text::write(&marker, &version); }
        return if c == 0 { 0 } else { 1 };
    }
    // Up to date: the apps macstyle installed for this person are updated every 5 days
    let stamp = sys::localappdata().join(r"macstyle\apps-updated.txt");
    if !stamp.exists() {
        if stamp.parent().map(|p| p.exists()).unwrap_or(false) { let _ = text::write(&stamp, &sys::now().iso()); }
        return 0;
    }
    let days = std::fs::metadata(&stamp).and_then(|m| m.modified()).ok()
        .and_then(|t| t.elapsed().ok()).map(|d| d.as_secs() / 86400).unwrap_or(u64::MAX);
    if days >= 5 {
        say("updating the apps macstyle installed (every 5 days)");
        ui::open_log(&log);
        crate::apps::upgrade(&crate::store::Store::user());
        ui::close_log();
        let _ = text::write(&stamp, &sys::now().iso());
    }
    0
}

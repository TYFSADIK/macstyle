//! macstyle's own files: macstyle.exe (the console program) and macstyle-agent.exe (the same
//! program without a console window, for what runs in the background) in %LOCALAPPDATA%\macstyle\bin,
//! with the names the background parts run under (copies of the agent, so Task Manager shows
//! what each one is). Also its entry in Settings > Apps, and the automatic update every 5 days.
use crate::store::Store;
use crate::sys::{self, Ctx, Res};
use crate::{tasks, ui};
use std::path::{Path, PathBuf};

pub const BACKGROUND: [&str; 3] = ["macstyle-darkswitch", "macstyle-buttons", "macstyle-update"];
const UNINSTALL_KEY: &str = r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\macstyle";

pub fn bin_dir(st: &Store) -> PathBuf { st.path("bin") }
pub fn bin_path(st: &Store, name: &str) -> PathBuf { bin_dir(st).join(name) }

/// A copy (not a hard link: then Windows could list every background part under one name, and
/// they are stopped by name)
fn copy_over(from: &Path, to: &Path) -> Res {
    if to.exists() && std::fs::remove_file(to).is_err() {
        let aside = to.with_extension(format!("old-{}", &sys::guid_n()[..8]));
        std::fs::rename(to, &aside).ctx(&format!("{} is in use", to.display()))?;
    }
    std::fs::copy(from, to).map(|_| ()).ctx(&to.display().to_string())
}

/// Writes the program (console and agent copies) into `dir`
pub fn write_program(dir: &Path) -> Res {
    let me = std::env::current_exe().ctx("this program")?;
    let bytes = sys::self_bytes()?;
    let console = dir.join("macstyle.exe");
    let same = |a: &Path, b: &Path| std::fs::canonicalize(a).ok() == std::fs::canonicalize(b).ok() && b.exists();
    if !same(&me, &console) { sys::replace_file(&console, &sys::with_subsystem(&bytes, false))?; }
    let agent = dir.join("macstyle-agent.exe");
    if !same(&me, &agent) { sys::replace_file(&agent, &sys::with_subsystem(&bytes, true))?; }
    Ok(())
}

pub fn stop_background() {
    for n in ["macstyle-darkswitch", "macstyle-buttons"] { sys::kill(n); }
}

pub fn deploy(st: &Store) -> Res {
    stop_background();
    let dir = bin_dir(st);
    std::fs::create_dir_all(&dir).ctx(&dir.display().to_string())?;
    sys::clean_aside(&dir);
    write_program(&dir)?;
    for n in BACKGROUND { copy_over(&dir.join("macstyle-agent.exe"), &dir.join(format!("{n}.exe")))?; }
    // the old PowerShell watcher's script, if an earlier version left it
    let _ = std::fs::remove_file(dir.join("macstyle-darkswitch.ps1"));
    Ok(())
}

/// Settings > Apps lists macstyle, with Uninstall
pub fn apps_entry(st: &Store) -> Res {
    let exe = bin_path(st, "macstyle.exe");
    let k = UNINSTALL_KEY;
    st.set_str(k, "DisplayName", "macstyle")?;
    st.set_str(k, "DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    st.set_str(k, "Publisher", "macstyle")?;
    st.set_str(k, "DisplayIcon", format!("{},0", exe.display()))?;
    st.set_str(k, "UninstallString", format!("\"{}\" uninstall", exe.display()))?;
    st.set_str(k, "QuietUninstallString", format!("\"{}\" uninstall --yes", exe.display()))?;
    st.set_str(k, "InstallLocation", st.state.display().to_string())?;
    st.set_str(k, "URLInfoAbout", "https://github.com/TYFSADIK/macstyle")?;
    st.set_dword(k, "NoModify", 1)?;
    st.set_dword(k, "NoRepair", 1)?;
    let size = std::fs::metadata(&exe).map(|m| m.len() * 2 / 1024).unwrap_or(0) as u32;
    st.set_dword(k, "EstimatedSize", size)?;
    Ok(())
}

pub fn update_task_name() -> String { format!("macstyle update ({})", sys::user_sid().unwrap_or_else(|| sys::env("USERNAME"))) }

pub fn auto_update(st: &Store, on: bool) -> Res {
    let name = update_task_name();
    if !on {
        if tasks::exists("\\", &name) { tasks::delete("\\", &name); }
        ui::ok("automatic updates off (--no-auto-update)");
        return Ok(());
    }
    let sid = sys::user_sid().ok_or("the account's SID is not available")?;
    let exe = bin_path(st, "macstyle-update.exe");
    let xml = tasks::every_five_days_xml("macstyle: every 5 days, a new macstyle version (when there is one) and updates of the apps it installed", Some(&sid), &exe.display().to_string(), "update");
    tasks::register("\\", &name, &xml, tasks::Who::Me)?;
    st.add_installed(&format!("task:\\{name}"));
    ui::ok("automatic updates every 5 days: macstyle and the apps it installed (Task Scheduler, as you; not at every start)");
    Ok(())
}

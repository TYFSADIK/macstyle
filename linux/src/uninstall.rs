// macstyle uninstall: put the desktop back as it was before the first install. It removes what the
// install put in place, brings back the files and settings it had replaced, and stops the
// background services. The packages it installed stay (they are harmless).
use crate::dconf;
use crate::files;
use crate::paths::{self, NAME};
use crate::sys::{self, Ctx, R};
use crate::{appfollow, features, gnome, shared, ui, vscode};
use std::path::PathBuf;

fn parse(args: &[String]) -> R<()> {
    for a in args {
        match a.as_str() {
            "-y" | "--yes" => ui::set_assume_yes(true),
            "-h" | "--help" => {
                println!("macstyle uninstall [--yes]: put the desktop back as it was before the first macstyle install.");
                std::process::exit(0);
            }
            _ => return Err(format!("unknown option: {a}")),
        }
    }
    Ok(())
}

/// Every path in installed.list, last in first out, with what was there before brought back.
fn files_back() -> R<(u32, u32)> {
    let ps = paths::get();
    let (mut removed, mut restored) = (0, 0);
    let home = format!("{}/", ps.home.display());
    for path in files::installed_list().into_iter().rev() {
        if !path.to_string_lossy().starts_with(&home) {
            continue;
        }
        files::rm_rf(&path)?;
        removed += 1;
        let saved = files::original_of(&path);
        if files::exists(&saved) {
            files::mkdir_p(path.parent().unwrap())?;
            files::copy_a(&saved, &path)?;
            restored += 1;
        }
    }
    for d in [
        ps.config_home.join(NAME).join("zsh/completions"),
        ps.config_home.join(NAME).join("zsh"),
        ps.config_home.join(NAME),
        ps.data_home.join(NAME).join("licenses"),
        ps.data_home.join(NAME).join("zsh-plugins"),
        ps.data_home.join(NAME),
    ] {
        let _ = std::fs::remove_dir(d);
    }
    Ok((removed, restored))
}

fn done_and_logout(kde: bool) {
    let ps = paths::get();
    ui::step("Done");
    ui::say(&format!(
        "    Log out and log back in to finish.\n    The saved copy of your old desktop stays in {}/{NAME}-uninstalled-*\n    (delete it when you are happy). The packages from the install stay installed; they are harmless.",
        ps.state_home.display()
    ));
    if ui::ask("Log out now? [y/N]", false) {
        if kde {
            sys::quiet("gdbus", &["call", "--session", "--dest", "org.kde.Shutdown", "--object-path", "/Shutdown", "--method", "org.kde.Shutdown.logout"]);
        } else {
            sys::quiet("gnome-session-quit", &["--logout"]);
        }
    }
}

fn move_state() -> R<()> {
    let ps = paths::get();
    files::mkdir_p(&ps.state_home)?;
    let dest = ps.state_home.join(format!("{NAME}-uninstalled-{}", sys::now().stamp()));
    std::fs::rename(&ps.state, &dest).ctx(dest.display())
}

fn stop_services(units: &[&str]) {
    let mut args = vec!["--user", "disable", "--now"];
    args.extend_from_slice(units);
    sys::quiet("systemctl", &args);
}

fn gnome() -> R<()> {
    let ps = paths::get();
    if sys::env("DBUS_SESSION_BUS_ADDRESS").is_empty() {
        return Err("run it from a terminal inside your GNOME desktop.".into());
    }
    ui::step("Stopping the background services");
    stop_services(&[
        "macstyle-darkswitch.service",
        "macstyle-appfollow.service",
        "macstyle-appfollow.path",
        "macstyle-update.timer",
        "macstyle-update.service",
    ]);
    ui::ok("stopped");

    ui::step("Apps");
    if let Err(e) = vscode::remove(&ps.state) {
        ui::warn(&format!("VS Code colours: {e}"));
    }
    if let Err(e) = appfollow::undo() {
        ui::warn(&format!("app settings: {e}"));
    }
    let (new, existed) = (ps.state.join("firefox-policies-new"), ps.state.join("firefox-policies-existed"));
    if new.exists() || existed.exists() {
        let path = files::read(&ps.state.join("firefox-policies-path"));
        let path = if path.trim().is_empty() { ps.firefox_policies.clone() } else { PathBuf::from(path.trim()) };
        let saved = ps.original.join("files-root/policies.json");
        if existed.exists() && saved.is_file() {
            sys::shown("sudo", &[std::ffi::OsStr::new("cp"), "--".as_ref(), saved.as_os_str(), path.as_os_str()]);
        } else {
            sys::shown("sudo", &[std::ffi::OsStr::new("rm"), "-f".as_ref(), "--".as_ref(), path.as_os_str()]);
        }
        let _ = std::fs::remove_file(&new);
        let _ = std::fs::remove_file(&existed);
        ui::ok("Firefox setting removed");
    }
    let _ = files::rm_rf(&ps.state_home.join("macstyle-appfollow"));

    shared::terminal_undo()?;

    ui::step("Files");
    crate::install::remove_misplaced()?;
    let (removed, restored) = files_back()?;
    sys::quiet("systemctl", &["--user", "daemon-reload"]);
    sys::quiet("update-desktop-database", &["-q", &ps.apps_dir.to_string_lossy()]);
    ui::ok(&format!("{removed} paths removed, {restored} of them brought back as they were"));

    ui::step("Settings");
    if let Some(orig) = dconf::original_ini() {
        let mut keys: Vec<String> = gnome::DCONF_KEYS.iter().map(|s| s.to_string()).collect();
        let id = files::read(&ps.state.join("ptyxis-profile"));
        if !id.trim().is_empty() {
            keys.extend(gnome::PTYXIS_PROFILE_KEYS.iter().map(|k| format!("/org/gnome/Ptyxis/Profiles/{}/{k}", id.trim())));
        }
        let id = files::read(&ps.state.join("gnome-terminal-profile"));
        if !id.trim().is_empty() {
            keys.extend(gnome::GTERM_PROFILE_KEYS.iter().map(|k| format!("/org/gnome/terminal/legacy/profiles:/:{}/{k}", id.trim())));
        }
        // the extras: only those an install of this version set (an older install did not)
        let extras = files::read(&ps.state.join("extras.list"));
        if !extras.trim().is_empty() {
            keys.extend(features::gnome_dconf_keys());
            for d in features::gnome_dconf_dirs() {
                dconf::reset_dir(&d)?;
            }
        }
        keys.dedup();
        let settings = dconf::Ini::parse(&crate::assets::read_string("settings/extensions.dconf")?);
        dconf::restore(&orig, &settings, &keys)?;
        ui::ok("extension settings, themes, wallpaper, shortcuts and dock favourites as before");
    }
    move_state()?;
    done_and_logout(false);
    Ok(())
}

fn kde() -> R<()> {
    let _ps = paths::get();
    if sys::env("DBUS_SESSION_BUS_ADDRESS").is_empty() {
        return Err("run it from a terminal inside your Plasma desktop.".into());
    }
    ui::step("Stopping the background services");
    stop_services(&[
        "macstyle-kde-darkswitch.path",
        "macstyle-kde-darkswitch.service",
        "macstyle-autodark.service",
        "macstyle-update.timer",
        "macstyle-update.service",
    ]);
    ui::ok("stopped");
    shared::terminal_undo()?;

    ui::step("Panels, theme and files");
    // Plasma holds the panels in memory and writes them out when it quits: stop it first, so the
    // panels file it writes is replaced by yours, then start it again.
    let introspect = || sys::quiet("gdbus", &["introspect", "--session", "--dest", "org.kde.plasmashell", "--object-path", "/PlasmaShell"]);
    let service = sys::quiet("systemctl", &["--user", "is-active", "--quiet", "plasma-plasmashell.service"]);
    if service {
        sys::quiet("systemctl", &["--user", "stop", "plasma-plasmashell.service"]);
    } else if introspect() && !sys::quiet("kquitapp6", &["plasmashell"]) {
        // kquitapp6 is not installed everywhere (Debian): the same request over D-Bus
        sys::quiet(
            "gdbus",
            &["call", "--session", "--dest", "org.kde.plasmashell", "--object-path", "/MainApplication", "--method", "org.qtproject.Qt.QCoreApplication.quit"],
        );
    }
    for _ in 0..20 {
        if !introspect() {
            break;
        }
        sys::sleep_secs(0.5);
    }
    crate::install::remove_misplaced()?;
    let (removed, restored) = files_back()?;
    sys::quiet("systemctl", &["--user", "daemon-reload"]);
    ui::ok(&format!("{removed} paths removed, {restored} of them brought back as they were"));
    if service {
        sys::quiet("systemctl", &["--user", "start", "plasma-plasmashell.service"]);
    } else if std::env::var_os("MACSTYLE_NO_PLASMA_RESTART").is_none() {
        sys::spawn_detached("plasmashell", &[] as &[&str]);
    }
    sys::quiet("gdbus", &["call", "--session", "--dest", "org.kde.KWin", "--object-path", "/KWin", "--method", "org.kde.KWin.reconfigure"]);
    ui::ok("Plasma started again with your panels");
    move_state()?;
    done_and_logout(true);
    Ok(())
}

pub fn run(args: &[String]) -> R<()> {
    parse(args)?;
    let ps = paths::get();
    if sys::euid() == 0 {
        return Err("run macstyle uninstall as your normal user, without sudo.".into());
    }
    if !ps.installed.exists() && !ps.original.join("dconf.ini").exists() {
        return Err("nothing to undo: macstyle install has not run for this user.".into());
    }
    let kde = crate::install::edition_installed().as_deref() == Some("kde");
    ui::say(&format!("{} uninstall{}", ui::bold(NAME), if kde { " (KDE Plasma)" } else { "" }));
    let when = files::read(&ps.original.join("date"));
    let when = if when.trim().is_empty() { "before the first install".to_string() } else { when.trim().to_string() };
    if !ui::assume_yes() && !ui::ask(&format!("Put your desktop back as it was on {when}? [y/N]"), false) {
        ui::say("Nothing changed.");
        return Ok(());
    }
    if kde { self::kde() } else { gnome() }
}

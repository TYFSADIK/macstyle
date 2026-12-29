// macstyle install: the GNOME or KDE Plasma edition, whichever desktop this terminal runs in.
use crate::config::Config;
use crate::files::{self, write_file};
use crate::paths::{self, NAME};
use crate::sys::{self, Ctx, R};
use crate::{assets, distro, features, gnome, kde, shared, ui};
use std::path::PathBuf;
use std::sync::OnceLock;

#[derive(Clone, Debug)]
pub struct Opts {
    pub yes: bool,
    pub packages: bool,
    pub apps: bool,
    pub terminal: bool,
    pub force: bool,
    pub from_update: bool,
}

pub const HELP: &str = "\
macstyle install: a macOS-like GNOME or KDE Plasma desktop (in the desktop this terminal runs in).

  -y, --yes            answer every question with its default (no prompts)
  --no-packages        skip everything that needs sudo (packages, the Firefox setting)
  --no-apps            leave VS Code, Chrome and Firefox alone
  --no-terminal        leave the terminal and zsh alone
  --frosted-icons      frosted-glass app icons, light and dark (made from the MacTahoe icons)
  --normal-icons       the MacTahoe icons as they are (the default)
  --wallpaper NAME     mountain, sub-arctic, coast, waterfall, orionids or nuvole
  --no-shortcuts       no Mac keyboard shortcuts
  --no-touchpad        leave the touchpad settings alone
  --no-auto-dark       no Dark Style at sunset
  --night-shift        warmer screen colours from sunset to sunrise
  --no-inter           keep the interface font
  --no-quiet           keep the click and event sounds
  --dynamic-wallpaper  the wallpaper changes slowly through the day (GNOME)
  --no-auto-update     no automatic update every 5 days
  --force              run on a distribution macstyle is not made for (without packages)

Choices are kept for the next run and for automatic updates; `macstyle config` changes them later.";

static LOG: OnceLock<PathBuf> = OnceLock::new();

pub fn log_path() -> PathBuf {
    LOG.get().cloned().unwrap_or_default()
}

/// Options of the install; the extras' switches go into the config.
pub fn parse(args: &[String], cfg: &mut Config) -> R<Opts> {
    let mut o = Opts { yes: false, packages: true, apps: true, terminal: true, force: false, from_update: false };
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-y" | "--yes" => o.yes = true,
            "--no-packages" => o.packages = false,
            "--no-apps" => o.apps = false,
            "--no-terminal" => o.terminal = false,
            "--force" => o.force = true,
            "--from-update" => {
                o.from_update = true;
                o.yes = true;
                o.packages = false;
            }
            "--frosted-icons" => cfg.icons = "frosted".into(),
            "--normal-icons" => cfg.icons = "normal".into(),
            "--wallpaper" => {
                i += 1;
                let w = args.get(i).ok_or("--wallpaper needs a name")?;
                if !shared::WALLPAPERS.iter().any(|(f, _)| f == w) {
                    return Err(format!("unknown wallpaper {w} (mountain, sub-arctic, coast, waterfall, orionids, nuvole)"));
                }
                cfg.wallpaper = w.clone();
            }
            "--no-shortcuts" => cfg.shortcuts = false,
            "--no-touchpad" => cfg.touchpad = false,
            "--no-auto-dark" => cfg.auto_dark = false,
            "--night-shift" => cfg.night_shift = true,
            "--no-inter" => cfg.inter_font = false,
            "--no-quiet" => cfg.quiet_sounds = false,
            "--dynamic-wallpaper" => cfg.dynamic_wallpaper = true,
            "--no-auto-update" => cfg.auto_update = false,
            "-h" | "--help" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            _ => return Err(format!("unknown option: {a} (see macstyle install --help)")),
        }
        i += 1;
    }
    Ok(o)
}

/// Is an edition of macstyle really installed? (The edition file alone can be left by an install
/// that stopped before it changed anything.)
pub fn edition_installed() -> Option<String> {
    let ps = paths::get();
    let e = files::read(&ps.state.join("edition")).trim().to_string();
    (!e.is_empty() && (ps.installed.exists() || ps.original.is_dir())).then_some(e)
}

/// Until 2026-12 the install put the prompt, its licences and the wallpaper list under the
/// distribution's name instead of macstyle's. Takes those out again; only paths it recorded.
pub fn remove_misplaced() -> R<()> {
    let ps = paths::get();
    let os = distro::os_release().get("NAME").cloned().unwrap_or_default();
    if os.is_empty() || os == NAME || !ps.installed.is_file() {
        return Ok(());
    }
    let (cfg_dir, data_dir) = (ps.config_home.join(&os), ps.data_home.join(&os));
    let list = ps.data_home.join("gnome-background-properties").join(format!("{os}.xml"));
    let mut gone = Vec::new();
    for p in files::installed_list() {
        if p.starts_with(&cfg_dir) || p.starts_with(&data_dir) || p == list {
            files::rm_rf(&p)?;
            gone.push(p);
        }
    }
    if gone.is_empty() {
        return Ok(());
    }
    files::unmark(&gone)?;
    for d in [cfg_dir.join("zsh"), cfg_dir.clone(), data_dir.join("licenses"), data_dir.clone(), ps.data_home.join("gnome-background-properties").join(&os)] {
        let _ = std::fs::remove_dir(&d);
        if os.contains('/')
            && let Some(p) = d.parent()
        {
            let _ = std::fs::remove_dir(p);
        }
    }
    Ok(())
}

/// The shell version's helper programs, replaced by subcommands of this one.
fn remove_shell_helpers() -> R<()> {
    let ps = paths::get();
    for p in [
        ps.bin_dir.join("macstyle-darkswitch"),
        ps.bin_dir.join("macstyle-appfollow"),
        ps.bin_dir.join("macstyle-kde-darkswitch"),
        ps.libexec_dir.join("downloads-stack"),
        ps.libexec_dir.join("macstyle-gterm-colors"),
    ] {
        if files::is_installed(&p) {
            files::rm_rf(&p)?; // stays listed: the uninstall puts back a file that was there first
        }
    }
    let _ = std::fs::remove_dir(&ps.libexec_dir);
    Ok(())
}

/// This program in ~/.local/bin, where the services and launchers start it.
pub fn deploy_program() -> R<()> {
    let dest = paths::program();
    let me = std::env::current_exe().ctx("this program")?;
    let same = std::fs::canonicalize(&me).ok() == std::fs::canonicalize(&dest).ok();
    if !same {
        files::keep_original(&dest)?;
        files::mkdir_p(dest.parent().unwrap())?;
        let tmp = dest.with_file_name(".macstyle.new");
        std::fs::copy(&me, &tmp).ctx(tmp.display())?;
        files::chmod(&tmp, 0o755)?;
        std::fs::rename(&tmp, &dest).ctx(dest.display())?;
    }
    files::mark_installed(&dest)
}

fn unit(name: &str, text: &str) -> R<()> {
    write_file(&paths::get().unit_dir.join(name), text)
}

fn systemd_user() -> bool {
    sys::quiet("systemctl", &["--user", "show-environment"])
}

fn update_units() -> R<()> {
    unit(
        "macstyle-update.service",
        "[Unit]\nDescription=macstyle: look for a new version (at most every 5 days)\nAfter=network-online.target\n\n[Service]\nType=oneshot\nExecStart=%h/.local/bin/macstyle update --auto\nNice=10\n",
    )?;
    // Daily, and once after a start if a day was missed; the program itself waits 5 days between
    // looks (stamp in ~/.local/state/macstyle/update-checked), so it is not every start.
    unit(
        "macstyle-update.timer",
        "[Unit]\nDescription=macstyle: look for a new version every 5 days\n\n[Timer]\nOnCalendar=daily\nPersistent=true\nRandomizedDelaySec=1h\n\n[Install]\nWantedBy=timers.target\n",
    )
}

/// The automatic update on or off.
pub fn auto_update(on: bool) {
    if !systemd_user() {
        return;
    }
    sys::quiet("systemctl", &["--user", "daemon-reload"]);
    if on {
        sys::quiet("systemctl", &["--user", "enable", "--now", "macstyle-update.timer"]);
    } else {
        sys::quiet("systemctl", &["--user", "disable", "--now", "macstyle-update.timer"]);
    }
}

fn gnome_services(o: &Opts, cfg: &Config) -> R<()> {
    ui::step("Dark Style switch, app helper and updates (small background services)");
    unit(
        "macstyle-darkswitch.service",
        "[Unit]\nDescription=macstyle: Dark Style switches themes, icons, top bar and dock (and Auto Dark at sunset)\nPartOf=graphical-session.target\nAfter=graphical-session.target\n\n[Service]\nExecStart=%h/.local/bin/macstyle darkswitch\nRestart=on-failure\n\n[Install]\nWantedBy=graphical-session.target\n",
    )?;
    unit(
        "macstyle-appfollow.service",
        "[Unit]\nDescription=macstyle: Chromium and Electron apps follow the top bar (X11 launcher copies, system title bar)\nAfter=graphical-session.target\n\n[Service]\nType=oneshot\nExecStart=%h/.local/bin/macstyle appfollow --settle 3\n\n[Install]\nWantedBy=graphical-session.target\n",
    )?;
    unit(
        "macstyle-appfollow.path",
        "[Unit]\nDescription=macstyle: run appfollow when an app is installed, updated or removed\n\n[Path]\nPathChanged=/usr/share/applications\nPathChanged=/usr/local/share/applications\nPathChanged=/var/lib/flatpak/exports/share/applications\nPathChanged=%h/.local/share/flatpak/exports/share/applications\nUnit=macstyle-appfollow.service\n\n[Install]\nWantedBy=default.target\n",
    )?;
    update_units()?;
    if !systemd_user() {
        ui::warn("no systemd user session here: the services start at your next login");
        return Ok(());
    }
    sys::quiet("systemctl", &["--user", "daemon-reload"]);
    sys::quiet("systemctl", &["--user", "enable", "macstyle-darkswitch.service"]);
    if o.apps {
        sys::quiet("systemctl", &["--user", "enable", "macstyle-appfollow.service", "macstyle-appfollow.path"]);
        sys::quiet("systemctl", &["--user", "start", "macstyle-appfollow.path"]);
    }
    auto_update(cfg.auto_update);
    sys::quiet("systemctl", &["--user", "restart", "macstyle-darkswitch.service"]);
    ui::ok("Dark Style now switches themes, icons, top bar, dock and window shadows together");
    if cfg.auto_update {
        ui::ok("automatic update: macstyle looks for a new version every 5 days (not at every start)");
    }
    Ok(())
}

fn kde_services(cfg: &Config) -> R<()> {
    ui::step("Konsole follows Dark mode; Auto Dark; updates");
    unit(
        "macstyle-kde-darkswitch.service",
        "[Unit]\nDescription=macstyle: Konsole follows the light or dark global theme\n\n[Service]\nType=oneshot\nExecStart=%h/.local/bin/macstyle kde-darkswitch\n\n[Install]\nWantedBy=default.target\n",
    )?;
    unit(
        "macstyle-kde-darkswitch.path",
        "[Unit]\nDescription=macstyle: run kde-darkswitch when the KDE settings change (light or dark global theme)\n\n[Path]\nPathChanged=%h/.config/kdeglobals\nUnit=macstyle-kde-darkswitch.service\n\n[Install]\nWantedBy=default.target\n",
    )?;
    unit(
        "macstyle-autodark.service",
        "[Unit]\nDescription=macstyle: MacTahoe Dark at sunset, MacTahoe Light at sunrise\nPartOf=graphical-session.target\nAfter=graphical-session.target\n\n[Service]\nExecStart=%h/.local/bin/macstyle kde-autodark\nRestart=on-failure\n\n[Install]\nWantedBy=graphical-session.target\n",
    )?;
    update_units()?;
    if !systemd_user() || !sys::quiet("systemctl", &["--user", "daemon-reload"]) {
        ui::warn("no systemd user session here: Konsole will not switch with Dark mode");
        return Ok(());
    }
    if !sys::quiet("systemctl", &["--user", "enable", "--now", "macstyle-kde-darkswitch.path"]) {
        ui::warn("could not start macstyle-kde-darkswitch.path; Konsole will not switch with Dark mode");
    }
    sys::quiet("systemctl", &["--user", "enable", "macstyle-kde-darkswitch.service"]);
    if cfg.auto_dark {
        sys::quiet("systemctl", &["--user", "enable", "--now", "macstyle-autodark.service"]);
    } else {
        sys::quiet("systemctl", &["--user", "disable", "--now", "macstyle-autodark.service"]);
    }
    auto_update(cfg.auto_update);
    ui::ok("macstyle kde-darkswitch (a small service: switches Konsole's colours with the theme)");
    Ok(())
}

/// The Activity Monitor launcher (the best system monitor this computer has, or macstyle top).
fn activity_monitor_launcher() -> R<()> {
    let p = paths::program();
    write_file(
        &paths::get().apps_dir.join("macstyle-activity-monitor.desktop"),
        &format!(
            "[Desktop Entry]\nType=Application\nName=Activity Monitor\nComment=See what your computer is doing: apps, CPU, memory, disk and network; quit an app that hangs\nIcon=utilities-system-monitor\nExec=\"{}\" activity-monitor\nTerminal=false\nCategories=System;Monitor;\nKeywords=task manager;processes;force quit;cpu;memory;\n",
            p.display()
        ),
    )
}

fn check_root() -> R<()> {
    if sys::euid() == 0 {
        return Err("run macstyle install as your normal user, without sudo. It asks for your password itself when it needs it.".into());
    }
    Ok(())
}

pub fn run(args: &[String]) -> R<()> {
    let mut cfg = Config::load();
    let o = parse(args, &mut cfg)?;
    ui::set_assume_yes(o.yes);
    check_root()?;
    let ps = paths::get();
    files::mkdir_p(&ps.state)?;
    let kde_session = sys::env("XDG_CURRENT_DESKTOP").contains("KDE");
    let installed = edition_installed();
    let edition = if o.from_update {
        installed.clone().unwrap_or_else(|| if kde_session { "kde".into() } else { "gnome".into() })
    } else if kde_session {
        "kde".into()
    } else {
        "gnome".into()
    };
    if let Some(e) = &installed
        && *e != edition
    {
        return Err(format!(
            "the {} edition of macstyle is installed for this account: run macstyle uninstall first.",
            if e == "kde" { "KDE" } else { "GNOME" }
        ));
    }
    let log = ps.state.join(format!("install-{}.log", sys::now().stamp()));
    let _ = LOG.set(log.clone());
    ui::open_log(&log);
    let d = distro::detect();
    let mut packages = o.packages;
    if d.family.is_none() {
        if !o.force {
            return Err(format!("made for {}. Found: {}. Use --force to try anyway.", distro::SUPPORTED, d.name));
        }
        ui::warn(&format!("{} is not one macstyle knows; going on because of --force, without packages", d.name));
        packages = false;
    }
    let repo = assets::repo();
    if edition == "kde" {
        ui::say(&format!("{}: a macOS-like KDE Plasma desktop for {} (version {})", ui::bold(NAME), d.name, env!("CARGO_PKG_VERSION")));
        let mut k = kde::Kde { opts: &o, cfg: &mut cfg, distro: &d, repo, packages_on: packages };
        k.preflight()?;
        remove_misplaced()?;
        k.packages()?;
        k.backup()?;
        remove_shell_helpers()?;
        deploy_program()?;
        k.themes()?;
        shared::frosted_icons(k.cfg.frosted())?;
        k.widgets()?;
        k.wallpapers()?;
        k.look()?;
        k.layout()?;
        kde_services(k.cfg)?;
        k.terminal()?;
        activity_monitor_launcher()?;
        features::apply_kde(k.cfg, kde::LAF_LIGHT, kde::LAF_DARK)?;
        k.cfg.save()?;
        k.finish();
    } else {
        ui::say(&format!("{}: a macOS-like GNOME desktop for {} (version {})", ui::bold(NAME), d.name, env!("CARGO_PKG_VERSION")));
        let mut g = gnome::Gnome { opts: &o, cfg: &mut cfg, distro: &d, repo, major: 0, set: None, packages_on: packages };
        g.preflight()?;
        // after the checks: a run they stop leaves nothing behind
        std::fs::write(ps.state.join("edition"), "gnome\n").ctx("edition")?;
        remove_misplaced()?;
        g.packages()?; // first: dconf itself may be one of them
        g.backup()?;
        remove_shell_helpers()?;
        deploy_program()?;
        g.extensions()?;
        g.themes()?;
        shared::frosted_icons(g.cfg.frosted())?;
        g.wallpapers()?;
        g.settings()?;
        gnome_services(&o, g.cfg)?;
        g.apps()?;
        g.terminal()?;
        activity_monitor_launcher()?;
        features::apply_gnome(g.cfg)?;
        g.cfg.save()?;
        g.finish();
    }
    std::fs::write(ps.state.join("version"), format!("{}\n", env!("CARGO_PKG_VERSION"))).ctx("version")?;
    ui::close_log();
    Ok(())
}

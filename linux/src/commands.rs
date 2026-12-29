// The everyday commands: config, dark, wallpaper, shortcuts, activity-monitor, doctor.
use crate::config::{Config, SWITCHES};
use crate::dconf::{self, gget, gset};
use crate::files;
use crate::paths;
use crate::sys::{self, R};
use crate::{features, install, kde, kdedark, shared, sun, ui};

fn edition() -> R<String> {
    install::edition_installed().ok_or_else(|| "macstyle is not installed for this account: run macstyle install first.".into())
}

fn onoff(s: &str) -> R<bool> {
    match s {
        "on" | "yes" | "true" | "1" => Ok(true),
        "off" | "no" | "false" | "0" => Ok(false),
        _ => Err(format!("{s}: use on or off")),
    }
}

/// Set the extras again as the config says, for this edition.
fn reapply(cfg: &Config, ed: &str) -> R<()> {
    if ed == "kde" {
        features::apply_kde(cfg, kde::LAF_LIGHT, kde::LAF_DARK)?;
        let svc = "macstyle-autodark.service";
        sys::quiet("systemctl", &["--user", if cfg.auto_dark { "enable" } else { "disable" }, "--now", svc]);
    } else {
        features::apply_gnome(cfg)?;
    }
    install::auto_update(cfg.auto_update);
    Ok(())
}

/// A KDE extra switched off: its keys as they were before the first install.
fn kde_off(name: &str) -> R<()> {
    let ps = paths::get();
    let restore = |file: &str, group: &str, keys: &[&str]| -> R<()> {
        let saved = files::original_of(&ps.config_home.join(file));
        for k in keys {
            let old =
                if saved.is_file() { sys::out("kreadconfig6", &["--file", &saved.to_string_lossy(), "--group", group, "--key", k]) } else { String::new() };
            if old.is_empty() {
                sys::quiet("kwriteconfig6", &["--file", file, "--group", group, "--key", k, "--delete"]);
            } else {
                kde::kwrite(file, group, k, &old)?;
            }
        }
        Ok(())
    };
    match name {
        "shortcuts" => features::kde_restore_file("kglobalshortcutsrc"),
        "touchpad" => features::kde_restore_file("kcminputrc"),
        "inter-font" => {
            restore("kdeglobals", "General", &["font", "menuFont", "toolBarFont"])?;
            restore("kdeglobals", "WM", &["activeFont"])
        }
        "night-shift" => restore("kwinrc", "NightColor", &["Active", "Mode", "LatitudeFixed", "LongitudeFixed", "NightTemperature"]),
        "center-windows" => restore("kwinrc", "Windows", &["Placement"]),
        _ => Ok(()),
    }
}

fn show(cfg: &Config) {
    ui::say(&format!("{} settings (macstyle config NAME VALUE changes one)\n", ui::bold("macstyle")));
    for (k, what) in SWITCHES {
        let on = cfg.switch(k).unwrap_or(false);
        ui::say(&format!("  {:<18} {:<4} {what}", k, if on { "on" } else { "off" }));
    }
    ui::say(&format!("  {:<18} {:<8} normal or frosted", "icons", cfg.icons));
    ui::say(&format!("  {:<18} {:<8} {}", "wallpaper", cfg.wallpaper, shared::WALLPAPERS.iter().map(|(f, _)| *f).collect::<Vec<_>>().join(", ")));
    ui::say(&format!(
        "  {:<18} {:<8} blue, teal, green, yellow, orange, red, pink, purple, slate (GNOME 47+)",
        "accent",
        cfg.accent.as_deref().unwrap_or("default")
    ));
    ui::say(&format!("  {:<18} {:<8} icon size in pixels (GNOME)", "dock-size", cfg.dock_size.map(|n| n.to_string()).unwrap_or_else(|| "default".into())));
    ui::say(&format!("  {:<18} {:<8} bottom, left or right (GNOME)", "dock-position", cfg.dock_position.as_deref().unwrap_or("default")));
}

pub fn config(args: &[String]) -> R<()> {
    let mut cfg = Config::load();
    let Some(name) = args.first() else {
        show(&cfg);
        return Ok(());
    };
    let ed = edition()?;
    let value = args.get(1).map(String::as_str).ok_or_else(|| format!("macstyle config {name} needs a value"))?;
    match name.as_str() {
        "icons" => {
            if value != "normal" && value != "frosted" {
                return Err("icons: normal or frosted".into());
            }
            cfg.icons = value.into();
            cfg.save()?;
            ui::info("setting macstyle up again with the new icons...");
            return install::run(&["--from-update".into()]);
        }
        "wallpaper" => return wallpaper(&[value.to_string()]),
        "accent" => cfg.accent = if value == "default" { None } else { Some(value.to_string()) },
        "dock-size" => cfg.dock_size = if value == "default" { None } else { Some(value.parse().map_err(|_| "dock-size: a number of pixels, or default")?) },
        "dock-position" => {
            if !["bottom", "left", "right", "default"].contains(&value) {
                return Err("dock-position: bottom, left, right or default".into());
            }
            cfg.dock_position = if value == "default" { None } else { Some(value.to_string()) };
        }
        n => {
            let on = onoff(value)?;
            if !cfg.set_switch(n, on) {
                return Err(format!("unknown setting {n} (macstyle config lists them)"));
            }
            if ed == "kde" && !on {
                kde_off(n)?;
            }
        }
    }
    cfg.save()?;
    reapply(&cfg, &ed)?;
    ui::ok(&format!("{name}: {value}"));
    Ok(())
}

fn gnome_dark(on: bool) -> R<()> {
    gset("org.gnome.desktop.interface", "color-scheme", if on { "prefer-dark" } else { "default" })
}

fn is_dark(ed: &str) -> bool {
    if ed == "kde" { kde::is_dark_scheme() } else { crate::darkswitch::is_dark() }
}

fn set_dark(ed: &str, on: bool) -> R<()> {
    if ed == "kde" {
        kde::apply_lookandfeel(if on { kde::LAF_DARK } else { kde::LAF_LIGHT })?;
        kdedark::switch();
        Ok(())
    } else {
        gnome_dark(on)
    }
}

pub fn dark(args: &[String]) -> R<()> {
    let ed = edition()?;
    let mut cfg = Config::load();
    let place = sun::place();
    match args.first().map(String::as_str) {
        None | Some("status") => {
            let (rise, set) = sun::today(place);
            ui::say(&format!(
                "Dark mode is {}. Auto Dark is {}: sunrise {}, sunset {} ({}).",
                if is_dark(&ed) { "on" } else { "off" },
                if cfg.auto_dark { "on" } else { "off" },
                sun::hhmm(rise),
                sun::hhmm(set),
                sun::zone_name().unwrap_or_else(|| "time zone unknown".into())
            ));
        }
        Some("on") => set_dark(&ed, true)?,
        Some("off") => set_dark(&ed, false)?,
        Some("toggle") => set_dark(&ed, !is_dark(&ed))?,
        Some("auto") => {
            cfg.auto_dark = true;
            cfg.save()?;
            // as on a Mac: Auto applies the time of day now
            set_dark(&ed, sun::is_night(place))?;
            std::fs::write(paths::get().state.join("auto-dark-period"), sun::period(place) + "\n").map_err(|e| e.to_string())?;
            if ed == "kde" {
                sys::quiet("systemctl", &["--user", "enable", "--now", "macstyle-autodark.service"]);
            }
            ui::ok("Auto Dark on: dark at sunset, light at sunrise");
        }
        Some("manual") => {
            cfg.auto_dark = false;
            cfg.save()?;
            if ed == "kde" {
                sys::quiet("systemctl", &["--user", "disable", "--now", "macstyle-autodark.service"]);
            }
            ui::ok("Auto Dark off: dark mode changes only when you switch it");
        }
        Some(o) => return Err(format!("macstyle dark {o}: use on, off, toggle, auto, manual or status")),
    }
    Ok(())
}

pub fn wallpaper(args: &[String]) -> R<()> {
    let ed = edition()?;
    let mut cfg = Config::load();
    let Some(name) = args.first() else {
        for (f, t) in shared::WALLPAPERS {
            ui::say(&format!("  {} {f:<11} {t}", if *f == cfg.wallpaper { "*" } else { " " }));
        }
        ui::say("  macstyle wallpaper NAME (or next) picks one; each has a day and a night picture");
        return Ok(());
    };
    let pick = if name == "next" {
        let i = shared::WALLPAPERS.iter().position(|(f, _)| *f == cfg.wallpaper).unwrap_or(0);
        shared::WALLPAPERS[(i + 1) % shared::WALLPAPERS.len()].0.to_string()
    } else if shared::WALLPAPERS.iter().any(|(f, _)| f == name) {
        name.clone()
    } else {
        return Err(format!("unknown wallpaper {name}"));
    };
    cfg.wallpaper = pick.clone();
    cfg.save()?;
    if ed == "kde" {
        let dir = paths::get().data_home.join(format!("wallpapers/macstyle-{pick}"));
        let js = format!(
            "desktops().forEach(function (d) {{ d.wallpaperPlugin = 'org.kde.image'; d.currentConfigGroup = ['Wallpaper', 'org.kde.image', 'General']; d.writeConfig('Image', 'file://{}/'); d.reloadConfig(); }});",
            dir.display()
        );
        kde::plasma_script(&js)?;
    } else if cfg.dynamic_wallpaper {
        features::gnome_dynamic_wallpaper(&cfg, sun::place())?;
    } else {
        features::gnome_wallpaper_pair(&pick)?;
    }
    ui::ok(&format!("wallpaper: {pick}"));
    Ok(())
}

pub fn shortcuts() -> R<()> {
    let kde = install::edition_installed().as_deref() == Some("kde");
    let m = if kde { "Meta" } else { "Super" };
    ui::say(&format!("Mac shortcuts of macstyle ({m} is the key where Cmd is on a Mac):\n"));
    let rows: Vec<(String, &str)> = vec![
        (format!("{m}+Space"), "search apps, files and settings (Spotlight)"),
        (format!("{m}+Q, {m}+W"), "close the window (Quit)"),
        (format!("{m}+H"), "minimize the window (Hide)"),
        (format!("Ctrl+{m}+F"), "full screen"),
        (format!("Ctrl+{m}+Q"), "lock the screen"),
        (format!("Shift+{m}+3"), "screenshot of the whole screen"),
        (format!("Shift+{m}+4, Shift+{m}+5"), "screenshot of a part, or the screenshot tool"),
        (format!("{m}+Tab"), "switch apps"),
        (format!("{m}+`"), "switch windows of the same app"),
        (format!("{m}+,"), "Settings"),
        ("Ctrl+Shift+Esc".into(), "Activity Monitor"),
        (format!("{m}+Alt+Esc"), "Force Quit (Activity Monitor)"),
        (format!("Ctrl+{m}+Space"), "next keyboard layout"),
    ];
    for (k, what) in rows {
        ui::say(&format!("  {k:<28} {what}"));
    }
    if !Config::load().shortcuts {
        ui::say("\n  They are off now: macstyle config shortcuts on");
    }
    Ok(())
}

/// Activity Monitor: the best system monitor on this computer, or macstyle top in a terminal.
pub fn activity_monitor() -> R<()> {
    for (prog, args) in [("missioncenter", vec![]), ("resources", vec![]), ("gnome-system-monitor", vec![]), ("plasma-systemmonitor", vec![])] {
        if sys::have(prog) {
            let e = sys::exec(prog, &args as &[&str]);
            return Err(format!("{prog}: {e}"));
        }
    }
    for app in ["io.missioncenter.MissionCenter", "net.nokyan.Resources"] {
        if sys::have("flatpak") && sys::quiet("flatpak", &["info", app]) {
            let e = sys::exec("flatpak", &["run", app]);
            return Err(format!("flatpak: {e}"));
        }
    }
    let me = paths::program().display().to_string();
    for (term, pre) in [("ptyxis", vec!["--"]), ("gnome-terminal", vec!["--"]), ("konsole", vec!["-e"]), ("kgx", vec!["--"]), ("xterm", vec!["-e"])] {
        if sys::have(term) {
            let mut a: Vec<String> = pre.iter().map(|s| s.to_string()).collect();
            a.extend([me.clone(), "top".into()]);
            let e = sys::exec(term, &a);
            return Err(format!("{term}: {e}"));
        }
    }
    crate::top::run(&[])
}

// --- doctor ----------------------------------------------------------------------------------------

struct Doc {
    bad: Vec<String>,
}

impl Doc {
    fn check(&mut self, ok: bool, what: &str, hint: &str) {
        if ok {
            ui::ok(what);
        } else {
            ui::warn(&format!("{what}: {hint}"));
            self.bad.push(what.to_string());
        }
    }
}

fn unit_enabled(u: &str) -> bool {
    sys::out("systemctl", &["--user", "is-enabled", u]) == "enabled"
}

fn unit_active(u: &str) -> bool {
    sys::out("systemctl", &["--user", "is-active", u]) == "active"
}

fn shell_state(uuid: &str) -> Option<u32> {
    let out = sys::out(
        "gdbus",
        &[
            "call",
            "--session",
            "--dest",
            "org.gnome.Shell",
            "--object-path",
            "/org/gnome/Shell",
            "--method",
            "org.gnome.Shell.Extensions.GetExtensionInfo",
            uuid,
        ],
    );
    let i = out.find("'state': <")? + 10;
    let num: String = out[i..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    num.parse::<f64>().ok().map(|f| f as u32)
}

fn doctor_gnome(d: &mut Doc, cfg: &Config) {
    let ps = paths::get();
    let major = crate::gnome::shell_version().map(|v| v.0.to_string()).unwrap_or_default();
    let list: Vec<String> = files::read(&ps.state.join("extensions.list")).lines().filter(|l| !l.is_empty()).map(String::from).collect();
    let enabled = dconf::parse_strv(&gget("org.gnome.shell", "enabled-extensions"));
    let missing: Vec<&String> = list.iter().filter(|u| !ps.ext_dir.join(u).join("metadata.json").is_file()).collect();
    d.check(missing.is_empty() && !list.is_empty(), &format!("{} extensions in place", list.len()), &format!("missing: {missing:?}"));
    let wrong: Vec<&String> = list.iter().filter(|u| !crate::extensions::declares_gnome(&ps.ext_dir.join(u), &major)).collect();
    d.check(
        wrong.is_empty(),
        &format!("every extension is made for GNOME {major}"),
        &format!("not for this version: {wrong:?} (GNOME was updated? macstyle doctor --fix)"),
    );
    let off: Vec<&String> = list.iter().filter(|u| !enabled.contains(u)).collect();
    d.check(off.is_empty(), "extensions switched on", &format!("off: {off:?}"));
    let shell_up = sys::quiet("gdbus", &["introspect", "--session", "--dest", "org.gnome.Shell", "--object-path", "/org/gnome/Shell"]);
    if shell_up {
        let failing: Vec<String> = list
            .iter()
            .filter(|u| enabled.contains(u))
            .filter_map(|u| match shell_state(u) {
                Some(1) | Some(6) => None,
                Some(s) => Some(format!("{u} (state {s})")),
                None => Some(format!("{u} (not loaded: log out and back in)")),
            })
            .collect();
        d.check(failing.is_empty(), "GNOME Shell runs every extension", &failing.join(", "));
    }
    let dark = crate::darkswitch::is_dark();
    let want_gtk = if dark { "'WhiteSur-Dark'" } else { "'WhiteSur-Light-soft'" };
    d.check(gget("org.gnome.desktop.interface", "gtk-theme") == want_gtk, "GTK theme follows Dark Style", "the dark switch service is not running");
    for t in ["WhiteSur-Light", "WhiteSur-Dark", "WhiteSur-Light-soft"] {
        d.check(ps.themes_dir.join(t).join("index.theme").is_file(), &format!("theme {t}"), "missing");
    }
    let icons = if cfg.frosted() { ["MacTahoe-Frosted-Light", "MacTahoe-Frosted-Dark"] } else { ["MacTahoe-light", "MacTahoe-dark"] };
    for t in icons {
        d.check(ps.icons_dir.join(t).join("index.theme").is_file(), &format!("icons {t}"), "missing");
    }
    d.check(gget("org.gnome.desktop.wm.preferences", "button-layout").starts_with("'close,minimize,maximize:"), "window buttons on the left", "changed");
    let uri = gget("org.gnome.desktop.background", "picture-uri");
    let file = uri.trim_matches('\'').trim_start_matches("file://").to_string();
    d.check(std::path::Path::new(&file).is_file(), "wallpaper", &format!("{file} is missing"));
    if sys::quiet("systemctl", &["--user", "show-environment"]) {
        d.check(unit_active("macstyle-darkswitch.service"), "Dark Style service running", "systemctl --user restart macstyle-darkswitch");
        d.check(!cfg.auto_update || unit_enabled("macstyle-update.timer"), "automatic update every 5 days", "the timer is off");
    }
    if cfg.shortcuts {
        d.check(gget("org.gnome.desktop.wm.keybindings", "close").contains("<Super>q"), "Mac shortcuts", "not set");
    }
}

fn doctor_kde(d: &mut Doc, cfg: &Config) {
    let ps = paths::get();
    let laf = kde::kread("kdeglobals", "KDE", "LookAndFeelPackage");
    d.check(laf.contains("MacTahoe"), "MacTahoe global theme", &format!("now {laf}"));
    for p in ["org.51n7.kMenu", "com.github.antroids.application-title-bar", "org.kde.mac-tahoe-liquid-kde.launcher"] {
        d.check(ps.data_home.join("plasma/plasmoids").join(p).is_dir(), &format!("widget {p}"), "missing");
    }
    for m in ["light", "dark"] {
        d.check(ps.data_home.join(format!("konsole/macstyle-{m}.profile")).is_file(), &format!("Konsole profile {m}"), "missing");
    }
    d.check(kde::kread("kwinrc", "org.kde.kdecoration2", "ButtonsOnLeft") == "XIA", "window buttons on the left", "changed");
    if sys::quiet("systemctl", &["--user", "show-environment"]) {
        d.check(unit_enabled("macstyle-kde-darkswitch.path"), "Konsole follows Dark mode", "the service is off");
        d.check(!cfg.auto_dark || unit_active("macstyle-autodark.service"), "Auto Dark service", "not running");
        d.check(!cfg.auto_update || unit_enabled("macstyle-update.timer"), "automatic update every 5 days", "the timer is off");
    }
}

pub fn doctor(args: &[String]) -> R<()> {
    let ed = edition()?;
    let cfg = Config::load();
    let ps = paths::get();
    let fix = args.iter().any(|a| a == "--fix");
    ui::step(&format!("macstyle {} ({} edition)", env!("CARGO_PKG_VERSION"), if ed == "kde" { "KDE Plasma" } else { "GNOME" }));
    let mut d = Doc { bad: vec![] };
    let prog = paths::program();
    d.check(sys::is_exec(&prog), "the macstyle program in ~/.local/bin", "missing");
    let v = sys::out(&prog.to_string_lossy(), &["version"]);
    d.check(v.contains(env!("CARGO_PKG_VERSION")), "it is this version", &format!("it says {v}"));
    if ed == "kde" {
        doctor_kde(&mut d, &cfg)
    } else {
        doctor_gnome(&mut d, &cfg)
    }
    let z = ps.home.join(".zshrc");
    if files::is_installed(&ps.config_home.join("macstyle/zsh/macstyle.zsh")) {
        d.check(files::read(&z).contains(crate::zshrc::MARK), "terminal prompt in ~/.zshrc", "the macstyle lines are gone");
        d.check(ps.data_home.join("fonts/JetBrainsMonoNerdFont/JetBrainsMonoNerdFont-Regular.ttf").is_file(), "terminal font", "missing");
    }
    if d.bad.is_empty() {
        ui::step("Everything is in order");
        return Ok(());
    }
    ui::step(&format!("{} thing(s) to look at", d.bad.len()));
    if fix {
        ui::info("setting macstyle up again (your choices stay)...");
        install::run(&["--from-update".into()])?;
        if sys::quiet("systemctl", &["--user", "show-environment"]) {
            for u in ["macstyle-darkswitch.service", "macstyle-autodark.service"] {
                if unit_enabled(u) {
                    sys::quiet("systemctl", &["--user", "restart", u]);
                }
            }
        }
        ui::ok("done; log out and back in if extensions or panels were involved");
    } else {
        ui::info("macstyle doctor --fix sets it up again with your choices");
    }
    Ok(())
}

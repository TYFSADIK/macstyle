// The extras of macstyle 2.1, each one on or off (`macstyle config`), each one undone exactly:
// GNOME keys go back to the values of the first install's settings copy, KDE files are saved whole
// before the first change. Mac shortcuts, a Mac-like touchpad, Inter and quiet sounds, Night Shift
// at the sun's times, centred windows, the weekday in the clock, the accent colour, the dock, and
// the dynamic wallpaper.
use crate::config::Config;
use crate::dconf::{self, gget};
use crate::files;
use crate::paths;
use crate::sys::{self, R};
use crate::{archive, kde, net, sun, ui};
use std::path::Path;

const INTER_URL: &str = "https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip";
const INTER_SHA256: &str = "9883fdd4a49d4fb66bd8177ba6625ef9a64aa45899767dde3d36aa425756b11e";

const MEDIA: &str = "/org/gnome/settings-daemon/plugins/media-keys";
const COLOR: &str = "/org/gnome/settings-daemon/plugins/color";

/// Custom shortcuts macstyle adds: (folder name, title, command, key).
fn custom_shortcuts() -> Vec<(&'static str, &'static str, String, &'static str)> {
    let prog = paths::program().display().to_string();
    vec![
        ("macstyle-activity-monitor", "Activity Monitor", format!("{prog} activity-monitor"), "<Control><Shift>Escape"),
        ("macstyle-force-quit", "Force Quit", format!("{prog} activity-monitor"), "<Super><Alt>Escape"),
        ("macstyle-settings", "Settings", "gnome-control-center".into(), "<Super>comma"),
    ]
}

/// (schema, key, value, dconf path): what each GNOME switch sets.
fn gnome_keys(name: &str) -> Vec<(&'static str, &'static str, String)> {
    let v = |s: &str| s.to_string();
    match name {
        "shortcuts" => vec![
            ("org.gnome.desktop.wm.keybindings", "close", v("['<Super>q', '<Super>w', '<Alt>F4']")),
            ("org.gnome.desktop.wm.keybindings", "minimize", v("['<Super>h', '<Super>m']")),
            ("org.gnome.desktop.wm.keybindings", "toggle-fullscreen", v("['<Control><Super>f']")),
            ("org.gnome.desktop.wm.keybindings", "switch-input-source", v("['<Control><Super>space', 'XF86Keyboard']")),
            ("org.gnome.desktop.wm.keybindings", "switch-input-source-backward", v("['<Shift><Control><Super>space', '<Shift>XF86Keyboard']")),
            ("org.gnome.shell.keybindings", "toggle-overview", v("['<Super>space', '<Super>s']")),
            ("org.gnome.shell.keybindings", "toggle-message-tray", v("['<Super>v']")),
            ("org.gnome.shell.keybindings", "screenshot", v("['<Shift><Super>3', '<Shift>Print']")),
            ("org.gnome.shell.keybindings", "show-screenshot-ui", v("['<Shift><Super>4', '<Shift><Super>5', 'Print']")),
            ("org.gnome.settings-daemon.plugins.media-keys", "screensaver", v("['<Control><Super>q', '<Super>l']")),
        ],
        "touchpad" => vec![
            ("org.gnome.desktop.peripherals.touchpad", "tap-to-click", v("true")),
            ("org.gnome.desktop.peripherals.touchpad", "natural-scroll", v("true")),
            ("org.gnome.desktop.peripherals.touchpad", "two-finger-scrolling-enabled", v("true")),
            ("org.gnome.desktop.peripherals.touchpad", "click-method", v("'fingers'")),
            ("org.gnome.desktop.peripherals.touchpad", "speed", v("0.25")),
        ],
        "quiet-sounds" => vec![("org.gnome.desktop.sound", "event-sounds", v("false")), ("org.gnome.desktop.sound", "input-feedback-sounds", v("false"))],
        "center-windows" => vec![("org.gnome.mutter", "center-new-windows", v("true"))],
        "clock-weekday" => vec![("org.gnome.desktop.interface", "clock-show-weekday", v("true"))],
        _ => vec![],
    }
}

fn dconf_path(schema: &str, key: &str) -> String {
    format!("/{}/{key}", schema.replace('.', "/"))
}

/// Every dconf key the extras can change (the uninstall puts each one back).
pub fn gnome_dconf_keys() -> Vec<String> {
    let mut keys = Vec::new();
    for name in ["shortcuts", "touchpad", "quiet-sounds", "center-windows", "clock-weekday"] {
        for (s, k, _) in gnome_keys(name) {
            keys.push(dconf_path(s, k));
        }
    }
    keys.push(format!("{MEDIA}/custom-keybindings"));
    for k in ["night-light-enabled", "night-light-schedule-automatic", "night-light-schedule-from", "night-light-schedule-to", "night-light-temperature"] {
        keys.push(format!("{COLOR}/{k}"));
    }
    keys.push("/org/gnome/desktop/interface/accent-color".into());
    keys.push("/org/gnome/desktop/interface/enable-hot-corners".into());
    keys.push("/org/gnome/desktop/sound/event-sounds".into());
    keys.dedup();
    keys
}

/// Folders to reset completely on undo.
pub fn gnome_dconf_dirs() -> Vec<String> {
    custom_shortcuts().iter().map(|(n, ..)| format!("{MEDIA}/custom-keybindings/{n}/")).collect()
}

pub fn has_font_family(family: &str) -> bool {
    sys::out("fc-list", &[":", "family"]).lines().any(|l| l.split(',').any(|f| f.trim() == family))
}

fn restore(keys: &[String]) -> R<()> {
    match dconf::original_ini() {
        Some(orig) => dconf::restore_keys(&orig, keys),
        None => keys.iter().try_for_each(|k| dconf::reset(k)),
    }
}

fn set_keys(name: &str, on: bool) -> R<u32> {
    let mut n = 0;
    let list = gnome_keys(name);
    if on {
        for (s, k, v) in &list {
            if dconf::has_key(s, k) {
                dconf::write(&dconf_path(s, k), v)?;
                n += 1;
            }
        }
    } else {
        restore(&list.iter().map(|(s, k, _)| dconf_path(s, k)).collect::<Vec<_>>())?;
    }
    Ok(n)
}

fn gnome_shortcuts(on: bool) -> R<()> {
    let n = set_keys("shortcuts", on)?;
    let list_key = format!("{MEDIA}/custom-keybindings");
    let mine: Vec<String> = custom_shortcuts().iter().map(|(n, ..)| format!("{list_key}/{n}/")).collect();
    let mut list = dconf::parse_strv(&dconf::read(&list_key));
    if on {
        for (name, title, command, key) in custom_shortcuts() {
            let dir = format!("{list_key}/{name}");
            dconf::write(&format!("{dir}/name"), &dconf::quote(title))?;
            dconf::write(&format!("{dir}/command"), &dconf::quote(&command))?;
            dconf::write(&format!("{dir}/binding"), &dconf::quote(key))?;
        }
        for m in &mine {
            if !list.contains(m) {
                list.push(m.clone());
            }
        }
        dconf::write(&list_key, &dconf::format_strv(&list))?;
        ui::ok(&format!("Mac shortcuts: {n} of GNOME's own, and Activity Monitor, Force Quit and Settings"));
    } else {
        list.retain(|p| !mine.contains(p));
        if list.is_empty() {
            dconf::reset(&list_key)?;
        } else {
            dconf::write(&list_key, &dconf::format_strv(&list))?;
        }
        for d in gnome_dconf_dirs() {
            dconf::reset_dir(&d)?;
        }
    }
    Ok(())
}

/// Inter, for this account only, from its project (checked against its checksum).
pub fn install_inter() -> R<bool> {
    let dir = paths::get().data_home.join("fonts/Inter");
    if dir.join("InterVariable.ttf").is_file() || has_font_family("Inter Variable") || has_font_family("Inter") {
        return Ok(true);
    }
    ui::info("downloading the Inter font (about 30 MB)...");
    let data = match net::get(INTER_URL) {
        Ok(d) => d,
        Err(e) => {
            ui::warn(&format!("could not download Inter ({e}); the font stays as it is"));
            return Ok(false);
        }
    };
    if sys::sha256(&data) != INTER_SHA256 {
        ui::warn("the Inter download does not match its checksum; the font stays as it is");
        return Ok(false);
    }
    let tmp = sys::temp_dir("inter")?;
    let out = tmp.join("Inter");
    files::mkdir_p(&out)?;
    for f in ["InterVariable.ttf", "InterVariable-Italic.ttf", "LICENSE.txt"] {
        let bytes = archive::zip_member(&data, f).ok_or_else(|| format!("the Inter download has no {f}"))?;
        std::fs::write(out.join(f), bytes).map_err(|e| e.to_string())?;
    }
    files::put(&out, &dir)?;
    let _ = files::rm_rf(&tmp);
    sys::quiet("fc-cache", &["-f", &paths::get().data_home.join("fonts").to_string_lossy()]);
    Ok(true)
}

fn inter_family() -> &'static str {
    if has_font_family("Inter Variable") { "Inter Variable" } else { "Inter" }
}

/// Night Shift at today's sunset and sunrise (the dark switch service moves the times along).
pub fn gnome_night_times(place: sun::Place) -> R<()> {
    let (rise, set) = sun::today(place);
    dconf::write(&format!("{COLOR}/night-light-schedule-automatic"), "false")?;
    dconf::write(&format!("{COLOR}/night-light-schedule-from"), &format!("{:.2}", sun::hours(set)))?;
    dconf::write(&format!("{COLOR}/night-light-schedule-to"), &format!("{:.2}", sun::hours(rise)))
}

const DOCK_MOTION: &str = "/org/gnome/shell/extensions/dash2dock-motion";
const DOCK_D2D: &str = "/org/gnome/shell/extensions/dash-to-dock";

fn dock_settings(cfg: &Config) -> R<()> {
    let dock = crate::gnome::Gnome::chosen_dock().unwrap_or_default();
    let folder = match dock.as_str() {
        "dash2dock-motion@unmade.space" => DOCK_MOTION,
        "dash-to-dock@micxgx.gmail.com" => DOCK_D2D,
        _ => {
            if cfg.dock_size.is_some() || cfg.dock_position.is_some() {
                ui::warn("the dock's size and position can be set for Dash2Dock Motion and Dash to Dock, not for this dock");
            }
            return Ok(());
        }
    };
    if let Some(size) = cfg.dock_size {
        dconf::write(&format!("{folder}/dash-max-icon-size"), &size.to_string())?;
    }
    if let Some(pos) = &cfg.dock_position {
        dconf::write(&format!("{folder}/dock-position"), &dconf::quote(&pos.to_uppercase()))?;
    }
    Ok(())
}

/// The dynamic wallpaper: GNOME's own slideshow format, night to day at sunrise and back at sunset,
/// with an hour of slow change on each side. Rewritten every day for that day's times.
pub fn dynamic_xml(place: sun::Place, wallpaper: &str) -> String {
    let ps = paths::get();
    let now = sys::now();
    let (rise, set) = sun::today(place);
    let mid = now.midnight();
    let fade = 3600i64;
    let night = ps.wall_dir.join(format!("{wallpaper}-d.jpg"));
    let day = ps.wall_dir.join(format!("{wallpaper}-l.jpg"));
    let mut rise_at = (rise - mid - fade / 2).clamp(0, 86400 - 3 * fade);
    let mut set_at = (set - mid - fade / 2).clamp(rise_at + fade + 60, 86400 - fade - 60);
    if set_at <= rise_at {
        rise_at = 6 * 3600;
        set_at = 18 * 3600;
    }
    let st = |secs: i64, file: &Path| format!("  <static>\n    <duration>{secs}.0</duration>\n    <file>{}</file>\n  </static>\n", file.display());
    let tr = |from: &Path, to: &Path| {
        format!(
            "  <transition type=\"overlay\">\n    <duration>{fade}.0</duration>\n    <from>{}</from>\n    <to>{}</to>\n  </transition>\n",
            from.display(),
            to.display()
        )
    };
    let mut x = format!(
        "<background>\n  <starttime>\n    <year>{}</year>\n    <month>{}</month>\n    <day>{}</day>\n    <hour>0</hour>\n    <minute>00</minute>\n    <second>00</second>\n  </starttime>\n",
        now.year, now.month, now.day
    );
    x += &st(rise_at, &night);
    x += &tr(&night, &day);
    x += &st(set_at - rise_at - fade, &day);
    x += &tr(&day, &night);
    x += &st(86400 - set_at - fade, &night);
    x += "</background>\n";
    x
}

pub fn dynamic_path() -> std::path::PathBuf {
    paths::get().wall_dir.join("macstyle-dynamic.xml")
}

/// Write today's dynamic wallpaper and point the desktop at it.
pub fn gnome_dynamic_wallpaper(cfg: &Config, place: sun::Place) -> R<()> {
    let ps = paths::get();
    if !ps.wall_dir.join(format!("{}-l.jpg", cfg.wallpaper)).is_file() {
        return Ok(());
    }
    let path = dynamic_path();
    std::fs::write(&path, dynamic_xml(place, &cfg.wallpaper)).map_err(|e| e.to_string())?;
    let uri = format!("file://{}", path.display());
    for k in ["picture-uri", "picture-uri-dark"] {
        if dconf::gget("org.gnome.desktop.background", k).trim_matches('\'') != uri {
            dconf::gset("org.gnome.desktop.background", k, &uri)?;
        }
    }
    Ok(())
}

pub fn gnome_wallpaper_pair(name: &str) -> R<()> {
    let ps = paths::get();
    dconf::gset("org.gnome.desktop.background", "picture-uri", &format!("file://{}/{name}-l.jpg", ps.wall_dir.display()))?;
    dconf::gset("org.gnome.desktop.background", "picture-uri-dark", &format!("file://{}/{name}-d.jpg", ps.wall_dir.display()))
}

/// The extras this account has on now (so switching one off puts back only what macstyle set).
fn applied_path() -> std::path::PathBuf {
    paths::get().state.join("extras.list")
}

fn applied() -> Vec<String> {
    files::read(&applied_path()).lines().filter(|l| !l.is_empty()).map(String::from).collect()
}

fn mark(list: &mut Vec<String>, name: &str, on: bool) {
    list.retain(|n| n != name);
    if on {
        list.push(name.to_string());
    }
}

/// Set GNOME's extras as the config says; one that was on and is now off is put back as it was.
pub fn apply_gnome(cfg: &Config) -> R<()> {
    let mut list = applied();
    let was = |n: &str| list.iter().any(|x| x == n);

    ui::step("Extras: shortcuts, touchpad, font, sounds, Night Shift, clock");
    let place = sun::place();
    if cfg.shortcuts || was("shortcuts") {
        gnome_shortcuts(cfg.shortcuts)?;
    }
    let mut now: Vec<(&str, bool)> = vec![("shortcuts", cfg.shortcuts)];
    if cfg.touchpad {
        set_keys("touchpad", true)?;
        ui::ok("touchpad: tap to click, natural scrolling, two-finger right click");
    } else if was("touchpad") {
        set_keys("touchpad", false)?;
    }
    now.push(("touchpad", cfg.touchpad));
    let sf = has_font_family("SF Pro Display");
    let mut inter_on = false;
    if cfg.inter_font && !sf {
        if install_inter()? {
            dconf::gset("org.gnome.desktop.interface", "font-name", &format!("{} 11", inter_family()))?;
            ui::ok("font: Inter (close to Apple's SF Pro)");
            inter_on = true;
        }
    } else if was("inter-font") && !sf {
        restore(&["/org/gnome/desktop/interface/font-name".into()])?;
    }
    now.push(("inter-font", inter_on));
    if cfg.quiet_sounds {
        set_keys("quiet-sounds", true)?;
        ui::ok("quiet: no click or event sounds (alerts and notifications keep theirs)");
    } else if was("quiet-sounds") {
        set_keys("quiet-sounds", false)?;
    }
    now.push(("quiet-sounds", cfg.quiet_sounds));
    for (name, on, what) in
        [("center-windows", cfg.center_windows, "new windows open in the middle"), ("clock-weekday", cfg.clock_weekday, "the clock shows the weekday")]
    {
        if on {
            set_keys(name, true)?;
            ui::ok(what);
        } else if was(name) {
            set_keys(name, false)?;
        }
        now.push((name, on));
    }
    if dconf::has_key("org.gnome.desktop.interface", "enable-hot-corners") {
        if !cfg.hot_corner {
            dconf::write("/org/gnome/desktop/interface/enable-hot-corners", "false")?;
        } else if was("no-hot-corner") {
            restore(&["/org/gnome/desktop/interface/enable-hot-corners".into()])?;
        }
        now.push(("no-hot-corner", !cfg.hot_corner));
    }
    if dconf::has_schema("org.gnome.settings-daemon.plugins.color") {
        if cfg.night_shift {
            dconf::write(&format!("{COLOR}/night-light-enabled"), "true")?;
            dconf::write(&format!("{COLOR}/night-light-temperature"), "uint32 3700")?;
            gnome_night_times(place)?;
            let (rise, set) = sun::today(place);
            ui::ok(&format!("Night Shift: warmer colours from sunset ({}) to sunrise ({})", sun::hhmm(set), sun::hhmm(rise)));
        } else if was("night-shift") {
            restore(
                &["night-light-enabled", "night-light-schedule-automatic", "night-light-schedule-from", "night-light-schedule-to", "night-light-temperature"]
                    .map(|k| format!("{COLOR}/{k}")),
            )?;
        }
        now.push(("night-shift", cfg.night_shift));
    }
    match &cfg.accent {
        Some(a) if dconf::has_key("org.gnome.desktop.interface", "accent-color") => {
            dconf::gset("org.gnome.desktop.interface", "accent-color", a)?;
            ui::ok(&format!("accent colour: {a}"));
            now.push(("accent", true));
        }
        Some(_) => ui::warn("accent colours need GNOME 47 or newer"),
        None => {
            if was("accent") {
                restore(&["/org/gnome/desktop/interface/accent-color".into()])?;
            }
            now.push(("accent", false));
        }
    }
    dock_settings(cfg)?;
    if cfg.dynamic_wallpaper {
        gnome_dynamic_wallpaper(cfg, place)?;
        ui::ok("dynamic wallpaper: it changes slowly at sunrise and sunset");
    } else if gget("org.gnome.desktop.background", "picture-uri").contains("macstyle-dynamic.xml") {
        gnome_wallpaper_pair(&cfg.wallpaper)?;
    }
    if cfg.auto_dark {
        let (rise, set) = sun::today(place);
        ui::ok(&format!("Auto Dark: dark at sunset ({}), light at sunrise ({}), from your time zone", sun::hhmm(set), sun::hhmm(rise)));
    }
    for (n, on) in now {
        mark(&mut list, n, on);
    }
    files::write_atomic(&applied_path(), &list.iter().map(|n| format!("{n}\n")).collect::<String>(), Some(0o644))
}

// --- KDE Plasma ------------------------------------------------------------------------------------

/// (group path, key, value) in kglobalshortcutsrc: active shortcuts, then the default, then the name.
fn kde_shortcuts() -> Vec<(Vec<&'static str>, &'static str, &'static str)> {
    vec![
        (vec!["kwin"], "Window Close", "Meta+Q\tMeta+W\tAlt+F4,Alt+F4,Close Window"),
        (vec!["kwin"], "Window Minimize", "Meta+H\tMeta+PgDown,Meta+PgDown,Minimize Window"),
        (vec!["kwin"], "Window Fullscreen", "Meta+Ctrl+F,none,Make Window Fullscreen"),
        (vec!["plasmashell"], "manage activities", "none,Meta+Q,Show Activity Switcher"),
        (vec!["ksmserver"], "Lock Session", "Meta+Ctrl+Q\tMeta+L\tScreensaver,Meta+L\tScreensaver,Lock Session"),
        (vec!["services", "org.kde.krunner.desktop"], "_launch", "Meta+Space\tAlt+Space\tAlt+F2\tSearch,Alt+Space\tAlt+F2\tSearch,KRunner"),
        (vec!["services", "org.kde.spectacle.desktop"], "FullScreenScreenShot", "Meta+Shift+3\tShift+Print,Shift+Print,Capture Entire Desktop"),
        (
            vec!["services", "org.kde.spectacle.desktop"],
            "RectangularRegionScreenShot",
            "Meta+Shift+4\tMeta+Shift+Print,Meta+Shift+Print,Capture Rectangular Region",
        ),
        (vec!["services", "org.kde.spectacle.desktop"], "_launch", "Meta+Shift+5\tPrint,Print,Launch Spectacle"),
        (vec!["services", "org.kde.plasma-systemmonitor.desktop"], "_launch", "Ctrl+Esc\tCtrl+Shift+Esc\tMeta+Alt+Esc,Ctrl+Esc,Launch"),
        (vec!["services", "systemsettings.desktop"], "_launch", "Meta+,\tTools,Tools,Launch"),
    ]
}

fn kwrite_groups(file: &str, groups: &[&str], key: &str, value: &str) -> R<()> {
    let mut args: Vec<String> = vec!["--file".into(), file.into()];
    for g in groups {
        args.push("--group".into());
        args.push(g.to_string());
    }
    args.extend(["--key".into(), key.into(), value.into()]);
    let (ok, _, err) = sys::capture("kwriteconfig6", &args);
    if ok { Ok(()) } else { Err(format!("kwriteconfig6 {file} {key}: {}", err.trim())) }
}

/// KWin's touchpads, by (vendor, product, name), as kcminputrc names their groups.
fn kde_touchpads() -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let (ok, list, _) = sys::capture("gdbus", &["introspect", "--session", "--dest", "org.kde.KWin", "--object-path", "/org/kde/KWin/InputDevice"]);
    if !ok {
        return out;
    }
    for node in list.lines().filter_map(|l| l.trim().strip_prefix("node ")).map(|n| n.trim_end_matches(" {").trim_end_matches(" { };").trim().to_string()) {
        let obj = format!("/org/kde/KWin/InputDevice/{node}");
        let prop = |p: &str| {
            sys::out(
                "gdbus",
                &[
                    "call",
                    "--session",
                    "--dest",
                    "org.kde.KWin",
                    "--object-path",
                    &obj,
                    "--method",
                    "org.freedesktop.DBus.Properties.Get",
                    "org.kde.KWin.InputDevice",
                    p,
                ],
            )
        };
        if !prop("touchpad").contains("true") {
            continue;
        }
        let num = |s: String| s.chars().filter(|c| c.is_ascii_digit()).collect::<String>();
        let name = prop("name");
        let name = name.split('\'').nth(1).unwrap_or("").to_string();
        out.push((num(prop("vendor").replace("uint32", "")), num(prop("product").replace("uint32", "")), name));
    }
    out
}

/// KDE Plasma's extras, written into the settings files (saved whole first by the install).
pub fn apply_kde(cfg: &Config, laf_light: &str, laf_dark: &str) -> R<()> {
    ui::step("Extras: shortcuts, touchpad, font, Night Shift, windows");
    let place = sun::place();
    if cfg.shortcuts {
        for (groups, key, value) in kde_shortcuts() {
            kwrite_groups("kglobalshortcutsrc", &groups, key, value)?;
        }
        ui::ok("Mac shortcuts: Meta+Space search, Meta+Q quit, Meta+Shift+4 screenshot, Ctrl+Shift+Esc System Monitor");
    }
    if cfg.touchpad {
        let pads = kde_touchpads();
        for (vendor, product, name) in &pads {
            let groups = ["Libinput", vendor.as_str(), product.as_str(), name.as_str()];
            for (k, v) in [("TapToClick", "true"), ("NaturalScroll", "true"), ("ClickMethod", "2"), ("PointerAcceleration", "0.200")] {
                kwrite_groups("kcminputrc", &groups, k, v)?;
            }
        }
        if pads.is_empty() {
            ui::info("touchpad: none found now; KDE's own settings stay");
        } else {
            ui::ok("touchpad: tap to click, natural scrolling, two-finger right click");
        }
    }
    if cfg.inter_font && !has_font_family("SF Pro Display") && install_inter()? {
        let f = format!("{},10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1", inter_family());
        for key in ["font", "menuFont", "toolBarFont"] {
            kde::kwrite("kdeglobals", "General", key, &f)?;
        }
        kde::kwrite("kdeglobals", "WM", "activeFont", &f)?;
        ui::ok("font: Inter (close to Apple's SF Pro)");
    }
    if cfg.night_shift {
        kde::kwrite("kwinrc", "NightColor", "Active", "true")?;
        kde::kwrite("kwinrc", "NightColor", "Mode", "Location")?;
        kde::kwrite("kwinrc", "NightColor", "LatitudeFixed", &format!("{:.3}", place.lat))?;
        kde::kwrite("kwinrc", "NightColor", "LongitudeFixed", &format!("{:.3}", place.lon))?;
        kde::kwrite("kwinrc", "NightColor", "NightTemperature", "3700")?;
        ui::ok("Night Shift: warmer colours from sunset to sunrise");
    }
    if cfg.center_windows {
        kde::kwrite("kwinrc", "Windows", "Placement", "Centered")?;
        ui::ok("new windows open in the middle");
    }
    if cfg.auto_dark {
        let (rise, set) = sun::today(place);
        ui::ok(&format!(
            "Auto Dark: {} at sunset ({}), {} at sunrise ({})",
            laf_dark.rsplit('.').next().unwrap_or(laf_dark),
            sun::hhmm(set),
            laf_light.rsplit('.').next().unwrap_or(laf_light),
            sun::hhmm(rise)
        ));
    }
    sys::quiet("gdbus", &["call", "--session", "--dest", "org.kde.KWin", "--object-path", "/KWin", "--method", "org.kde.KWin.reconfigure"]);
    Ok(())
}

/// A KDE settings file as it was before the first install (for switching an extra off).
pub fn kde_restore_file(name: &str) -> R<()> {
    let p = paths::get().config_home.join(name);
    let saved = files::original_of(&p);
    if files::exists(&saved) {
        files::rm_rf(&p)?;
        files::copy_a(&saved, &p)
    } else {
        Ok(())
    }
}

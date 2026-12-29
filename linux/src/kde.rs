// The KDE Plasma 6 edition: a top bar with the menus of the app in front, a floating dock, window
// buttons on the left, the MacTahoe theme in light and dark, day-and-night wallpapers and the
// macstyle terminal. Every KDE settings file it changes is saved whole first.
use crate::config::Config;
use crate::distro::{Distro, Family};
use crate::files::{self, keep_original, mark_installed, put};
use crate::install::Opts;
use crate::paths::{self, NAME};
use crate::shared::{self, DEFAULT_WALLPAPER, WALLPAPERS};
use crate::sys::{self, Ctx, R};
use crate::{archive, net, ui};
use std::path::{Path, PathBuf};

pub const MIN_PLASMA: u32 = 6;
const MACTAHOE_KDE_COMMIT: &str = "cbf6a1f71b591d143184855d62f6272ce533e7c3"; // 2026-08-16
pub const LAF_LIGHT: &str = "com.github.vinceliuice.MacTahoe-Light";
pub const LAF_DARK: &str = "com.github.vinceliuice.MacTahoe-Dark";
/// Bundled Plasma widgets (CREDITS.md): the system menu, a maximized window's buttons, the launcher
const PLASMOIDS: &[&str] = &["org.51n7.kMenu", "com.github.antroids.application-title-bar", "org.kde.mac-tahoe-liquid-kde.launcher"];

/// Every KDE settings file the install changes, saved whole before the first change and put back
/// whole by the uninstall (Plasma writes many lines of its own when a theme is applied).
pub fn kde_files() -> Vec<PathBuf> {
    let ps = paths::get();
    let c = &ps.config_home;
    let mut v: Vec<PathBuf> = [
        "kdeglobals",
        "kwinrc",
        "plasmarc",
        "kcminputrc",
        "ksplashrc",
        "kdedefaults",
        "plasma-org.kde.plasma.desktop-appletsrc",
        "plasmashell-appletsrc",
        "plasmashellrc",
        "kglobalshortcutsrc",
        "konsolerc",
        "Kvantum/kvantum.kvconfig",
        "gtk-3.0/settings.ini",
        "gtkrc",
        "gtkrc-2.0",
        "Trolltech.conf",
        "gtk-4.0/settings.ini",
        "xsettingsd/xsettingsd.conf",
    ]
    .iter()
    .map(|f| c.join(f))
    .collect();
    v.push(ps.home.join(".gtkrc-2.0"));
    v
}

pub fn kwrite(file: &str, group: &str, key: &str, value: &str) -> R<()> {
    let (ok, _, err) = sys::capture("kwriteconfig6", &["--file", file, "--group", group, "--key", key, value]);
    if ok { Ok(()) } else { Err(format!("kwriteconfig6 {file} [{group}] {key}: {}", err.trim())) }
}

pub fn kread(file: &str, group: &str, key: &str) -> String {
    for k in ["kreadconfig6", "kreadconfig5"] {
        if sys::have(k) {
            return sys::out(k, &["--file", file, "--group", group, "--key", key]);
        }
    }
    String::new()
}

/// Run JavaScript in Plasma (the desktop scripting API).
pub fn plasma_script(js: &str) -> R<String> {
    let (ok, out, err) = sys::capture(
        "gdbus",
        &["call", "--session", "--dest", "org.kde.plasmashell", "--object-path", "/PlasmaShell", "--method", "org.kde.PlasmaShell.evaluateScript", js],
    );
    if ok { Ok(out) } else { Err(err.trim().to_string()) }
}

pub fn is_dark_scheme() -> bool {
    let s = kread("kdeglobals", "General", "ColorScheme");
    s.contains("Dark") || s.contains("dark")
}

/// The Plasma version, from the package manager: a second plasmashell, even with --version, can
/// crash on some releases and open a crash dialog.
fn plasma_version(d: &Distro) -> String {
    let mut v = match d.family {
        Some(Family::Fedora) => sys::out("rpm", &["-q", "--qf", "%{VERSION}", "plasma-workspace"]),
        Some(Family::Debian) => {
            let v = sys::out("dpkg-query", &["-W", "-f=${Version}", "plasma-workspace"]);
            let v = v.split_once(':').map(|(_, r)| r.to_string()).unwrap_or(v);
            v.split(['-', '+', '~']).next().unwrap_or("").to_string()
        }
        Some(Family::Arch) => {
            let v = sys::out("pacman", &["-Q", "plasma-workspace"]);
            let v = v.split_whitespace().nth(1).unwrap_or("").to_string();
            let v = v.split_once(':').map(|(_, r)| r.to_string()).unwrap_or(v);
            v.split('-').next().unwrap_or("").to_string()
        }
        Some(Family::Suse) => sys::out("rpm", &["-q", "--qf", "%{VERSION}", "plasma6-workspace"]),
        None => String::new(),
    };
    let numeric = v.split('.').next().map(|m| !m.is_empty() && m.chars().all(|c| c.is_ascii_digit())).unwrap_or(false) && v.contains('.');
    if !numeric {
        let o = std::process::Command::new("timeout")
            .args(["10", "plasmashell", "--version"])
            .env("KDE_DEBUG", "1")
            .env("QT_QPA_PLATFORM", "offscreen")
            .stderr(std::process::Stdio::null())
            .output();
        v = o.map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().nth(1).unwrap_or("").to_string()).unwrap_or_default();
    }
    v
}

pub struct Kde<'a> {
    pub opts: &'a Opts,
    pub cfg: &'a mut Config,
    pub distro: &'a Distro,
    pub repo: &'a Path,
    pub packages_on: bool,
}

impl Kde<'_> {
    pub fn preflight(&mut self) -> R<()> {
        ui::step("Checking this computer");
        if !sys::have("plasmashell") {
            return Err("KDE Plasma is not installed.".into());
        }
        let v = plasma_version(self.distro);
        let major: Option<u32> = v.split('.').next().and_then(|m| m.parse().ok());
        let Some(major) = major else { return Err(format!("could not tell the Plasma version (package plasma-workspace: '{v}').")) };
        if major < MIN_PLASMA {
            return Err(format!("Plasma {v} is too old; macstyle needs Plasma 6 (Fedora 40, Kubuntu 25.04, Debian 13, openSUSE Leap 16 and later)."));
        }
        if !sys::env("XDG_CURRENT_DESKTOP").contains("KDE") || sys::env("DBUS_SESSION_BUS_ADDRESS").is_empty() {
            return Err("run it from a terminal inside your Plasma desktop (not over SSH or from a text console).".into());
        }
        for c in ["kwriteconfig6", "kreadconfig6", "plasma-apply-lookandfeel"] {
            if !sys::have(c) {
                return Err(format!("the command '{c}' is missing."));
            }
        }
        if !sys::have("gdbus") {
            if !self.packages_on {
                return Err("the command 'gdbus' is missing; run without --no-packages to install it.".into());
            }
            ui::info("gdbus is missing; it is installed with the packages");
        }
        let st = sys::env("XDG_SESSION_TYPE");
        ui::ok(&format!("{}, Plasma {v}, {} session", self.distro.name, if st.is_empty() { "?" } else { &st }));
        Ok(())
    }

    pub fn packages(&self) -> R<()> {
        ui::step("Packages (needs your password)");
        if !self.packages_on {
            ui::warn("skipped (--no-packages): without Kvantum, apps use Plasma's Breeze style");
            return Ok(());
        }
        let d = self.distro;
        let mut wanted: Vec<String> = d.kde_packages().iter().map(|s| s.to_string()).collect();
        if self.opts.terminal {
            wanted.extend(d.terminal_packages().iter().map(|s| s.to_string()));
        }
        let mut missing: Vec<String> = wanted.iter().filter(|p| !d.installed(p)).cloned().collect();
        if d.readonly && !missing.is_empty() {
            d.readonly_hint(&missing);
            missing.clear();
        }
        let mut absent = Vec::new();
        if !missing.is_empty() {
            if !crate::distro::sudo_ready() {
                return Err("sudo did not work (wrong password, or this account is not an administrator). Nothing on your desktop has changed yet. Run macstyle install again, or macstyle install --no-packages to skip this step.".into());
            }
            let mut get = Vec::new();
            for p in &missing {
                if d.available(p) { get.push(p.clone()) } else { absent.push(p.clone()) }
            }
            if !get.is_empty() {
                ui::info(&format!("installing: {}", get.join(" ")));
                d.install(&get)?;
            }
        }
        ui::ok(&format!("packages: {}", wanted.join(" ")));
        if !absent.is_empty() {
            ui::info(&format!("not in this distribution's repositories: {} (what the terminal needs is downloaded instead)", absent.join(" ")));
        }
        Ok(())
    }

    pub fn backup(&self) -> R<()> {
        ui::step("Saving your current desktop settings");
        let ps = paths::get();
        files::mkdir_p(&ps.state)?;
        std::fs::write(ps.state.join("edition"), "kde\n").ctx("edition")?;
        if !ps.original.join("date").exists() {
            files::mkdir_p(&ps.original)?;
            std::fs::write(ps.original.join("date"), sys::now().iso() + "\n").ctx("date")?;
        }
        // Plasma keeps panels in memory and writes them out a moment later: save what is on screen now
        let _ = plasma_script("print(\"\")");
        for f in kde_files() {
            keep_original(&f)?;
            mark_installed(&f)?;
        }
        ui::ok(&format!("saved in {} ({}; macstyle uninstall uses it)", ps.original.display(), files::read(&ps.original.join("date")).trim()));
        Ok(())
    }

    pub fn themes(&self) -> R<()> {
        ui::step("Themes, icons and cursor");
        let ps = paths::get();
        let url = format!("https://github.com/vinceliuice/MacTahoe-kde/archive/{MACTAHOE_KDE_COMMIT}.tar.gz");
        ui::info("downloading the MacTahoe KDE theme...");
        let tmp = sys::temp_dir("kde")?;
        let data = net::get(&url).map_err(|e| format!("could not download {url} ({e}). Check the internet connection and run macstyle install again."))?;
        archive::untar_gz(&data, &tmp)?;
        let src = shared::find_dir(&tmp, "MacTahoe-kde-").filter(|s| s.join("plasma/look-and-feel").join(LAF_LIGHT).is_dir());
        let Some(src) = src else { return Err(format!("the MacTahoe KDE download looks wrong ({url}).")) };
        for t in ["Light", "Dark"] {
            let laf = src.join(format!("plasma/look-and-feel/com.github.vinceliuice.MacTahoe-{t}"));
            let defaults = laf.join("contents/defaults");
            let mut text = files::read(&defaults);
            // Window buttons in macOS order (close, minimize, maximize) also when Plasma switches
            // between the light and dark theme by itself
            text = text.lines().map(|l| if l == "ButtonsOnLeft=XAI" { "ButtonsOnLeft=XIA" } else { l }).collect::<Vec<_>>().join("\n")
                + if text.ends_with('\n') { "\n" } else { "" };
            if self.cfg.frosted() {
                // each side's frosted icons (made in frosted_icons)
                let from = format!("Theme=MacTahoe-{}", t.to_lowercase());
                let to = format!("Theme=MacTahoe-Frosted-{t}");
                text = text.lines().map(|l| if l == from { to.as_str() } else { l }).collect::<Vec<_>>().join("\n") + "\n";
            }
            std::fs::write(&defaults, text).ctx(defaults.display())?;
            put(&laf, &ps.data_home.join(format!("plasma/look-and-feel/com.github.vinceliuice.MacTahoe-{t}")))?;
            let dt = src.join(format!("plasma/desktoptheme/MacTahoe-{t}"));
            let icons_to = dt.join("icons");
            if !icons_to.exists() {
                files::copy_a(&src.join("plasma/desktoptheme/icons"), &icons_to)?;
            }
            put(&dt, &ps.data_home.join(format!("plasma/desktoptheme/MacTahoe-{t}")))?;
            put(&src.join(format!("color-schemes/MacTahoe{t}.colors")), &ps.data_home.join(format!("color-schemes/MacTahoe{t}.colors")))?;
            // Window decorations, as MacTahoe's own installer assembles them, at 1x, 1.25x and 1.5x
            for s in ["", "-1.25x", "-1.5x"] {
                let d = tmp.join(format!("aurorae/MacTahoe-{t}{s}"));
                files::mkdir_p(&d)?;
                for from in [src.join(format!("aurorae/MacTahoe-{t}{s}")), src.join(format!("aurorae/icons-{t}"))] {
                    for e in std::fs::read_dir(&from).ctx(from.display())?.flatten() {
                        if e.path().extension().map(|x| x == "svg").unwrap_or(false) {
                            std::fs::copy(e.path(), d.join(e.file_name())).ctx(e.path().display())?;
                        }
                    }
                }
                std::fs::copy(src.join(format!("aurorae/{t}rc")), d.join(format!("MacTahoe-{t}{s}rc"))).ctx("aurorae rc")?;
                for m in ["metadata.desktop", "metadata.json"] {
                    let text = files::read(&src.join("aurorae").join(m)).replace("theme_name", &format!("MacTahoe-{t}{s}"));
                    std::fs::write(d.join(m), text).ctx(m)?;
                }
                put(&d, &ps.data_home.join(format!("aurorae/themes/MacTahoe-{t}{s}")))?;
            }
        }
        put(&src.join("Kvantum/MacTahoe"), &ps.config_home.join("Kvantum/MacTahoe"))?;
        put(&src.join("LICENSE"), &ps.data_home.join(NAME).join("licenses/MacTahoe-kde.LICENSE"))?;
        let _ = files::rm_rf(&tmp);
        ui::ok(&format!("MacTahoe KDE (commit {}): global theme, Plasma style, colours, window decorations, Kvantum", &MACTAHOE_KDE_COMMIT[..7]));
        shared::icons()
    }

    pub fn widgets(&self) -> R<()> {
        ui::step("Widgets: system menu, window buttons for the top bar, app launcher");
        let ps = paths::get();
        for p in PLASMOIDS {
            put(&self.repo.join("kde/plasmoids").join(p), &ps.data_home.join("plasma/plasmoids").join(p))?;
        }
        ui::ok(&format!("{} Plasma widgets", PLASMOIDS.len()));
        Ok(())
    }

    pub fn wallpapers(&self) -> R<()> {
        ui::step("Wallpapers (day and night)");
        let ps = paths::get();
        // Plasma wallpaper packages: images/ by day, images_dark/ with a dark global theme
        for (file, title) in WALLPAPERS {
            let dir = sys::temp_dir("wall")?;
            files::mkdir_p(&dir.join("contents/images"))?;
            files::mkdir_p(&dir.join("contents/images_dark"))?;
            std::fs::copy(self.repo.join(format!("wallpapers/{file}-l.jpg")), dir.join("contents/images/3840x2160.jpg")).ctx(file)?;
            std::fs::copy(self.repo.join(format!("wallpapers/{file}-d.jpg")), dir.join("contents/images_dark/3840x2160.jpg")).ctx(file)?;
            std::fs::write(
                dir.join("metadata.json"),
                format!("{{\n    \"KPlugin\": {{\n        \"Id\": \"macstyle-{file}\",\n        \"Name\": \"{title} (macstyle)\",\n        \"License\": \"see CREDITS.txt\",\n        \"Authors\": [{{ \"Name\": \"KDE wallpaper artists\" }}]\n    }}\n}}\n"),
            )
            .ctx("metadata.json")?;
            std::fs::copy(self.repo.join("wallpapers/CREDITS.txt"), dir.join("CREDITS.txt")).ctx("CREDITS.txt")?;
            put(&dir, &ps.data_home.join(format!("wallpapers/macstyle-{file}")))?;
            let _ = files::rm_rf(&dir);
        }
        ui::ok("six day-and-night pairs (right-click the desktop > Configure Desktop and Wallpaper)");
        Ok(())
    }

    pub fn look(&self) -> R<()> {
        ui::step("Global theme, window buttons, Dark mode");
        // Keep the side you are on: a dark colour scheme now gets MacTahoe Dark
        let laf = if is_dark_scheme() { LAF_DARK } else { LAF_LIGHT };
        apply_lookandfeel(laf)?;
        // Plasma 6.5 and newer can also switch between these two by themselves
        kwrite("kdeglobals", "KDE", "DefaultLightLookAndFeel", LAF_LIGHT)?;
        kwrite("kdeglobals", "KDE", "DefaultDarkLookAndFeel", LAF_DARK)?;
        let kvantum = ["/usr/lib64/qt6/plugins/styles", "/usr/lib/qt6/plugins/styles"]
            .iter()
            .map(PathBuf::from)
            .chain(std::fs::read_dir("/usr/lib").map(|rd| rd.flatten().map(|e| e.path().join("qt6/plugins/styles")).collect::<Vec<_>>()).unwrap_or_default())
            .any(|d| std::fs::read_dir(&d).map(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().contains("kvantum"))).unwrap_or(false));
        if kvantum {
            kwrite("Kvantum/kvantum.kvconfig", "General", "theme", "MacTahoe")?;
            ui::ok("Qt and KDE apps: Kvantum, MacTahoe");
        } else {
            kwrite("kdeglobals", "KDE", "widgetStyle", "Breeze")?; // MacTahoe asks for Kvantum, which is not installed
            ui::warn("Kvantum is not installed: apps keep Plasma's Breeze style (the colours are MacTahoe's)");
        }
        kwrite("kwinrc", "org.kde.kdecoration2", "ButtonsOnLeft", "XIA")?;
        kwrite("kwinrc", "org.kde.kdecoration2", "ButtonsOnRight", "")?;
        kwrite("kwinrc", "Windows", "BorderlessMaximizedWindows", "true")?; // their buttons are in the top bar
        sys::quiet("gdbus", &["call", "--session", "--dest", "org.kde.KWin", "--object-path", "/KWin", "--method", "org.kde.KWin.reconfigure"]);
        ui::ok(&format!("MacTahoe {}; window buttons on the left (close, minimize, maximize)", laf.rsplit('-').next().unwrap_or("")));
        Ok(())
    }

    pub fn layout(&self) -> R<()> {
        ui::step("Top bar and dock");
        let ps = paths::get();
        let mut launchers = vec!["preferred://filemanager".to_string(), "preferred://browser".to_string()];
        for a in ["org.kde.konsole", "org.kde.discover", "systemsettings"] {
            if Path::new(&format!("/usr/share/applications/{a}.desktop")).is_file() {
                launchers.push(format!("applications:{a}.desktop"));
            }
        }
        let logo = self.distro.logo_icon(&[Path::new("/usr/share/icons"), Path::new("/usr/share/pixmaps")]).unwrap_or_else(|| "start-here-kde-symbolic".into());
        let side = if is_dark_scheme() { "Dark" } else { "Light" };
        let wall = WALLPAPERS.iter().find(|(f, _)| *f == self.cfg.wallpaper).map(|(f, _)| *f).unwrap_or(DEFAULT_WALLPAPER);
        let js = files::read(&self.repo.join("kde/layout.js"))
            .replace("@LOGO@", &logo)
            .replace("@DECORATION@", &format!("MacTahoe-{side}"))
            .replace("@LAUNCHERS@", &launchers.join(","))
            .replace("@WALLPAPER@", &format!("file://{}/", ps.data_home.join(format!("wallpapers/macstyle-{wall}")).display()));
        plasma_script(&js).map_err(|e| format!("Plasma did not take the new panels: {e}"))?;
        ui::ok("top bar: menu, a maximized window's buttons, the app's menus, tray, clock");
        ui::ok("dock: all apps, your apps, trash; centred and floating, steps aside for windows");
        ui::ok(&format!("wallpaper: \"{}\", day and night", WALLPAPERS.iter().find(|(f, _)| *f == wall).map(|(_, t)| *t).unwrap_or("Mountain")));
        Ok(())
    }

    pub fn terminal(&self) -> R<()> {
        ui::step("Terminal: zsh with round pills, icons, your distribution's logo and a see-through window");
        if !self.opts.terminal {
            ui::warn("skipped (--no-terminal)");
            return Ok(());
        }
        if !sys::have("zsh") {
            ui::warn("zsh is not installed (--no-packages?), so the terminal is left as it is");
            return Ok(());
        }
        shared::terminal_shell(self.repo)?;
        let ps = paths::get();
        let tmp = sys::temp_dir("konsole")?;
        crate::palette::konsole_files(&self.repo.join("terminal/macstyle.palette"), &tmp, !shared::login_is_zsh())?;
        let mut names: Vec<_> = std::fs::read_dir(&tmp).ctx(tmp.display())?.flatten().map(|e| e.file_name()).collect();
        names.sort();
        for n in names {
            put(&tmp.join(&n), &ps.data_home.join("konsole").join(&n))?;
        }
        let _ = files::rm_rf(&tmp);
        crate::kdedark::switch();
        ui::ok("Konsole: macstyle colours in light and dark, the font, see-through with blur");
        Ok(())
    }

    pub fn finish(&self) {
        ui::step("Done");
        ui::say("    Log out and log back in once, so every app picks up the theme. Then:");
        ui::say("      - The top bar shows the menus of the app in front (KDE and Qt apps).");
        ui::say("      - Dark mode: System Settings > Colors & Themes > Global Theme, MacTahoe Dark.");
        if self.cfg.auto_dark {
            ui::say("        macstyle also switches it by itself at sunset and sunrise (macstyle dark manual turns that off).");
        }
        ui::say("        The wallpaper and Konsole follow.");
        ui::say("      - Alt+Space or Meta+Space searches apps, files and more (KRunner).");
        ui::say("      - Open Konsole: zsh with the round pills prompt.");
        ui::say("");
        ui::say("    Change things later:  macstyle config");
        ui::say("    Check everything:     macstyle doctor");
        ui::say("    Undo everything:      macstyle uninstall");
        ui::say(&format!("    Log of this run:      {}", crate::install::log_path().display()));
        if !self.opts.from_update && ui::ask("Log out now? [y/N]", false) {
            sys::quiet("gdbus", &["call", "--session", "--dest", "org.kde.Shutdown", "--object-path", "/Shutdown", "--method", "org.kde.Shutdown.logout"]);
        }
    }
}

/// Apply a global theme, once more after two seconds if Plasma says no the first time.
pub fn apply_lookandfeel(laf: &str) -> R<()> {
    let run = || {
        let o = std::process::Command::new("plasma-apply-lookandfeel").args(["-a", laf]).env("QT_FORCE_STDERR_LOGGING", "1").output();
        match o {
            Ok(o) if o.status.success() => Ok(()),
            Ok(o) => Err(format!("exit {}: {}{}", o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))),
            Err(e) => Err(e.to_string()),
        }
    };
    if let Err(e) = run() {
        ui::warn(&format!("plasma-apply-lookandfeel: {} (trying once more)", e.trim()));
        sys::sleep_secs(2.0);
        run().map_err(|e| format!("Plasma did not apply the MacTahoe global theme ({laf}), {}", e.trim()))?;
    }
    Ok(())
}

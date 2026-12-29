// The GNOME edition: GNOME 43 (Debian 12) and newer. extensions/ holds copies for GNOME 45 to 51;
// extensions-50/ and extensions-51/ hold the ones that differ per version. Anything without a copy
// for this GNOME comes from extensions.gnome.org (or its project's GitHub releases), checked for
// this version.
use crate::config::Config;
use crate::dconf::{self, gget, gset};
use crate::distro::Distro;
use crate::files::{self, keep_original, mark_installed, put, write_file};
use crate::install::Opts;
use crate::paths::{self, NAME};
use crate::shared::{self, DEFAULT_WALLPAPER, WALLPAPERS};
use crate::sys::{self, Ctx, R};
use crate::{archive, extensions, features, net, ui};
use std::path::{Path, PathBuf};

pub const MIN_GNOME: u32 = 43;
const WHITESUR_COMMIT: &str = "d5782652d412137e26fb8ff55b55a5572e4c6995"; // WhiteSur GTK theme, for GNOME 47 and older

/// Docks: macstyle switches off every one of these except the one it uses.
pub const CONFLICTING_EXTENSIONS: &[&str] = &["dash-to-dock@micxgx.gmail.com", "ubuntu-dock@ubuntu.com", "dash2dock-lite@icedman.github.com"];

/// dconf keys outside the extension folders that the install changes (put back by the uninstall).
pub const DCONF_KEYS: &[&str] = &[
    "/org/gnome/shell/enabled-extensions",
    "/org/gnome/shell/disabled-extensions",
    "/org/gnome/shell/disable-user-extensions",
    "/org/gnome/shell/favorite-apps",
    "/org/gnome/desktop/interface/gtk-theme",
    "/org/gnome/desktop/interface/icon-theme",
    "/org/gnome/desktop/interface/cursor-theme",
    "/org/gnome/desktop/interface/font-name",
    "/org/gnome/desktop/wm/preferences/button-layout",
    "/org/gnome/desktop/background/picture-uri",
    "/org/gnome/desktop/background/picture-uri-dark",
    "/org/gnome/desktop/background/picture-options",
    "/org/gnome/mutter/workspaces-only-on-primary",
    "/org/gnome/Ptyxis/use-system-font",
    "/org/gnome/Ptyxis/font-name",
    "/org/gnome/Ptyxis/interface-style",
    "/org/gnome/Ptyxis/default-profile-uuid",
    "/org/gnome/Ptyxis/profile-uuids",
    "/org/gnome/terminal/legacy/profiles:/list",
    "/org/gnome/terminal/legacy/profiles:/default",
];
/// Keys of the Ptyxis profile the install changes (under /org/gnome/Ptyxis/Profiles/UUID/).
pub const PTYXIS_PROFILE_KEYS: &[&str] = &["palette", "opacity", "use-custom-command", "custom-command"];
/// Keys of the GNOME Terminal profile the install changes.
pub const GTERM_PROFILE_KEYS: &[&str] = &[
    "use-theme-colors",
    "foreground-color",
    "background-color",
    "palette",
    "cursor-colors-set",
    "cursor-background-color",
    "cursor-foreground-color",
    "bold-is-bright",
    "use-system-font",
    "font",
    "use-transparent-background",
    "background-transparency-percent",
    "use-custom-command",
    "custom-command",
];

pub struct Gnome<'a> {
    pub opts: &'a Opts,
    pub cfg: &'a mut Config,
    pub distro: &'a Distro,
    pub repo: &'a Path,
    pub major: u32,
    /// the extensions-NN folder for this GNOME, if there is one
    pub set: Option<u32>,
    pub packages_on: bool,
}

pub fn shell_version() -> Option<(u32, String)> {
    let v = sys::out("gnome-shell", &["--version"]);
    let full = v.split_whitespace().nth(2)?.to_string();
    let major = full.split('.').next()?.parse().ok()?;
    Some((major, full))
}

impl Gnome<'_> {
    fn ps(&self) -> &'static paths::Paths {
        paths::get()
    }

    pub fn preflight(&mut self) -> R<()> {
        ui::step("Checking this computer");
        let Some((major, full)) = shell_version() else {
            return Err(format!("could not tell the GNOME version ({}).", sys::out("gnome-shell", &["--version"])));
        };
        if major < MIN_GNOME {
            return Err(format!("GNOME {major} is too old; macstyle needs GNOME {MIN_GNOME} or newer (Fedora 37, Ubuntu 22.10, Debian 12 and later)."));
        }
        self.major = major;
        if self.repo.join(format!("extensions-{major}")).is_dir() {
            self.set = Some(major);
        }
        if !sys::env("XDG_CURRENT_DESKTOP").contains("GNOME") || sys::env("DBUS_SESSION_BUS_ADDRESS").is_empty() {
            return Err("run it from a terminal inside your GNOME desktop (not over SSH or from a text console).".into());
        }
        if !sys::have("gsettings") || !sys::have("gio") {
            return Err("the commands 'gsettings' and 'gio' are missing (package glib2, or libglib2.0-bin on Debian and Ubuntu).".into());
        }
        if !sys::have("dconf") {
            if !self.packages_on {
                return Err("the command 'dconf' is missing (package dconf-cli); run without --no-packages to install it.".into());
            }
            ui::info("dconf is missing; it is installed with the packages");
        }
        ui::ok(&format!(
            "{}, GNOME Shell {full}, {} session",
            self.distro.name,
            if sys::env("XDG_SESSION_TYPE").is_empty() { "?".into() } else { sys::env("XDG_SESSION_TYPE") }
        ));
        Ok(())
    }

    pub fn backup(&self) -> R<()> {
        ui::step("Saving your current desktop settings");
        let ps = self.ps();
        files::mkdir_p(&ps.state)?;
        let saved = ps.original.join("dconf.ini");
        if !saved.exists() {
            files::mkdir_p(&ps.original)?;
            std::fs::write(&saved, dconf::dump("/")?).ctx(saved.display())?;
            std::fs::write(ps.original.join("date"), sys::now().iso() + "\n").ctx("date")?;
            ui::ok(&format!("saved in {} (macstyle uninstall uses it)", ps.original.display()));
        } else {
            let when = files::read(&ps.original.join("date"));
            ui::ok(&format!("kept the copy from your first install ({})", if when.trim().is_empty() { "earlier" } else { when.trim() }));
        }
        std::fs::write(ps.state.join("dconf-before-last-install.ini"), dconf::dump("/")?).ctx("dconf dump")
    }

    pub fn packages(&self) -> R<()> {
        ui::step("Packages and the Firefox setting (needs your password)");
        if !self.packages_on {
            ui::warn("skipped (--no-packages): menus of Firefox, Chrome and VS Code may not reach the top bar");
            return Ok(());
        }
        let d = self.distro;
        let mut wanted: Vec<String> = d.desktop_packages().iter().map(|s| s.to_string()).collect();
        if self.major < 48 {
            wanted.extend(d.theme_build_packages().iter().map(|s| s.to_string()));
        }
        if self.opts.terminal {
            wanted.extend(d.terminal_packages().iter().map(|s| s.to_string()));
            // A terminal app macstyle can style, if there is none (Debian's default, Console, cannot be)
            if !sys::have("ptyxis") && !sys::have("gnome-terminal") {
                wanted.push("ptyxis".into());
            }
        }
        let firefox = sys::which("firefox").or_else(|| sys::which("firefox-esr"));
        let mut missing: Vec<String> = wanted.iter().filter(|p| !d.installed(p)).cloned().collect();
        if d.readonly && !missing.is_empty() {
            d.readonly_hint(&missing);
            missing.clear();
        }
        if (!missing.is_empty() || (self.opts.apps && firefox.is_some())) && !crate::distro::sudo_ready() {
            return Err("sudo did not work (wrong password, or this account is not an administrator). Nothing on your desktop has changed yet. Run macstyle install again, or macstyle install --no-packages to skip this step.".into());
        }
        let mut absent = Vec::new();
        if !missing.is_empty() {
            let mut get = Vec::new();
            for p in &missing {
                if d.available(p) { get.push(p.clone()) } else { absent.push(p.clone()) }
            }
            if absent.iter().any(|p| p == "ptyxis") && d.available("gnome-terminal") {
                get.push("gnome-terminal".into());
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
        if let (true, Some(ff)) = (self.opts.apps, firefox) {
            self.firefox_policy(&ff)?;
        }
        Ok(())
    }

    fn firefox_policy(&self, ff: &Path) -> R<()> {
        let ps = self.ps();
        // Debian's Firefox ESR reads its defaults from its own folder; Fedora's, Ubuntu's snap and
        // Mozilla's packages read /etc/firefox/policies.
        let mut policies = ps.firefox_policies.clone();
        if ff.file_name().map(|n| n == "firefox-esr").unwrap_or(false)
            && Path::new("/usr/lib/firefox-esr").is_dir()
            && std::env::var_os("MACSTYLE_FIREFOX_POLICIES").is_none()
        {
            policies = PathBuf::from("/usr/lib/firefox-esr/distribution/policies.json");
        }
        std::fs::write(ps.state.join("firefox-policies-path"), format!("{}\n", policies.display())).ctx("firefox-policies-path")?;
        // Firefox: its menu in the top bar, and GNOME's title bar instead of tabs in the title bar.
        let text = files::read(&policies);
        let mut data: serde_json::Value = if text.trim().is_empty() { serde_json::json!({}) } else { serde_json::from_str(&text).ctx(policies.display())? };
        let prefs = data
            .as_object_mut()
            .ok_or("policies.json is not an object")?
            .entry("policies")
            .or_insert_with(|| serde_json::json!({}))
            .as_object_mut()
            .ok_or("policies is not an object")?
            .entry("Preferences")
            .or_insert_with(|| serde_json::json!({}))
            .as_object_mut()
            .ok_or("Preferences is not an object")?;
        prefs.insert("widget.gtk.global-menu.enabled".into(), serde_json::json!({"Value": true, "Status": "default"}));
        prefs.insert("browser.tabs.inTitlebar".into(), serde_json::json!({"Value": 0, "Status": "default"}));
        let merged = serde_json::to_string_pretty(&data).unwrap() + "\n";
        let (existed, new) = (ps.state.join("firefox-policies-existed"), ps.state.join("firefox-policies-new"));
        if !existed.exists() && !new.exists() {
            if policies.exists() {
                files::mkdir_p(&ps.original.join("files-root"))?;
                std::fs::copy(&policies, ps.original.join("files-root/policies.json")).ctx("policies.json")?;
                files::touch(&existed)?;
            } else {
                files::touch(&new)?;
            }
        }
        let dir = policies.parent().unwrap_or(Path::new("/"));
        sys::quiet("sudo", &[std::ffi::OsStr::new("mkdir"), "-p".as_ref(), dir.as_os_str()]);
        sys::feed("sudo", &[std::ffi::OsStr::new("tee"), policies.as_os_str()], &merged)?;
        sys::quiet("sudo", &[std::ffi::OsStr::new("chmod"), "644".as_ref(), policies.as_os_str()]);
        ui::ok(&format!("Firefox: top-bar menu and system title bar ({})", policies.display()));
        Ok(())
    }

    /// The extensions for this computer, recorded in extensions.list.
    pub fn extensions(&self) -> R<()> {
        ui::step(&format!("GNOME extensions for GNOME {}", self.major));
        let ps = self.ps();
        let major = self.major.to_string();
        let mut got: Vec<String> = Vec::new();
        let mut fetch: Vec<String> = Vec::new();
        let mut dirs: Vec<PathBuf> = Vec::new();
        for base in std::iter::once(self.repo.join("extensions")).chain(self.set.map(|s| self.repo.join(format!("extensions-{s}")))) {
            let mut v: Vec<PathBuf> = std::fs::read_dir(&base).ctx(base.display())?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            v.sort();
            dirs.extend(v);
        }
        for dir in dirs {
            let uuid = dir.file_name().unwrap().to_string_lossy().into_owned();
            if extensions::declares_gnome(&dir, &major) {
                put(&dir, &ps.ext_dir.join(&uuid))?;
                got.push(uuid);
            } else {
                match uuid.as_str() {
                    "dash2dock-motion@unmade.space" => fetch.push("dash2dock-lite@icedman.github.com".into()),
                    "downloads-fan@macstyle.local" | "system-menu@macstyle.local" => {}
                    _ => fetch.push(uuid),
                }
            }
        }
        if self.set.is_none() {
            fetch.extend(
                ["CoverflowAltTab@palatis.blogspot.com", "rounded-window-corners@fxgn", "user-theme@gnome-shell-extensions.gcampax.github.com"]
                    .map(String::from),
            );
        }
        if !fetch.is_empty() {
            ui::info(&format!("downloading the extensions made for GNOME {}: {}", self.major, fetch.join(" ")));
            let tmp = sys::temp_dir("ext")?;
            for uuid in &fetch {
                match extensions::fetch(uuid, &major, &tmp) {
                    extensions::Fetched::Ok => {
                        put(&tmp.join(uuid), &ps.ext_dir.join(uuid))?;
                        got.push(uuid.clone());
                    }
                    extensions::Fetched::None(why) => ui::warn(&format!("{uuid}: {why}")),
                }
            }
            // No magnifying dock for this GNOME: Dash to Dock, set up like a Mac's dock.
            let lite = "dash2dock-lite@icedman.github.com".to_string();
            if fetch.contains(&lite) && !got.contains(&lite) {
                let d2d = "dash-to-dock@micxgx.gmail.com";
                if let extensions::Fetched::Ok = extensions::fetch(d2d, &major, &tmp) {
                    put(&tmp.join(d2d), &ps.ext_dir.join(d2d))?;
                    got.push(d2d.into());
                }
            }
            let _ = files::rm_rf(&tmp);
        }
        files::mkdir_p(&ps.state)?;
        std::fs::write(ps.state.join("extensions.list"), got.iter().map(|u| format!("{u}\n")).collect::<String>()).ctx("extensions.list")?;
        ui::ok(&format!("{} extensions in {}", got.len(), ps.ext_dir.display()));
        Ok(())
    }

    pub fn themes(&self) -> R<()> {
        ui::step("Themes, icons and cursor");
        let ps = self.ps();
        if self.major >= 48 {
            // Built for GNOME 48 and newer (WhiteSur's top-bar theme is the same for all of them)
            for t in ["WhiteSur-Light", "WhiteSur-Dark"] {
                put(&self.repo.join("themes").join(t), &ps.themes_dir.join(t))?;
            }
        } else {
            self.build_whitesur()?;
        }
        keep_original(&ps.themes_dir.join("WhiteSur-Light-soft"))?;
        crate::softtheme::make(&ps.themes_dir.join("WhiteSur-Light"), &ps.themes_dir.join("WhiteSur-Light-soft"), &self.repo.join("lib/map-softer.json"))?;
        mark_installed(&ps.themes_dir.join("WhiteSur-Light-soft"))?;
        ui::ok("WhiteSur Light (soft), WhiteSur Dark");
        shared::icons()?;

        // GTK 4 and libadwaita apps take the theme from this file, in light and dark.
        let gtk4dir = ps.config_home.join("gtk-4.0");
        for f in ["gtk.css", "gtk-dark.css", "assets", "windows-assets"] {
            let p = gtk4dir.join(f);
            if std::fs::symlink_metadata(&p).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
                keep_original(&p)?;
                files::rm_rf(&p)?;
            }
        }
        // GTK 4.20 and newer switch with Dark Style by themselves (CSS media queries). Older GTK 4
        // rejects @media: one marked import, which macstyle darkswitch rewrites.
        let minor = gtk4_minor();
        let light = ps.themes_dir.join("WhiteSur-Light-soft/gtk-4.0/gtk.css");
        let dark = ps.themes_dir.join("WhiteSur-Dark/gtk-4.0/gtk.css");
        let css = if minor >= 20 {
            format!(
                "@media (prefers-color-scheme: light) {{ @import url(\"file://{}\"); }}\n@media (prefers-color-scheme: dark)  {{ @import url(\"file://{}\"); }}\n",
                light.display(),
                dark.display()
            )
        } else {
            format!("@import url(\"file://{}\"); /* macstyle: follows Dark Style */\n", light.display())
        };
        write_file(&gtk4dir.join("gtk.css"), &css)?;
        ui::ok(&format!("GTK 4 apps follow the theme ({}, GTK 4.{minor})", gtk4dir.join("gtk.css").display()));
        Ok(())
    }

    /// Older GNOME: the theme built here by WhiteSur's own installer, for this GNOME version.
    fn build_whitesur(&self) -> R<()> {
        let ps = self.ps();
        ui::info(&format!("building the WhiteSur theme for GNOME {}...", self.major));
        if !sys::have("sassc") {
            return Err(format!("sassc is needed to build the theme for GNOME {} (run without --no-packages).", self.major));
        }
        let url = format!("https://github.com/vinceliuice/WhiteSur-gtk-theme/archive/{WHITESUR_COMMIT}.tar.gz");
        let tmp = sys::temp_dir("whitesur")?;
        let data = net::get(&url).map_err(|e| format!("could not download {url} ({e}). Check the internet connection and run macstyle install again."))?;
        archive::untar_gz(&data, &tmp)?;
        let src = shared::find_dir(&tmp, "WhiteSur-gtk-theme-").ok_or("the WhiteSur download looks wrong")?;
        files::mkdir_p(&ps.themes_dir)?;
        for d in whitesur_dirs(&ps.themes_dir) {
            keep_original(&d)?;
        }
        // WhiteSur hides the cursor with setterm for its progress animation; without a terminal
        // setterm fails and WhiteSur stops. A setterm that does nothing:
        let bin = shared::stand_ins(&tmp, &["setterm"])?;
        let log = tmp.join("build.log");
        let dest = ps.themes_dir.to_string_lossy().into_owned();
        if !shared::run_upstream(&src, "./install.sh", &["-d", &dest, "-c", "light", "-c", "dark", "-o", "normal"], &shared::path_with(&bin), &log) {
            shared::tail(&log, 20);
            return Err("the WhiteSur theme did not build (see above).".into());
        }
        for t in ["WhiteSur-Light", "WhiteSur-Dark"] {
            if !ps.themes_dir.join(t).is_dir() {
                return Err(format!("the WhiteSur build made no {t} theme."));
            }
        }
        for d in whitesur_dirs(&ps.themes_dir) {
            mark_installed(&d)?;
        }
        let _ = files::rm_rf(&tmp);
        Ok(())
    }

    pub fn wallpapers(&self) -> R<()> {
        ui::step("Wallpapers (day and night)");
        let ps = self.ps();
        let list = ps.data_home.join("gnome-background-properties").join(format!("{NAME}.xml"));
        keep_original(&ps.wall_dir)?;
        files::mkdir_p(&ps.wall_dir)?;
        mark_installed(&ps.wall_dir)?;
        let mut xml = String::new();
        for (file, title) in WALLPAPERS {
            for side in ["l", "d"] {
                let f = format!("{file}-{side}.jpg");
                std::fs::copy(self.repo.join("wallpapers").join(&f), ps.wall_dir.join(&f)).ctx(&f)?;
            }
            xml += &format!(
                "  <wallpaper deleted=\"false\">\n    <name>{title}</name>\n    <filename>{w}/{file}-l.jpg</filename>\n    <filename-dark>{w}/{file}-d.jpg</filename-dark>\n    <options>zoom</options>\n    <shade_type>solid</shade_type>\n    <pcolor>#1c3b5a</pcolor>\n    <scolor>#000000</scolor>\n  </wallpaper>\n",
                w = ps.wall_dir.display()
            );
        }
        std::fs::copy(self.repo.join("wallpapers/CREDITS.txt"), ps.wall_dir.join("CREDITS.txt")).ctx("CREDITS.txt")?;
        if list.is_file() {
            // pictures listed there before, other than ours, stay in the list
            let others = others_in_list(&files::read(&list), &ps.wall_dir);
            xml += &others;
            if !xml.is_empty() && !xml.ends_with('\n') {
                xml.push('\n');
            }
        }
        write_file(&list, &format!("<?xml version=\"1.0\"?>\n<!DOCTYPE wallpapers SYSTEM \"gnome-wp-list.dtd\">\n<wallpapers>\n{xml}</wallpapers>\n"))?;
        // A run after an update keeps the pair you picked from ours (or the dynamic one).
        let current = gget("org.gnome.desktop.background", "picture-uri");
        let prefix = format!("'file://{}/", ps.wall_dir.display());
        let cur_file = current.trim_matches('\'').trim_start_matches("file://").to_string();
        if current.starts_with(&prefix) && (current.ends_with("-l.jpg'") || current.ends_with(".xml'")) && Path::new(&cur_file).is_file() {
            ui::ok("six day-and-night pairs (Settings > Appearance), your choice kept");
            return Ok(());
        }
        let pick = WALLPAPERS.iter().find(|(f, _)| *f == self.cfg.wallpaper).map(|(f, _)| *f).unwrap_or(DEFAULT_WALLPAPER);
        gset("org.gnome.desktop.background", "picture-uri", &format!("file://{}/{pick}-l.jpg", ps.wall_dir.display()))?;
        gset("org.gnome.desktop.background", "picture-uri-dark", &format!("file://{}/{pick}-d.jpg", ps.wall_dir.display()))?;
        gset("org.gnome.desktop.background", "picture-options", "zoom")?;
        let title = WALLPAPERS.iter().find(|(f, _)| *f == pick).map(|(_, t)| *t).unwrap_or("Mountain");
        ui::ok(&format!("six day-and-night pairs (Settings > Appearance), \"{title}\" set"));
        Ok(())
    }

    fn launcher(&self) -> R<()> {
        let ps = self.ps();
        let prog = paths::program();
        let p = prog.display();
        write_file(
            &ps.apps_dir.join("downloads-folder.desktop"),
            &format!(
                "[Desktop Entry]\nType=Application\nName=Downloads\nComment=Show the newest downloads; opens the Downloads folder when the Downloads Fan extension is off\nIcon=folder-download\nExec=\"{p}\" downloads toggle\nTerminal=false\nStartupNotify=false\nCategories=Utility;\nActions=folder;latest;reveal;\n\n[Desktop Action folder]\nName=Open Downloads Folder\nExec=\"{p}\" downloads open-folder\n\n[Desktop Action latest]\nName=Open Most Recent Download\nExec=\"{p}\" downloads open-latest\n\n[Desktop Action reveal]\nName=Show Most Recent in Files\nExec=\"{p}\" downloads reveal-latest\n"
            ),
        )
    }

    /// The dock this install uses: the first of these it put in place.
    pub fn chosen_dock() -> Option<String> {
        let list = files::read(&paths::get().state.join("extensions.list"));
        ["dash2dock-motion@unmade.space", "dash2dock-lite@icedman.github.com", "dash-to-dock@micxgx.gmail.com"]
            .iter()
            .find(|d| list.lines().any(|l| l == **d))
            .map(|d| d.to_string())
    }

    pub fn settings(&self) -> R<()> {
        ui::step("Settings");
        let ps = self.ps();
        dconf::load("/", &files::read(&self.repo.join("settings/extensions.dconf")))?;
        // The top bar's menu shows this distribution's logo
        let logo = self
            .distro
            .logo_icon(&[Path::new("/usr/share/icons"), Path::new("/usr/share/pixmaps"), &ps.icons_dir])
            .unwrap_or_else(|| "start-here-symbolic".into());
        dconf::write("/org/gnome/shell/extensions/appmenu/menu-icon", &dconf::quote(&logo))?;
        let dock = Self::chosen_dock();
        if dock.as_deref() == Some("dash-to-dock@micxgx.gmail.com") {
            dconf::load("/org/gnome/shell/extensions/dash-to-dock/", &files::read(&self.repo.join("settings/dash-to-dock.dconf")))?;
        }
        ui::ok(&format!("settings of the extensions (dock: {})", dock.as_deref().unwrap_or("none")));
        gset("org.gnome.desktop.interface", "gtk-theme", "WhiteSur-Light-soft")?;
        // macstyle darkswitch reads this file to know which icons to switch between
        let frosted_flag = ps.state.join("frosted-icons");
        if self.cfg.frosted() {
            files::touch(&frosted_flag)?;
            gset("org.gnome.desktop.interface", "icon-theme", "MacTahoe-Frosted-Light")?;
        } else {
            let _ = std::fs::remove_file(&frosted_flag);
            gset("org.gnome.desktop.interface", "icon-theme", "MacTahoe-light")?;
        }
        gset("org.gnome.desktop.interface", "cursor-theme", "MacTahoe-light")?;
        gset("org.gnome.desktop.wm.preferences", "button-layout", "close,minimize,maximize:appmenu")?;
        gset("org.gnome.mutter", "workspaces-only-on-primary", "false")?;
        if features::has_font_family("SF Pro Display") {
            gset("org.gnome.desktop.interface", "font-name", "SF Pro Display 11")?;
            ui::ok("font: SF Pro Display (found on this computer)");
        }
        ui::ok("window buttons on the left, themes, icons and cursor");
        self.launcher()?;
        let uuids: Vec<String> = files::read(&ps.state.join("extensions.list")).lines().filter(|l| !l.is_empty()).map(String::from).collect();
        let mut enable = uuids.clone();
        enable.extend(self.distro.package_extensions().iter().map(|s| s.to_string()));
        let conflicts: Vec<String> = CONFLICTING_EXTENSIONS.iter().filter(|c| Some(c.to_string()) != dock).map(|s| s.to_string()).collect();
        gset("org.gnome.shell", "disable-user-extensions", "false")?;
        dconf::enable_extensions(&enable, &conflicts)?;
        let pinned = ps.state.join("downloads-pinned");
        if !pinned.exists() {
            // once: if you unpin it, it stays unpinned
            dconf::add_favorite("downloads-folder.desktop")?;
            files::touch(&pinned)?;
        }
        ui::ok("extensions switched on (they start at your next login); Downloads is in the dock unless you unpinned it");
        Ok(())
    }

    pub fn apps(&self) -> R<()> {
        ui::step("Apps: VS Code, Chrome, Firefox and other Chromium or Electron apps");
        if !self.opts.apps {
            ui::warn("skipped (--no-apps)");
            return Ok(());
        }
        let ps = self.ps();
        // Chromium browsers and Electron apps as X11 clients with GNOME's title bar: their menus go
        // to the top bar and the window buttons follow Unite. The service does this again for
        // every app installed later.
        if let Err(e) = crate::appfollow::run(&["--from-install".to_string()]) {
            ui::warn(&format!("macstyle appfollow reported a problem: {e}"));
        }
        if sys::is_exec(Path::new("/usr/bin/code")) {
            // "code" typed in a terminal starts VS Code the same way.
            write_file(
                &ps.bin_dir.join("code"),
                "#!/bin/sh\n# VS Code as an X11 client, like its launcher (macstyle): the top bar shows its menu.\nexec /usr/bin/code --ozone-platform=x11 \"$@\"\n",
            )?;
            files::chmod(&ps.bin_dir.join("code"), 0o755)?;
        }
        crate::vscode::apply(&ps.state, self.opts.terminal)?;
        // Firefox as packaged by Fedora, Mozilla, Debian (ESR) and Ubuntu (snap)
        for ff in [
            "/usr/share/applications/org.mozilla.firefox.desktop",
            "/usr/share/applications/firefox.desktop",
            "/usr/share/applications/firefox-esr.desktop",
            "/var/lib/snapd/desktop/applications/firefox_firefox.desktop",
        ] {
            let ff = Path::new(ff);
            if !ff.is_file() {
                continue;
            }
            let src = files::read(ff);
            let mut text = format!(
                "# macstyle: copy of {} with MOZ_ENABLE_WAYLAND=0,\n# so Firefox runs as an X11 client and its menu and window buttons go to the top bar.\n",
                ff.display()
            );
            for line in src.split_inclusive('\n') {
                match line.strip_prefix("Exec=") {
                    Some(rest) => text += &format!("Exec=env MOZ_ENABLE_WAYLAND=0 {rest}"),
                    None => text += line,
                }
            }
            if !text.ends_with('\n') {
                text.push('\n');
            }
            let name = ff.file_name().unwrap();
            write_file(&ps.apps_dir.join(name), &text)?;
            ui::ok(&format!("Firefox launcher ({})", name.to_string_lossy()));
        }
        sys::quiet("update-desktop-database", &["-q", &ps.apps_dir.to_string_lossy()]);
        ui::ok("apps done; an app that is open now changes the next time you start it");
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
        let ps = self.ps();
        let palette_dest = ps.data_home.join("org.gnome.Ptyxis/palettes/macstyle.palette");
        if Path::new("/usr/share/glib-2.0/schemas/org.gnome.Ptyxis.gschema.xml").is_file() {
            // Ptyxis: our colours (light and dark), the font, a see-through background.
            put(&self.repo.join("terminal/macstyle.palette"), &palette_dest)?;
            let mut uuid = gget("org.gnome.Ptyxis", "default-profile-uuid").trim_matches('\'').to_string();
            if uuid.is_empty() {
                uuid = dconf::parse_strv(&gget("org.gnome.Ptyxis", "profile-uuids")).into_iter().find(|u| u.len() == 32).unwrap_or_default();
            }
            if uuid.is_empty() {
                // Ptyxis has not been opened yet: make its first profile
                uuid = sys::random_hex();
                gset("org.gnome.Ptyxis", "profile-uuids", &format!("['{uuid}']"))?;
            }
            gset("org.gnome.Ptyxis", "default-profile-uuid", &uuid)?;
            std::fs::write(ps.state.join("ptyxis-profile"), format!("{uuid}\n")).ctx("ptyxis-profile")?;
            let profile = format!("org.gnome.Ptyxis.Profile:/org/gnome/Ptyxis/Profiles/{uuid}/");
            gset("org.gnome.Ptyxis", "use-system-font", "false")?;
            gset("org.gnome.Ptyxis", "font-name", "JetBrainsMono Nerd Font 11")?;
            gset("org.gnome.Ptyxis", "interface-style", "system")?;
            gset(&profile, "palette", "macstyle")?;
            gset(&profile, "opacity", "0.88")?;
            if !shared::login_is_zsh() {
                // the login shell stays; the terminal app runs zsh
                gset(&profile, "use-custom-command", "true")?;
                gset(&profile, "custom-command", "zsh")?;
            }
            // Blur my Shell blurs the desktop behind Ptyxis; the window stays opaque, so text is sharp.
            let blur = "/org/gnome/shell/extensions/blur-my-shell/applications";
            dconf::add_to_list(&format!("{blur}/whitelist"), "org.gnome.Ptyxis")?;
            dconf::write(&format!("{blur}/blur"), "true")?;
            dconf::write(&format!("{blur}/opacity"), "255")?;
            dconf::write(&format!("{blur}/dynamic-opacity"), "false")?;
            ui::ok("Ptyxis: macstyle colours in light and dark, the font, see-through with blur");
        } else if sys::have("gnome-terminal") {
            let mut guuid = gget("org.gnome.Terminal.ProfilesList", "default").trim_matches('\'').to_string();
            if guuid.is_empty() {
                guuid = sys::random_uuid();
                gset("org.gnome.Terminal.ProfilesList", "list", &format!("['{guuid}']"))?;
                gset("org.gnome.Terminal.ProfilesList", "default", &guuid)?;
            }
            std::fs::write(ps.state.join("gnome-terminal-profile"), format!("{guuid}\n")).ctx("gnome-terminal-profile")?;
            let gp = format!("/org/gnome/terminal/legacy/profiles:/:{guuid}");
            // the palette file stays installed, for macstyle darkswitch
            put(&self.repo.join("terminal/macstyle.palette"), &palette_dest)?;
            crate::palette::gterm_apply(&self.repo.join("terminal/macstyle.palette"), &gp, None)?;
            dconf::write(&format!("{gp}/use-system-font"), "false")?;
            dconf::write(&format!("{gp}/font"), "'JetBrainsMono Nerd Font 11'")?;
            dconf::write(&format!("{gp}/use-transparent-background"), "true")?;
            dconf::write(&format!("{gp}/background-transparency-percent"), "8")?;
            if !shared::login_is_zsh() {
                dconf::write(&format!("{gp}/use-custom-command"), "true")?;
                dconf::write(&format!("{gp}/custom-command"), "'zsh'")?;
            }
            ui::ok("GNOME Terminal: macstyle colours (follow Dark Style), the font, zsh, see-through");
        } else {
            ui::warn("no Ptyxis or GNOME Terminal here: zsh and the prompt are set up, the terminal colours are not");
        }
        Ok(())
    }

    pub fn finish(&self) {
        ui::step("Done");
        let log = crate::install::log_path();
        ui::say("    Log out and log back in to finish: GNOME starts new extensions only at login.\n");
        ui::say("    After that:");
        ui::say("      - Dark Style (Quick Settings) switches everything, wallpaper included.");
        if self.cfg.auto_dark {
            ui::say("        It also switches by itself at sunset and sunrise (macstyle dark manual turns that off).");
        }
        ui::say("      - Maximize a window: its buttons and its menu move to the top bar.");
        ui::say("      - Click Downloads in the dock to fan out your newest files.");
        ui::say("      - Open Terminal: zsh with the round pills prompt (open a new one to see it).");
        if self.cfg.shortcuts {
            ui::say("      - Mac shortcuts: Super+Space search, Super+Q quit, Shift+Super+4 screenshot,");
            ui::say("        Ctrl+Shift+Esc Activity Monitor (macstyle shortcuts lists them all).");
        }
        ui::say("");
        ui::say("    Change things later:  macstyle config");
        ui::say("    Check everything:     macstyle doctor");
        ui::say("    Undo everything:      macstyle uninstall");
        ui::say(&format!("    Log of this run:      {}", log.display()));
        if !self.opts.from_update && ui::ask("Log out now? [y/N]", false) {
            sys::quiet("gnome-session-quit", &["--logout"]);
        }
    }
}

fn whitesur_dirs(themes: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(themes)
        .map(|rd| rd.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("WhiteSur")).map(|e| e.path()).collect())
        .unwrap_or_default();
    v.sort();
    v
}

/// The <wallpaper> entries of an existing list that are not the ones macstyle ships.
pub fn others_in_list(text: &str, wall_dir: &Path) -> String {
    let entry = regex::Regex::new(r"(?s)[ \t]*<wallpaper\b.*?</wallpaper>").unwrap();
    let file = regex::Regex::new(r"<filename(?:-dark)?>(.*?)</filename").unwrap();
    let shipped = regex::Regex::new(r"/(mountain|sub-arctic|coast|waterfall|orionids|nuvole)-[ld]\.jpg$").unwrap();
    let ours = format!("{}/", wall_dir.display().to_string().trim_end_matches('/'));
    let mut out = String::new();
    for m in entry.find_iter(text) {
        let files: Vec<String> = file.captures_iter(m.as_str()).map(|c| c[1].to_string()).collect();
        if !files.is_empty() && files.iter().all(|f| f.starts_with(&ours) && shipped.is_match(f)) {
            continue;
        }
        out += m.as_str();
        out.push('\n');
    }
    out
}

/// GTK 4's minor version (4.N), from its library's file name.
pub fn gtk4_minor() -> u32 {
    fn find(dir: &Path, depth: usize) -> Option<String> {
        if depth > 6 {
            return None;
        }
        let rd = std::fs::read_dir(dir).ok()?;
        let mut subdirs = Vec::new();
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("libgtk-4.so.1.") {
                return Some(name);
            }
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                subdirs.push(e.path());
            }
        }
        subdirs.into_iter().find_map(|d| find(&d, depth + 1))
    }
    let name = find(Path::new("/usr/lib"), 0).or_else(|| find(Path::new("/usr/lib64"), 0)).unwrap_or_default();
    let re = regex::Regex::new(r"libgtk-4\.so\.1\.([0-9]+)\.").unwrap();
    re.captures(&name).and_then(|c| c[1].parse::<u32>().ok()).map(|n| n / 100).unwrap_or(0)
}

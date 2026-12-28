//! Fonts, the cursor, wallpapers, the taskbar and accent colour, File Explorer, sounds, the lock screen.
use crate::store::Store;
use crate::sys::{self, Ctx, Res};
use crate::{archive, assets, lockscreen, reg, text, ui};

const FONT_NERD: &str = "https://github.com/ryanoasis/nerd-fonts/releases/download/v3.5.1/JetBrainsMono.zip";
const FONT_INTER: &str = "https://github.com/rsms/inter/releases/download/v4.1/Inter-4.1.zip";
const CURSOR: &str = "https://github.com/ful1e5/apple_cursor/releases/download/v2.0.1/macOS-Windows.zip";
pub const DEFAULT_WALLPAPER: &str = "mountain";

pub fn fonts(st: &Store) -> Res {
    let dir = sys::localappdata().join(r"Microsoft\Windows\Fonts");
    std::fs::create_dir_all(&dir).ctx(&dir.display().to_string())?;
    let tmp = sys::temp_dir()?;
    let r = (|| -> Res {
        let sets: [(&str, &[&str]); 2] = [
            (FONT_INTER, &["InterVariable.ttf", "InterVariable-Italic.ttf"]),
            (FONT_NERD, &["JetBrainsMonoNerdFont-Regular.ttf", "JetBrainsMonoNerdFont-Bold.ttf", "JetBrainsMonoNerdFont-Italic.ttf", "JetBrainsMonoNerdFont-BoldItalic.ttf"]),
        ];
        for (url, names) in sets {
            let zip = tmp.join(url.rsplit('/').next().unwrap());
            sys::download(url, &zip)?;
            for name in names {
                let dest = dir.join(name);
                if !dest.exists() {
                    if !archive::extract_named(&zip, name, &dest)? { ui::warn(&format!("{name} is not in {url}")); continue; }
                    st.add_installed_path(&dest);
                }
                let stem = name.trim_end_matches(".ttf").replace('-', " ");
                st.set_str(r"HKCU:\Software\Microsoft\Windows NT\CurrentVersion\Fonts", &format!("{stem} (TrueType)"), dest.display().to_string())?;
                sys::add_font(&dest);
            }
        }
        Ok(())
    })();
    let _ = sys::remove(&tmp);
    r?;
    sys::fonts_changed();
    ui::ok("Inter and JetBrainsMono Nerd Font (for you only, no administrator needed)");
    Ok(())
}

pub fn cursor(st: &Store) -> Res {
    let dest = st.path("cursors");
    if !dest.join("Pointer.cur").exists() {
        let tmp = sys::temp_dir()?;
        let r = sys::download(CURSOR, &tmp.join("cursor.zip")).and_then(|_| archive::extract_folder(&tmp.join("cursor.zip"), "macOS-Regular-Windows", &dest));
        let _ = sys::remove(&tmp);
        if r? == 0 { return Err("the cursor download had no macOS-Regular-Windows folder".into()); }
    }
    let key = r"HKCU:\Control Panel\Cursors";
    st.set_str(key, "", "macOS (macstyle)")?;
    for (k, f) in [
        ("Arrow", "Pointer.cur"), ("Help", "Help.cur"), ("AppStarting", "Work.ani"), ("Wait", "Busy.ani"),
        ("Crosshair", "Cross.cur"), ("IBeam", "Text.cur"), ("NWPen", "Handwriting.cur"), ("No", "Unavailiable.cur"),
        ("SizeNS", "Vert.cur"), ("SizeWE", "Horz.cur"), ("SizeNWSE", "Dng1.cur"), ("SizeNESW", "Dng2.cur"),
        ("SizeAll", "Move.cur"), ("UpArrow", "Alternate.cur"), ("Hand", "Link.cur"), ("Pin", "Pin.cur"), ("Person", "Person.cur"),
    ] {
        st.set_reg(key, k, reg::Val::Expand(dest.join(f).display().to_string()))?;
    }
    st.set_dword(key, "Scheme Source", 1)?;
    sys::reload_cursors();
    ui::ok("macOS cursor (by ful1e5, apple_cursor)");
    Ok(())
}

pub fn wallpapers(st: &Store) -> Res {
    let dest = st.path("wallpapers");
    assets::extract("wallpapers", &dest).ctx("wallpapers")?;
    let cfg = st.path("config.json");
    if !cfg.exists() { text::write_json(&cfg, &serde_json::json!({ "wallpaper": DEFAULT_WALLPAPER })).ctx("config.json")?; }
    st.set_str(r"HKCU:\Control Panel\Desktop", "WallpaperStyle", "10")?;   // fill
    st.set_str(r"HKCU:\Control Panel\Desktop", "TileWallpaper", "0")?;
    st.save_reg(r"HKCU:\Control Panel\Desktop", "WallPaper")?;
    // The watcher picks the day or night picture now and whenever dark mode changes; it sleeps
    // until Windows reports the change (no CPU while waiting)
    crate::darkswitch::apply_once(st);
    let bin = crate::deploy::bin_path(st, "macstyle-darkswitch.exe");
    let lnk = sys::startup().join("macstyle dark mode.lnk");
    crate::shell::create_shortcut(&lnk, &crate::shell::Shortcut { target: &bin, args: "darkswitch", description: "macstyle: wallpapers that follow dark mode", minimized: true })?;
    st.add_installed_path(&lnk);
    sys::start(&bin, "darkswitch")?;
    ui::ok(&format!("six day-and-night pairs in {}; \"{DEFAULT_WALLPAPER}\" set", dest.display()));
    Ok(())
}

pub fn desktop(st: &Store) -> Res {
    let adv = r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
    if sys::os_build() >= 22000 { st.set_dword(adv, "TaskbarAl", 1)?; }   // taskbar icons in the middle, like a dock
    // Accent colour: the macOS blue (ABGR), on title bars and the Start menu off
    let dwm = r"HKCU:\Software\Microsoft\Windows\DWM";
    st.set_dword(dwm, "AccentColor", 0xFFFF840A)?;
    st.set_dword(dwm, "ColorizationColor", 0xC40A84FF)?;
    st.set_dword(r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent", "AccentColorMenu", 0xFFFF840A)?;
    ui::ok("taskbar centred, accent colour blue");
    Ok(())
}

pub fn finder(st: &Store) -> Res {
    let adv = r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
    st.set_dword(adv, "HideFileExt", 1)?;                    // names without .docx, .jpg, as in Finder
    st.set_dword(adv, "ShowStatusBar", 0)?;
    st.set_dword(adv, "AutoCheckSelect", 0)?;                // no tick boxes on files
    st.set_dword(adv, "UseCompactMode", 0)?;
    st.set_dword(adv, "ShowSyncProviderNotifications", 0)?;  // no OneDrive banners in the window
    // Gallery out of the sidebar; Home stays: its recent files are Finder's Recents
    st.set_dword(r"HKCU:\Software\Classes\CLSID\{e88865ea-0e1c-4e20-9aa6-edcd0212c87c}", "System.IsPinnedToNameSpaceTree", 0)?;
    ui::ok("file extensions hidden, no status bar or tick boxes, Gallery out of the sidebar");
    Ok(())
}

/// macOS plays a sound for notifications and alerts, not for every click, folder or device. Every
/// other event of the current sound scheme is set to no sound (each one is saved first).
pub fn quiet_sounds(st: &Store) -> Res {
    let keep = [".Default", "SystemAsterisk", "SystemExclamation", "SystemHand", "CriticalBatteryAlarm", "LowBatteryAlarm"];
    let base = r"HKCU:\AppEvents\Schemes\Apps";
    let mut n = 0;
    for app in reg::subkeys(base) {
        for ev in reg::subkeys(&format!(r"{base}\{app}")) {
            if keep.contains(&ev.as_str()) || ev.starts_with("Notification") { continue; }
            let cur = format!(r"{base}\{app}\{ev}\.Current");
            if !reg::key_exists(&cur) { continue; }
            if reg::get_string(&cur, "").unwrap_or_default().is_empty() { continue; }
            st.set_reg(&cur, "", reg::Val::Expand(String::new()))?;
            n += 1;
        }
    }
    if n > 0 { ui::ok(&format!("{n} event sounds off; notifications and alerts keep theirs")); }
    else { ui::ok("event sounds already off; notifications and alerts keep theirs"); }
    Ok(())
}

pub fn lock_screen(st: &Store) {
    let pic = st.path(&format!(r"wallpapers\{DEFAULT_WALLPAPER}-l.jpg"));
    if !pic.exists() { ui::warn("no wallpaper to use: skipped"); return; }
    let cdm = r"HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager";
    let r = (|| -> Res {
        let none = st.orig("lockscreen-none.txt");
        if lockscreen::saved(&st.original).is_none() && !none.exists() {
            let (saved, why) = match lockscreen::save(&st.orig("lockscreen")) { Ok(s) => (s, None), Err(e) => (None, Some(e)) };
            if saved.is_none() {
                // Some Windows 11 builds do not hand the picture over. With Windows Spotlight on (the
                // default) nothing is lost: the uninstall switches Spotlight back on. A picture of
                // your own that cannot be kept is left where it is.
                if why.is_some() && reg::get_dword(cdm, "RotatingLockScreenEnabled") == Some(0) {
                    ui::warn("your own lock screen picture could not be saved for the uninstall, so it stays as it is");
                    return Ok(());
                }
                text::write(&none, if why.is_some() { "spotlight" } else { "none" }).ctx("lockscreen-none.txt")?;
            }
        }
        // Windows Spotlight would replace it with its own pictures
        st.set_dword(cdm, "RotatingLockScreenEnabled", 0)?;
        st.set_dword(cdm, "RotatingLockScreenOverlayEnabled", 0)?;
        lockscreen::set(&pic)?;
        ui::ok(&format!("{DEFAULT_WALLPAPER} picture on the lock screen"));
        Ok(())
    })();
    if let Err(e) = r { ui::warn(&format!("the lock screen picture could not be set here: {e}")); }
}


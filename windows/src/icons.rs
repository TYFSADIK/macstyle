//! macOS icons (MacTahoe, GPL-3.0): desktop icons, folders, shortcuts and the dock.
use crate::shell::{self, StartApp};
use crate::store::Store;
use crate::sys::{self, Ctx, Res};
use crate::{seelen, text, ui};
use regex::Regex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Start menu or shortcut name (regular expression, any case) -> icon in windows\icons
const APP_ICONS: &[(&str, &str)] = &[
    ("^Google Chrome$", "chrome"), ("^Microsoft Edge$", "edge"), ("Firefox", "firefox"), ("^Brave", "brave"),
    ("^Opera", "opera"), ("^Visual Studio Code", "vscode"), ("^(Windows )?Terminal$", "terminal"),
    ("^(Windows )?PowerShell", "terminal"), ("^Command Prompt$", "terminal"), ("^File Explorer$", "finder"),
    ("^Settings$", "settings"), ("^Control Panel$", "control-panel"), ("^(Microsoft )?Teams", "teams"),
    ("^Outlook", "outlook"), ("^Word$", "word"), ("^Excel$", "excel"), ("^PowerPoint$", "powerpoint"),
    ("^OneNote", "onenote"), ("^Notepad", "notepad"), ("^Calculator$", "calculator"), ("^Photos$", "photos"),
    ("^Snipping Tool$", "screenshot"), ("^Calendar$", "calendar"), ("^Mail$", "mail"),
    ("^(Clock|Alarms)", "clock"), ("^Microsoft Store$", "store"), ("^Camera$", "camera"),
    ("^Task Manager$", "task-manager"), ("^Paint$", "paint"), ("^(MSN )?Weather$", "weather"), ("^Maps$", "maps"),
    ("^Spotify", "spotify"), ("^Discord", "discord"), ("^Slack", "slack"), ("^Zoom", "zoom"),
    ("^WhatsApp", "whatsapp"), ("^Telegram", "telegram"), ("^Steam$", "steam"), ("^VLC", "vlc"),
    ("^OBS", "obs"), ("^GIMP", "gimp"), ("^Postman", "postman"), ("^GitHub Desktop", "github-desktop"),
    ("^(Adobe )?Acrobat", "acrobat"), ("^AnyDesk", "anydesk"), ("^TeamViewer", "teamviewer"),
    ("^KeePassXC", "keepassxc"), ("^1Password", "1password"), ("^Bitwarden", "bitwarden"), ("^Notion", "notion"),
    ("^Obsidian", "obsidian"), ("^FileZilla", "filezilla"), ("^PuTTY", "putty"), ("^Wireshark", "wireshark"),
    ("^Docker Desktop", "docker"), ("VirtualBox", "virtualbox"), ("^VMware Workstation", "vmware"),
    ("^7-Zip", "7zip"), ("^FortiClient", "forticlient"), ("^Cisco (Secure Client|AnyConnect)", "cisco-vpn"),
    ("^PyCharm", "pycharm"), ("^IntelliJ", "intellij"), ("^Sublime Text", "sublime"), ("^Python", "python"),
    ("^Git (Bash|CMD|GUI)", "git"), ("^Remote Desktop Connection$", "remote-desktop"),
];

pub fn icon_for(name: &str) -> Option<&'static str> {
    static RE: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    let list = RE.get_or_init(|| APP_ICONS.iter().map(|(p, i)| (Regex::new(&format!("(?i){p}")).unwrap(), *i)).collect());
    list.iter().find(|(r, _)| r.is_match(name)).map(|(_, i)| *i)
}

/// A folder's desktop.ini with its icon set: the [.ShellClassInfo] section gets IconResource,
/// any older IconResource, IconFile or IconIndex there goes, everything else stays
pub fn desktop_ini_with_icon(old: &[String], icon: &str) -> Vec<String> {
    let section = Regex::new(r"^\s*\[").unwrap();
    let ours = Regex::new(r"(?i)^\s*\[\.ShellClassInfo\]").unwrap();
    let iconline = Regex::new(r"(?i)^\s*(IconResource|IconFile|IconIndex)\s*=").unwrap();
    let mut out = Vec::new();
    let (mut in_section, mut done) = (false, false);
    for l in old {
        if section.is_match(l) {
            if in_section && !done { out.push(format!("IconResource={icon},0")); done = true; }
            in_section = ours.is_match(l);
        } else if in_section && iconline.is_match(l) { continue; }
        out.push(l.clone());
    }
    if !done {
        if !in_section { out.push("[.ShellClassInfo]".into()); }
        out.push(format!("IconResource={icon},0"));
    }
    out
}

pub fn set_folder_icon(st: &Store, folder: &Path, icon: &Path) -> Res {
    // A folder's own icon lives in its hidden desktop.ini ([.ShellClassInfo] IconResource=...)
    let ini = folder.join("desktop.ini");
    st.save_file(&ini)?;
    let mut lines = Vec::new();
    if ini.exists() {
        lines = text::read(&ini).unwrap_or_default().lines().map(|l| l.trim_end_matches('\r').to_string()).collect();
        let _ = sys::set_attrs(&ini, sys::A_NORMAL);
    }
    let out = desktop_ini_with_icon(&lines, &icon.display().to_string());
    text::write_utf16(&ini, &(out.join("\r\n") + "\r\n")).ctx(&ini.display().to_string())?;
    sys::set_attrs(&ini, sys::A_HIDDEN | sys::A_SYSTEM)?;
    // Explorer reads desktop.ini only in read-only or system folders
    let a = sys::attrs(folder).unwrap_or(0);
    if a & (sys::A_READONLY | sys::A_SYSTEM) == 0 {
        sys::set_attrs(folder, a | sys::A_READONLY)?;
        let f = st.orig("readonly-folders.txt");
        let mut l = text::lines(&f);
        l.push(folder.display().to_string());
        let _ = text::write(&f, &(l.join("\r\n") + "\r\n"));   // cleared again by the uninstall
    }
    Ok(())
}

/// Windows 11 draws a folder that has files in it from its contents (the yellow folder with a
/// page), ignoring the folder icon set for the whole computer: only a folder's own icon wins over
/// that. So the folders you see (on the desktop and directly in your folders) get their own.
/// Folders with an icon of their own already, hidden or system folders and links are left alone.
fn set_content_folder_icons(st: &Store, parents: &[PathBuf], icon: &Path, max: usize) -> usize {
    let own = Regex::new(r"(?im)^\s*(IconResource|IconFile)\s*=").unwrap();
    let mut n = 0;
    for parent in parents {
        let Ok(rd) = std::fs::read_dir(parent) else { continue };
        let mut dirs: Vec<_> = rd.flatten().filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false)).collect();
        dirs.sort_by_key(|e| e.file_name());
        for d in dirs {
            if n >= max { return n; }
            let p = d.path();
            if d.file_name().to_string_lossy().starts_with('.') { continue; }
            let a = sys::attrs(&p).unwrap_or(0);
            if a & (sys::A_HIDDEN | sys::A_SYSTEM | sys::A_REPARSE) != 0 { continue; }
            let ini = p.join("desktop.ini");
            if ini.exists() && own.is_match(&text::read(&ini).unwrap_or_default()) { continue; }
            if set_folder_icon(st, &p, icon).is_ok() { n += 1; }
        }
    }
    n
}

/// Shortcuts (Start menu, desktop, taskbar pins) whose name is in APP_ICONS get the macOS icon
pub fn set_shortcut_icons(st: &Store, dirs: &[PathBuf], ico: &Path) -> usize {
    let mut n = 0;
    let mut stack: Vec<PathBuf> = dirs.iter().filter(|d| d.exists()).cloned().collect();
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) { stack.push(p); continue; }
            if !p.extension().map(|x| x.eq_ignore_ascii_case("lnk")).unwrap_or(false) { continue; }
            let base = p.file_stem().unwrap().to_string_lossy().to_string();
            let Some(icon) = icon_for(&base) else { continue };
            let want_file = ico.join(format!("{icon}.ico"));
            let want = format!("{},0", want_file.display());
            if shell::shortcut_icon(&p).map(|c| c.eq_ignore_ascii_case(&want)).unwrap_or(false) { continue; }
            // Some shared shortcuts belong to Windows itself and cannot be changed: leave them
            if std::fs::OpenOptions::new().read(true).write(true).open(&p).is_err() { continue; }
            if let Err(e) = st.save_file(&p).and_then(|_| shell::set_shortcut_icon(&p, &want_file)) { ui::warn(&format!("{}: {e}", p.display())); continue; }
            n += 1;
        }
    }
    n
}

/// An icon pack for the Seelen UI dock, switched on in its settings
fn install_seelen_icons(st: &Store, svg: &Path, apps: &[StartApp]) -> Res {
    if !seelen::present(apps) { ui::warn("Seelen UI is not installed: dock icons skipped"); return Ok(()); }
    let pack = seelen::root().join(r"iconpacks\macstyle");
    sys::copy_any(svg, &pack.join("icons")).ctx("dock icons")?;
    st.add_installed_path(&pack);

    let mut entries: Vec<Value> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut add = |kind: &str, value: &str, icon: &str| {
        if value.is_empty() || !seen.insert(format!("{kind}|{}", value.to_lowercase())) { return; }
        let mut e = serde_json::Map::new();
        e.insert("type".into(), json!("unique"));
        e.insert(kind.into(), json!(value));
        e.insert("icon".into(), json!({ "base": format!("icons/{icon}.svg") }));
        entries.push(Value::Object(e));
    };
    for a in apps {
        let Some(icon) = icon_for(&a.name) else { continue };
        match a.file() { Some(f) => add("path", &f.display().to_string(), icon), None => add("umid", &a.id, icon) }
    }
    let menus = [sys::appdata().join(r"Microsoft\Windows\Start Menu\Programs"), sys::programdata().join(r"Microsoft\Windows\Start Menu\Programs")];
    let mut stack: Vec<PathBuf> = menus.iter().filter(|p| p.exists()).cloned().collect();
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p); continue; }
            if !p.extension().map(|x| x.eq_ignore_ascii_case("lnk")).unwrap_or(false) { continue; }
            let Some(icon) = icon_for(&p.file_stem().unwrap().to_string_lossy()) else { continue };
            add("path", &p.display().to_string(), icon);
            if let Some(t) = shell::shortcut_target(&p) { if t.to_lowercase().ends_with(".exe") { add("path", &t, icon); } }
        }
    }
    add("path", &sys::windir().join("explorer.exe").display().to_string(), "finder");
    add("umid", "Microsoft.Windows.Explorer", "finder");
    entries.push(json!({ "type": "custom", "key": "@seelen/weg::folder", "icon": { "base": "icons/folder.svg" } }));
    entries.push(json!({ "type": "custom", "key": "@seelen/weg::start-menu", "icon": { "base": "icons/launchpad.svg" } }));
    let count = entries.len();
    let meta = json!({
        "id": seelen::ICON_PACK_ID,
        "metadata": { "displayName": "macstyle", "description": "macOS icons (MacTahoe) for the dock" },
        "entries": entries,
    });
    // JSON is valid YAML
    text::write_json(&pack.join("metadata.yml"), &meta).ctx("dock icon pack")?;
    let keep = st.orig("seelen-settings.json");
    let settings = seelen::root().join("settings.json");
    seelen::while_stopped(|| {
        if settings.exists() && !keep.exists() { let _ = std::fs::copy(&settings, &keep); }   // a copy, just in case
        seelen::set_icon_pack(true)
    })?;
    seelen::start(apps);
    ui::ok(&format!("dock: {count} apps and places with macOS icons (Seelen UI icon pack)"));
    Ok(())
}

pub struct Opts { pub with_dock: bool }

pub fn install(st: &Store, apps: &[StartApp], o: &Opts) -> Res {
    let dir = st.path("icons");
    crate::assets::extract("windows/icons/ico", &dir.join("ico")).ctx("icons")?;
    crate::assets::extract("windows/icons/svg", &dir.join("svg")).ctx("icons")?;
    let ico = dir.join("ico");

    // Desktop icons, for you only (what Settings > Desktop icon settings > Change Icon does)
    let clsid = r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID";
    for (k, icon) in [
        ("{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "computer"),       // This PC
        ("{F02C1A0D-BE21-4350-88B0-7367FC96EF3C}", "network"),        // Network
        ("{59031a47-3f72-44a7-89c5-5595fe6b30ee}", "folder-home"),    // your user folder
        ("{5399E694-6CE5-4D6C-8FCE-1D8870FDCBA0}", "control-panel"),  // Control Panel
    ] {
        st.set_str(&format!(r"{clsid}\{k}\DefaultIcon"), "", format!("{},0", ico.join(format!("{icon}.ico")).display()))?;
    }
    let bin = format!(r"{clsid}\{{645FF040-5081-101B-9F08-00AA002F954E}}\DefaultIcon");
    let empty = format!("{},0", ico.join("trash-empty.ico").display());
    st.set_str(&bin, "", empty.clone())?;
    st.set_str(&bin, "empty", empty)?;
    st.set_str(&bin, "full", format!("{},0", ico.join("trash-full.ico").display()))?;
    ui::ok("desktop: This PC, Recycle Bin, Network, your folder, Control Panel");

    // Your own folders
    use windows::Win32::UI::Shell::*;
    let mut folders: Vec<(PathBuf, &str)> = vec![(sys::desktop(), "folder-desktop"), (sys::documents(), "folder-documents")];
    for (id, icon) in [(&FOLDERID_Music, "folder-music"), (&FOLDERID_Pictures, "folder-pictures"), (&FOLDERID_Videos, "folder-videos"), (&FOLDERID_Downloads, "folder-downloads")] {
        if let Some(p) = sys::known(id) { folders.push((p, icon)); }
    }
    for od in ["OneDrive", "OneDriveCommercial"] {
        let v = sys::env(od);
        if !v.is_empty() && !folders.iter().any(|(p, _)| p.as_os_str().eq_ignore_ascii_case(v.as_str())) { folders.push((PathBuf::from(v), "folder-cloud")); }
    }
    let mut done = Vec::new();
    for (f, icon) in &folders {
        if !f.is_dir() { continue; }
        match set_folder_icon(st, f, &ico.join(format!("{icon}.ico"))) {
            Ok(()) => done.push(f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()),
            Err(e) => ui::warn(&format!("{}: {e}", f.display())),
        }
    }
    ui::ok(&format!("your folders: {}", done.join(", ")));
    let mut parents: Vec<PathBuf> = vec![sys::desktop()];
    for (f, _) in &folders { parents.push(f.clone()); }
    parents.push(sys::home());
    parents.dedup_by(|a, b| a.as_os_str().eq_ignore_ascii_case(b.as_os_str()));
    let m = set_content_folder_icons(st, &parents, &ico.join("folder.ico"), 600);
    ui::ok(&format!("{m} folders on your desktop and in your folders: the blue macOS folder"));

    // Shortcuts: your Start menu, desktop and taskbar pins
    let n = set_shortcut_icons(st, &[
        sys::appdata().join(r"Microsoft\Windows\Start Menu\Programs"),
        sys::desktop(),
        sys::appdata().join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar"),
    ], &ico);
    if n > 0 { ui::ok(&format!("{n} app shortcuts in your Start menu, desktop and taskbar")); }
    else { ui::ok("app shortcuts in your Start menu, desktop and taskbar: already done"); }

    if o.with_dock { install_seelen_icons(st, &dir.join("svg"), apps)?; }
    sys::icons_changed();
    Ok(())
}

// ------------------------------------------------------------- for the whole computer (administrator)

/// Every folder (open and closed), the C: drive, and the Start menu and desktop shortcuts shared
/// by all users. Windows allows these only machine-wide. What it changes is saved in
/// %ProgramData%\macstyle\original, where every account can read the icons.
pub fn machine_apply() -> Res<usize> {
    let st = Store::machine();
    st.begin()?;
    let icons = st.path("icons");
    crate::assets::extract("windows/icons/ico", &icons).ctx("icons")?;
    let ex = r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer";
    for (k, n, icon) in [(format!(r"{ex}\Shell Icons"), "3", "folder"), (format!(r"{ex}\Shell Icons"), "4", "folder-open"), (format!(r"{ex}\DriveIcons\C\DefaultIcon"), "", "drive")] {
        st.set_str(&k, n, format!("{},0", icons.join(format!("{icon}.ico")).display()))?;
    }
    let shared = [sys::programdata().join(r"Microsoft\Windows\Start Menu\Programs"), PathBuf::from(sys::env("PUBLIC")).join("Desktop")];
    let n = set_shortcut_icons(&st, &shared, &icons);
    sys::icons_changed();
    Ok(n)
}

pub fn machine_remove() -> Res {
    let st = Store::machine();
    if !st.state.exists() { return Ok(()); }
    st.restore_registry();   // first: the folder and drive icons matter most
    st.restore_files(&[]);
    let mut paths = st.installed();
    paths.reverse();
    for p in paths { crate::uninstall::remove_installed(&p); }
    sys::icons_changed();
    ui::close_log();   // the log is in the folder that goes now
    sys::remove(&st.state).ctx(&st.state.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn icons_by_name() {
        assert_eq!(icon_for("Google Chrome"), Some("chrome"));
        assert_eq!(icon_for("windows powershell ISE"), Some("terminal"));
        assert_eq!(icon_for("Chrome Remote"), None);
    }
    #[test]
    fn desktop_ini_keeps_other_lines() {
        let old: Vec<String> = ["[.ShellClassInfo]", "LocalizedResourceName=@x", "IconResource=old,1", "[ViewState]", "Mode="].iter().map(|s| s.to_string()).collect();
        assert_eq!(desktop_ini_with_icon(&old, "C:\\i.ico"), vec!["[.ShellClassInfo]", "LocalizedResourceName=@x", "IconResource=C:\\i.ico,0", "[ViewState]", "Mode="]);
        assert_eq!(desktop_ini_with_icon(&[], "a"), vec!["[.ShellClassInfo]", "IconResource=a,0"]);
        let other: Vec<String> = vec!["[ViewState]".into()];
        assert_eq!(desktop_ini_with_icon(&other, "a"), vec!["[ViewState]", "[.ShellClassInfo]", "IconResource=a,0"]);
    }
}

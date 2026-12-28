//! Shortcuts, the Start menu's list of apps, and COM set-up.
use crate::sys::{self, wide, Res};
use std::path::Path;
use windows::core::{Interface, PCWSTR};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD;

pub fn com_init() { unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE); } }

fn link() -> Res<IShellLinkW> {
    unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.map_err(|e| format!("shortcuts are not available: {}", e.message()))
}

pub struct Shortcut<'a> { pub target: &'a Path, pub args: &'a str, pub description: &'a str, pub minimized: bool }

pub fn create_shortcut(lnk: &Path, s: &Shortcut) -> Res {
    let l = link()?;
    unsafe {
        let t = wide(s.target);
        let a = wide(s.args);
        let d = wide(s.description);
        l.SetPath(PCWSTR(t.as_ptr())).map_err(|e| e.message())?;
        l.SetArguments(PCWSTR(a.as_ptr())).map_err(|e| e.message())?;
        l.SetDescription(PCWSTR(d.as_ptr())).map_err(|e| e.message())?;
        if let Some(dir) = s.target.parent() { let w = wide(dir); let _ = l.SetWorkingDirectory(PCWSTR(w.as_ptr())); }
        if s.minimized { let _ = l.SetShowCmd(SHOW_WINDOW_CMD(7)); }
        if let Some(d) = lnk.parent() { let _ = std::fs::create_dir_all(d); }
        let pf: IPersistFile = l.cast().map_err(|e| e.message())?;
        let p = wide(lnk);
        pf.Save(PCWSTR(p.as_ptr()), true).map_err(|e| format!("{}: {}", lnk.display(), e.message()))
    }
}

fn load(lnk: &Path) -> Res<(IShellLinkW, IPersistFile)> {
    let l = link()?;
    unsafe {
        let pf: IPersistFile = l.cast().map_err(|e| e.message())?;
        let p = wide(lnk);
        pf.Load(PCWSTR(p.as_ptr()), STGM_READ).map_err(|e| format!("{}: {}", lnk.display(), e.message()))?;
        Ok((l, pf))
    }
}

pub fn shortcut_target(lnk: &Path) -> Option<String> {
    let (l, _) = load(lnk).ok()?;
    let mut buf = [0u16; 1024];
    unsafe { l.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?; }
    Some(sys::from_wide(&buf)).filter(|s| !s.is_empty())
}

/// "C:\path\icon.ico,0", as WScript.Shell's IconLocation says it
pub fn shortcut_icon(lnk: &Path) -> Option<String> {
    let (l, _) = load(lnk).ok()?;
    let mut buf = [0u16; 1024];
    let mut i = 0i32;
    unsafe { l.GetIconLocation(&mut buf, &mut i).ok()?; }
    Some(format!("{},{}", sys::from_wide(&buf), i))
}

pub fn set_shortcut_icon(lnk: &Path, icon: &Path) -> Res {
    let (l, pf) = load(lnk)?;
    unsafe {
        let w = wide(icon);
        l.SetIconLocation(PCWSTR(w.as_ptr()), 0).map_err(|e| e.message())?;
        pf.Save(PCWSTR::null(), true).map_err(|e| format!("{}: {}", lnk.display(), e.message()))
    }
}

pub struct StartApp { pub name: String, pub id: String }

impl StartApp {
    /// A desktop app's program file, when the entry is one
    pub fn file(&self) -> Option<std::path::PathBuf> {
        let p = std::path::PathBuf::from(sys::resolve_known_prefix(&self.id));
        if p.is_absolute() && p.is_file() { Some(p) } else { None }
    }
}

/// The apps in the Start menu, with the ID that starts each (what Get-StartApps lists)
pub fn start_apps() -> Res<Vec<StartApp>> {
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)
            .map_err(|e| format!("the Start menu list is not available: {}", e.message()))?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems).map_err(|e| e.message())?;
        let mut out = Vec::new();
        loop {
            let mut one = [None];
            let mut got = 0u32;
            if items.Next(&mut one, Some(&mut got)).is_err() || got == 0 { break; }
            let Some(item) = one[0].take() else { break };
            let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok().map(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s });
            let id = item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).ok().map(|p| { let s = p.to_string().unwrap_or_default(); CoTaskMemFree(Some(p.0 as _)); s });
            if let (Some(name), Some(id)) = (name, id) { out.push(StartApp { name, id }); }
        }
        Ok(out)
    }
}

/// Starts a Store or desktop app by its Start menu ID
pub fn open_app(id: &str) -> Res {
    sys::start(&sys::windir().join("explorer.exe"), &format!("shell:AppsFolder\\{id}"))
}

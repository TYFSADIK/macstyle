//! The day picture in light mode, the night picture in dark mode. Sleeps until Windows says the
//! Personalize key changed (RegNotifyChangeKeyValue): no CPU while waiting, a few MB of memory.
//! The pair is "wallpaper" in %LOCALAPPDATA%\macstyle\config.json (default mountain).
use crate::store::Store;
use crate::{reg, sys, text};
use std::path::{Path, PathBuf};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

pub fn dark() -> bool { reg::get_dword(&format!(r"HKCU:\{KEY}"), "AppsUseLightTheme") == Some(0) }

fn pair(state: &Path) -> String {
    text::read_json(&state.join("config.json"))
        .and_then(|v| v["wallpaper"].as_str().map(String::from))
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .unwrap_or_else(|| "mountain".into())
}

pub fn picture(state: &Path) -> PathBuf {
    state.join("wallpapers").join(format!("{}-{}.jpg", pair(state), if dark() { "d" } else { "l" }))
}

fn apply(state: &Path, last: &mut PathBuf) {
    let pic = picture(state);
    if &pic != last && pic.exists() && sys::set_wallpaper(&pic) { *last = pic; }
}

pub fn apply_once(st: &Store) { let mut l = PathBuf::new(); apply(&st.state, &mut l); }

pub fn run() -> i32 {
    use windows::Win32::Foundation::*;
    use windows::Win32::System::Registry::*;
    use windows::Win32::System::Threading::CreateMutexW;
    let name = sys::wide(r"Local\macstyle-darkswitch");
    let _mutex = unsafe { CreateMutexW(None, true, windows::core::PCWSTR(name.as_ptr())) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS { return 0; }   // already running for this user
    let state = Store::user().state;
    let mut last = PathBuf::new();
    apply(&state, &mut last);
    let key = sys::wide(KEY);
    loop {
        let mut hk = HKEY::default();
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, windows::core::PCWSTR(key.as_ptr()), None, KEY_NOTIFY | KEY_READ, &mut hk) }.is_err() {
            std::thread::sleep(std::time::Duration::from_secs(60));
            continue;
        }
        // wait here until a value under the key changes
        unsafe { let _ = RegNotifyChangeKeyValue(hk, false, REG_NOTIFY_CHANGE_LAST_SET, None, false); let _ = RegCloseKey(hk); }
        std::thread::sleep(std::time::Duration::from_millis(300));   // Windows writes a few values in a row
        apply(&state, &mut last);
    }
}

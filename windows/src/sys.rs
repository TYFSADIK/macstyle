//! Small wrappers around the Windows calls macstyle uses everywhere.
use std::{ffi::OsStr, fs, io, os::windows::ffi::OsStrExt, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command};
use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub type Res<T = ()> = Result<T, String>;

pub trait Ctx<T> { fn ctx(self, what: &str) -> Res<T>; }
impl<T, E: std::fmt::Display> Ctx<T> for Result<T, E> {
    fn ctx(self, what: &str) -> Res<T> { self.map_err(|e| format!("{what}: {e}")) }
}

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> { s.as_ref().encode_wide().chain(Some(0)).collect() }
pub fn from_wide(w: &[u16]) -> String {
    let n = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..n])
}

// ------------------------------------------------------------------------------- known folders

pub fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p: PWSTR = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}
pub fn desktop() -> PathBuf { known(&FOLDERID_Desktop).unwrap_or_else(|| home().join("Desktop")) }
pub fn documents() -> PathBuf { known(&FOLDERID_Documents).unwrap_or_else(|| home().join("Documents")) }
pub fn startup() -> PathBuf { known(&FOLDERID_Startup).unwrap_or_else(|| appdata().join(r"Microsoft\Windows\Start Menu\Programs\Startup")) }
pub fn appdata() -> PathBuf { known(&FOLDERID_RoamingAppData).unwrap_or_else(|| PathBuf::from(env("APPDATA"))) }
pub fn localappdata() -> PathBuf { known(&FOLDERID_LocalAppData).unwrap_or_else(|| PathBuf::from(env("LOCALAPPDATA"))) }
pub fn programdata() -> PathBuf { known(&FOLDERID_ProgramData).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData")) }
pub fn programfiles() -> PathBuf { known(&FOLDERID_ProgramFiles).unwrap_or_else(|| PathBuf::from(r"C:\Program Files")) }
pub fn windir() -> PathBuf { known(&FOLDERID_Windows).unwrap_or_else(|| PathBuf::from(r"C:\Windows")) }
pub fn home() -> PathBuf { known(&FOLDERID_Profile).unwrap_or_else(|| PathBuf::from(env("USERPROFILE"))) }
pub fn temp() -> PathBuf { std::env::temp_dir() }

pub fn env(name: &str) -> String { std::env::var(name).unwrap_or_default() }

/// "{6D809377-...}\Seelen UI\seelen-ui.exe" (how the Start menu names desktop apps) as a real path
pub fn resolve_known_prefix(p: &str) -> String {
    if p.starts_with('{') {
        if let Some(end) = p.find('}') {
            if let Ok(g) = GUID::try_from(&p[1..end]) {
                if let Some(base) = known(&g) { return format!("{}{}", base.display(), &p[end + 1..]); }
            }
        }
    }
    p.to_string()
}

// ---------------------------------------------------------------------------------------- time

pub struct Time { pub y: u16, pub mo: u16, pub d: u16, pub h: u16, pub mi: u16, pub s: u16 }
pub fn now() -> Time { days_from_now(0) }

/// The local date and time this many days from now
pub fn days_from_now(days: u64) -> Time {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime};
    unsafe {
        let mut t = GetLocalTime();
        if days > 0 {
            let mut ft = FILETIME::default();
            if SystemTimeToFileTime(&t, &mut ft).is_ok() {
                let v = ((ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64) + days * 24 * 3600 * 10_000_000;
                let ft2 = FILETIME { dwLowDateTime: v as u32, dwHighDateTime: (v >> 32) as u32 };
                let _ = FileTimeToSystemTime(&ft2, &mut t);
            }
        }
        Time { y: t.wYear, mo: t.wMonth, d: t.wDay, h: t.wHour, mi: t.wMinute, s: t.wSecond }
    }
}
impl Time {
    pub fn stamp(&self) -> String { format!("{:04}{:02}{:02}-{:02}{:02}{:02}", self.y, self.mo, self.d, self.h, self.mi, self.s) }
    pub fn iso(&self) -> String { format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", self.y, self.mo, self.d, self.h, self.mi, self.s) }
    pub fn log(&self) -> String { format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", self.y, self.mo, self.d, self.h, self.mi, self.s) }
}

pub fn guid_n() -> String {
    let g = GUID::new().unwrap_or_else(|_| GUID::from_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    format!("{:032x}", g.to_u128())
}

// ---------------------------------------------------------------------------- the system itself

pub fn os_build() -> u32 {
    crate::reg::get_string(r"HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber").and_then(|s| s.parse().ok()).unwrap_or(0)
}

fn token_elevated(process: HANDLE) -> Option<bool> {
    use windows::Win32::Security::*;
    unsafe {
        let mut tok = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut tok).ok()?;
        let mut e = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let r = GetTokenInformation(tok, TokenElevation, Some(&mut e as *mut _ as _), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut len);
        let _ = CloseHandle(tok);
        r.ok()?;
        Some(e.TokenIsElevated != 0)
    }
}
pub fn self_elevated() -> bool { token_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false) }

/// The account running macstyle, as a SID string (S-1-5-21-...)
pub fn user_sid() -> Option<String> {
    use windows::Win32::Security::{Authorization::ConvertSidToStringSidW, *};
    unsafe {
        let mut tok = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok).ok()?;
        let mut len = 0u32;
        let _ = GetTokenInformation(tok, TokenUser, None, 0, &mut len);
        let mut buf = vec![0u8; len as usize];
        let r = GetTokenInformation(tok, TokenUser, Some(buf.as_mut_ptr() as _), len, &mut len);
        let _ = CloseHandle(tok);
        r.ok()?;
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut s).ok()?;
        let out = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as _)));
        out
    }
}

// ------------------------------------------------------------------------------------ processes

pub struct Proc { pub pid: u32, pub name: String }

pub fn processes() -> Vec<Proc> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut v = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return v };
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                v.push(Proc { pid: e.th32ProcessID, name: from_wide(&e.szExeFile) });
                if Process32NextW(snap, &mut e).is_err() { break; }
            }
        }
        let _ = CloseHandle(snap);
    }
    v
}

fn same_name(exe: &str, name: &str) -> bool {
    let stem = exe.strip_suffix(".exe").or_else(|| exe.strip_suffix(".EXE")).unwrap_or(exe);
    stem.eq_ignore_ascii_case(name)
}

/// Is a process of this name (without .exe) running?
pub fn running(name: &str) -> bool { processes().iter().any(|p| same_name(&p.name, name)) }

/// Stops every process of this name for good (not this process). Returns how many.
pub fn kill(name: &str) -> usize {
    let me = std::process::id();
    let mut n = 0;
    for p in processes().into_iter().filter(|p| same_name(&p.name, name) && p.pid != me) {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, p.pid) {
                if TerminateProcess(h, 1).is_ok() { n += 1; let _ = WaitForSingleObject(h, 3000); }
                let _ = CloseHandle(h);
            }
        }
    }
    n
}

/// The full path of a running process, or None
pub fn process_path(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(h);
        r.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Is that process running as administrator? None when Windows does not say.
pub fn process_elevated(pid: u32) -> Option<bool> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let r = token_elevated(h);
        let _ = CloseHandle(h);
        r
    }
}

/// Start a program the way Explorer does (Start-Process). `wait`: until it ends, returning its exit code.
pub fn shell_run(file: &Path, args: &str, show: SHOW_WINDOW_CMD, verb: Option<&str>, wait: bool) -> Res<Option<u32>> {
    let f = wide(file);
    let a = wide(args);
    let v = verb.map(wide);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpVerb: v.as_ref().map(|v| PCWSTR(v.as_ptr())).unwrap_or(PCWSTR::null()),
        lpFile: PCWSTR(f.as_ptr()),
        lpParameters: if args.is_empty() { PCWSTR::null() } else { PCWSTR(a.as_ptr()) },
        nShow: show.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(|e| format!("{}: {}", file.display(), e.message()))?;
        let h = info.hProcess;
        if h.is_invalid() { return Ok(None); }
        let mut code = None;
        if wait {
            WaitForSingleObject(h, INFINITE);
            let mut c = 0u32;
            if GetExitCodeProcess(h, &mut c).is_ok() { code = Some(c) }
        }
        let _ = CloseHandle(h);
        Ok(code)
    }
}

pub fn start(file: &Path, args: &str) -> Res { shell_run(file, args, SW_SHOWNORMAL, None, false).map(|_| ()) }

/// A console tool, without a window, waited for. Returns (exit code, what it printed).
pub fn run(exe: &str, args: &[&str]) -> Res<(i32, String)> {
    let out = Command::new(exe).args(args).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| format!("{exe}: {e}"))?;
    let mut text = crate::text::decode(&out.stdout);
    text.push_str(&crate::text::decode(&out.stderr));
    Ok((out.status.code().unwrap_or(-1), text))
}

/// A program on the PATH (or in the Store apps folder, where winget lives)
pub fn find_exe(name: &str) -> Option<PathBuf> {
    let file = if name.to_lowercase().ends_with(".exe") { name.to_string() } else { format!("{name}.exe") };
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
    dirs.push(localappdata().join(r"Microsoft\WindowsApps"));
    dirs.into_iter().map(|d| d.join(&file)).find(|p| p.is_file())
}

/// The PATH as it is now in the registry (programs installed during this run are on it)
pub fn refresh_path() {
    let user = crate::reg::get_string(r"HKCU:\Environment", "Path").unwrap_or_default();
    let machine = crate::reg::get_string(r"HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Environment", "Path").unwrap_or_default();
    let joined = format!("{user};{machine}");
    let expanded = expand_env(&joined);
    std::env::set_var("PATH", expanded);
}

pub fn expand_env(s: &str) -> String {
    use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
    let w = wide(s);
    unsafe {
        let n = ExpandEnvironmentStringsW(PCWSTR(w.as_ptr()), None);
        if n == 0 { return s.to_string(); }
        let mut buf = vec![0u16; n as usize];
        ExpandEnvironmentStringsW(PCWSTR(w.as_ptr()), Some(&mut buf));
        from_wide(&buf)
    }
}

// ------------------------------------------------------------------------------- notifications

pub fn icons_changed() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    let ie4 = windir().join(r"System32\ie4uinit.exe");
    if ie4.is_file() { let _ = run(&ie4.to_string_lossy(), &["-show"]); }
}

pub fn reload_cursors() { unsafe { let _ = SystemParametersInfoW(SPI_SETCURSORS, 0, None, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE); } }

pub fn set_wallpaper(pic: &Path) -> bool {
    let w = wide(pic);
    unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(w.as_ptr() as _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE).is_ok() }
}

pub fn add_font(file: &Path) {
    let w = wide(file);
    unsafe { windows::Win32::Graphics::Gdi::AddFontResourceW(PCWSTR(w.as_ptr())); }
}
pub fn remove_font(file: &Path) {
    let w = wide(file);
    unsafe { let _ = windows::Win32::Graphics::Gdi::RemoveFontResourceW(PCWSTR(w.as_ptr())); }
}
pub fn fonts_changed() {
    unsafe {
        let mut r = 0usize;
        SendMessageTimeoutW(HWND_BROADCAST, WM_FONTCHANGE, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1000, Some(&mut r));
    }
}

// ---------------------------------------------------------------------------------------- files

pub fn attrs(p: &Path) -> Option<u32> {
    let w = wide(p);
    let a = unsafe { GetFileAttributesW(PCWSTR(w.as_ptr())) };
    if a == INVALID_FILE_ATTRIBUTES { None } else { Some(a) }
}
pub fn set_attrs(p: &Path, a: u32) -> Res {
    let w = wide(p);
    unsafe { SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(a)) }.map_err(|e| format!("{}: {}", p.display(), e.message()))
}
pub const A_READONLY: u32 = 0x1;
pub const A_HIDDEN: u32 = 0x2;
pub const A_SYSTEM: u32 = 0x4;
pub const A_DIRECTORY: u32 = 0x10;
pub const A_NORMAL: u32 = 0x80;
pub const A_REPARSE: u32 = 0x400;

/// A file or folder and everything in it, read-only, hidden and system files included
pub fn remove(p: &Path) -> io::Result<()> {
    let Some(a) = attrs(p) else { return Ok(()) };
    if a & (A_READONLY | A_HIDDEN | A_SYSTEM) != 0 && a & A_DIRECTORY == 0 { let _ = set_attrs(p, A_NORMAL); }
    if a & A_DIRECTORY != 0 && a & A_REPARSE == 0 {
        for e in fs::read_dir(p)?.flatten() { remove(&e.path())?; }
        let _ = set_attrs(p, A_DIRECTORY);
        fs::remove_dir(p)
    } else if a & A_DIRECTORY != 0 {
        fs::remove_dir(p)
    } else {
        fs::remove_file(p)
    }
}

pub fn copy_any(from: &Path, to: &Path) -> io::Result<()> {
    if from.is_dir() {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)?.flatten() { copy_any(&e.path(), &to.join(e.file_name()))?; }
        Ok(())
    } else {
        if let Some(d) = to.parent() { fs::create_dir_all(d)?; }
        if let Some(a) = attrs(to) { if a & (A_READONLY | A_HIDDEN | A_SYSTEM) != 0 { let _ = set_attrs(to, A_NORMAL); } }
        fs::copy(from, to).map(|_| ())
    }
}

/// Replace a file that may be a running program: Windows lets a running program be renamed, not
/// overwritten, so it is moved aside (and deleted the next time macstyle runs).
pub fn replace_file(dest: &Path, bytes: &[u8]) -> Res {
    if let Some(d) = dest.parent() { fs::create_dir_all(d).ctx(&d.display().to_string())?; }
    if dest.exists() && fs::remove_file(dest).is_err() {
        let aside = dest.with_extension(format!("old-{}", &guid_n()[..8]));
        fs::rename(dest, &aside).ctx(&format!("{} is in use", dest.display()))?;
    }
    fs::write(dest, bytes).ctx(&dest.display().to_string())
}

/// Files moved aside by replace_file in an earlier run
pub fn clean_aside(dir: &Path) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().contains(".old-") { let _ = fs::remove_file(e.path()); }
        }
    }
}

/// The same program as a Windows app (no console window: for what runs in the background) or as
/// a console program. Only the Subsystem field of the PE header differs.
pub fn with_subsystem(exe: &[u8], gui: bool) -> Vec<u8> {
    let mut b = exe.to_vec();
    if b.len() > 0x40 {
        let pe = u32::from_le_bytes([b[0x3C], b[0x3D], b[0x3E], b[0x3F]]) as usize;
        let at = pe + 4 + 20 + 68;
        if b.len() > at + 2 && &b[pe..pe + 4] == b"PE\0\0" {
            let v: u16 = if gui { 2 } else { 3 };
            b[at..at + 2].copy_from_slice(&v.to_le_bytes());
        }
    }
    b
}

pub fn self_bytes() -> Res<Vec<u8>> {
    let me = std::env::current_exe().ctx("this program")?;
    fs::read(&me).ctx(&me.display().to_string())
}

/// Is this program's console its own (started by a double click) rather than a terminal's?
pub fn own_console() -> bool {
    let mut list = [0u32; 4];
    unsafe { windows::Win32::System::Console::GetConsoleProcessList(&mut list) <= 1 }
}

// ------------------------------------------------------------------------------------------ web

/// GET a URL over HTTPS (WinHTTP: the system proxy, no cache, redirects followed)
pub fn http_get(url: &str) -> Res<Vec<u8>> {
    let mut last = String::new();
    for i in 0..3 {
        match http_once(url) {
            Ok(b) => return Ok(b),
            Err(e) if e == "HTTP 404" => return Err(format!("{url}: HTTP 404")),   // not there: asking again does not help
            Err(e) => last = e,
        }
        std::thread::sleep(std::time::Duration::from_secs(2 * (i + 1)));
    }
    Err(format!("could not download {url} ({last}). Check the internet connection and run it again."))
}

fn http_once(url: &str) -> Res<Vec<u8>> {
    use windows::Win32::Networking::WinHttp::*;
    unsafe {
        let ua = wide(format!("macstyle/{}", env!("CARGO_PKG_VERSION")));
        let s = WinHttpOpen(PCWSTR(ua.as_ptr()), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        let s = if s.is_null() { WinHttpOpen(PCWSTR(ua.as_ptr()), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, PCWSTR::null(), PCWSTR::null(), 0) } else { s };
        if s.is_null() { return Err("WinHTTP is not available".into()); }
        struct H(*mut core::ffi::c_void);
        impl Drop for H { fn drop(&mut self) { if !self.0.is_null() { unsafe { let _ = WinHttpCloseHandle(self.0); } } } }
        let _s = H(s);
        let _ = WinHttpSetTimeouts(s, 15000, 15000, 30000, 60000);
        let wurl = wide(url);
        let mut host = [0u16; 256];
        let mut path = vec![0u16; 4096];
        let mut uc = URL_COMPONENTS {
            dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
            lpszHostName: PWSTR(host.as_mut_ptr()), dwHostNameLength: host.len() as u32,
            lpszUrlPath: PWSTR(path.as_mut_ptr()), dwUrlPathLength: path.len() as u32,
            ..Default::default()
        };
        WinHttpCrackUrl(&wurl[..wurl.len() - 1], 0, &mut uc).map_err(|e| format!("bad address: {}", e.message()))?;
        let secure = uc.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
        let c = WinHttpConnect(s, PCWSTR(host.as_ptr()), uc.nPort, 0);
        if c.is_null() { return Err(last_error()); }
        let _c = H(c);
        let get = wide("GET");
        let r = WinHttpOpenRequest(c, PCWSTR(get.as_ptr()), PCWSTR(path.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(),
            if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) });
        if r.is_null() { return Err(last_error()); }
        let _r = H(r);
        let hdr: Vec<u16> = "Accept: */*\r\nCache-Control: no-cache\r\n".encode_utf16().collect();
        WinHttpSendRequest(r, Some(&hdr), None, 0, 0, 0).map_err(|e| e.message())?;
        WinHttpReceiveResponse(r, std::ptr::null_mut()).map_err(|e| e.message())?;
        let mut status = 0u32;
        let mut len = 4u32;
        let _ = WinHttpQueryHeaders(r, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut _ as _), &mut len, std::ptr::null_mut());
        if status != 200 { return Err(format!("HTTP {status}")); }
        let mut out = Vec::new();
        loop {
            let mut avail = 0u32;
            WinHttpQueryDataAvailable(r, &mut avail).map_err(|e| e.message())?;
            if avail == 0 { break; }
            let mut buf = vec![0u8; avail as usize];
            let mut got = 0u32;
            WinHttpReadData(r, buf.as_mut_ptr() as _, avail, &mut got).map_err(|e| e.message())?;
            if got == 0 { break; }
            out.extend_from_slice(&buf[..got as usize]);
        }
        Ok(out)
    }
}

fn last_error() -> String { windows::core::Error::from_thread().message() }

pub fn download(url: &str, dest: &Path) -> Res {
    let b = http_get(url)?;
    if let Some(d) = dest.parent() { fs::create_dir_all(d).ctx(&d.display().to_string())?; }
    fs::write(dest, b).ctx(&dest.display().to_string())
}

pub fn temp_dir() -> Res<PathBuf> {
    let d = temp().join(format!("macstyle-{}", guid_n()));
    fs::create_dir_all(&d).ctx(&d.display().to_string())?;
    Ok(d)
}

#[cfg(test)]
mod tests {
    #[test]
    fn subsystem_patch_round_trips() {
        let me = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let gui = super::with_subsystem(&me, true);
        let back = super::with_subsystem(&gui, false);
        assert_ne!(gui, me);
        assert_eq!(back, me);   // test binaries are console programs
    }
}

// Running other programs, finding them, and small facts about this computer and account.
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub type R<T> = Result<T, String>;

pub trait Ctx<T> {
    fn ctx(self, what: impl std::fmt::Display) -> R<T>;
}

impl<T, E: std::fmt::Display> Ctx<T> for Result<T, E> {
    fn ctx(self, what: impl std::fmt::Display) -> R<T> {
        self.map_err(|e| format!("{what}: {e}"))
    }
}

/// Is `name` a program in PATH (or a path to one)?
pub fn which(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        let p = PathBuf::from(name);
        return is_exec(&p).then_some(p);
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path) {
        let p = dir.join(name);
        if is_exec(&p) {
            return Some(p);
        }
    }
    None
}

pub fn have(name: &str) -> bool {
    which(name).is_some()
}

pub fn is_exec(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

fn cmd<S: AsRef<OsStr>>(prog: &str, args: &[S]) -> Command {
    let mut c = Command::new(prog);
    c.args(args);
    c
}

/// Run and wait; true when it worked. Output is not shown.
pub fn quiet<S: AsRef<OsStr>>(prog: &str, args: &[S]) -> bool {
    cmd(prog, args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

/// Run with the terminal's input and output (package managers, sudo).
pub fn shown<S: AsRef<OsStr>>(prog: &str, args: &[S]) -> bool {
    cmd(prog, args).status().map(|s| s.success()).unwrap_or(false)
}

/// Run; (worked, stdout, stderr).
pub fn capture<S: AsRef<OsStr>>(prog: &str, args: &[S]) -> (bool, String, String) {
    match cmd(prog, args).stdin(Stdio::null()).output() {
        Ok(o) => (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned()),
        Err(e) => (false, String::new(), e.to_string()),
    }
}

/// Its output, trimmed; empty when it failed.
pub fn out<S: AsRef<OsStr>>(prog: &str, args: &[S]) -> String {
    let (ok, o, _) = capture(prog, args);
    if ok { o.trim().to_string() } else { String::new() }
}

/// Run with text on its standard input; true when it worked.
pub fn feed<S: AsRef<OsStr>>(prog: &str, args: &[S], input: &str) -> R<()> {
    use std::io::Write;
    let mut child = cmd(prog, args).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().ctx(prog)?;
    child.stdin.take().unwrap().write_all(input.as_bytes()).ctx(prog)?;
    let o = child.wait_with_output().ctx(prog)?;
    if o.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{prog} {}: {}",
            args.iter().map(|a| a.as_ref().to_string_lossy()).collect::<Vec<_>>().join(" "),
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

/// Start a program in the background, detached from this one.
pub fn spawn_detached<S: AsRef<OsStr>>(prog: &str, args: &[S]) -> bool {
    use std::os::unix::process::CommandExt;
    let mut c = cmd(prog, args);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    c.spawn().is_ok()
}

/// Replace this process with another program (only returns on failure).
pub fn exec<S: AsRef<OsStr>>(prog: &str, args: &[S]) -> std::io::Error {
    use std::os::unix::process::CommandExt;
    cmd(prog, args).exec()
}

pub fn uid() -> u32 {
    unsafe { libc::getuid() }
}

pub fn euid() -> u32 {
    unsafe { libc::geteuid() }
}

/// The account's line in the user database (getent covers LDAP and the like).
fn passwd_entry() -> Vec<String> {
    let me = uid().to_string();
    let text = out("getent", &["passwd", &me]);
    let text = if text.is_empty() {
        std::fs::read_to_string("/etc/passwd").unwrap_or_default().lines().find(|l| l.split(':').nth(2) == Some(me.as_str())).unwrap_or("").to_string()
    } else {
        text
    };
    text.split(':').map(str::to_string).collect()
}

pub fn home_from_passwd() -> String {
    passwd_entry().get(5).cloned().unwrap_or_else(|| "/".into())
}

pub fn login_shell() -> String {
    std::env::var("MACSTYLE_LOGIN_SHELL").ok().unwrap_or_else(|| passwd_entry().get(6).cloned().unwrap_or_default())
}

pub fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

pub fn machine() -> String {
    let mut u: libc::utsname = unsafe { std::mem::zeroed() };
    unsafe { libc::uname(&mut u) };
    let bytes: Vec<u8> = u.machine.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Local time, broken down.
#[derive(Clone, Copy, Debug)]
pub struct Time {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub yday: u32,
    /// seconds east of UTC
    pub offset: i64,
    pub epoch: i64,
}

pub fn now_epoch() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

pub fn local(epoch: i64) -> Time {
    #[allow(deprecated)]
    let t = epoch as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&t, &mut tm) };
    Time {
        year: tm.tm_year + 1900,
        month: tm.tm_mon as u32 + 1,
        day: tm.tm_mday as u32,
        hour: tm.tm_hour as u32,
        minute: tm.tm_min as u32,
        second: tm.tm_sec as u32,
        yday: tm.tm_yday as u32,
        offset: tm.tm_gmtoff,
        epoch,
    }
}

pub fn now() -> Time {
    local(now_epoch())
}

impl Time {
    /// 2026-12-29T14:03:22+01:00, as `date -Iseconds` writes it
    pub fn iso(&self) -> String {
        let sign = if self.offset < 0 { '-' } else { '+' };
        let off = self.offset.abs();
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}{sign}{:02}:{:02}",
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
            self.second,
            off / 3600,
            (off % 3600) / 60
        )
    }
    /// 20261229-140322, for file names
    pub fn stamp(&self) -> String {
        format!("{:04}{:02}{:02}-{:02}{:02}{:02}", self.year, self.month, self.day, self.hour, self.minute, self.second)
    }
    /// The epoch time of local midnight that starts this day.
    pub fn midnight(&self) -> i64 {
        self.epoch - (self.hour as i64 * 3600 + self.minute as i64 * 60 + self.second as i64)
    }
}

/// A new, empty folder for temporary files of this run; removed by assets::cleanup.
pub fn temp_dir(tag: &str) -> R<PathBuf> {
    let base = std::env::var_os("TMPDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/tmp"));
    let template = base.join(format!("macstyle-{tag}-XXXXXX"));
    let mut bytes = template.into_os_string().into_encoded_bytes();
    bytes.push(0);
    let p = unsafe { libc::mkdtemp(bytes.as_mut_ptr() as *mut libc::c_char) };
    if p.is_null() {
        return Err(format!("could not make a temporary folder: {}", std::io::Error::last_os_error()));
    }
    bytes.pop();
    let dir = PathBuf::from(unsafe { std::ffi::OsString::from_encoded_bytes_unchecked(bytes) });
    crate::assets::register_temp(&dir);
    Ok(dir)
}

/// sha256 of some bytes, as lowercase hex.
pub fn sha256(data: &[u8]) -> String {
    use sha2::Digest;
    let d = sha2::Sha256::digest(data);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// A random 32-character hex id (as Ptyxis and GNOME Terminal profiles use).
pub fn random_hex() -> String {
    let mut b = [0u8; 16];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = f.read_exact(&mut b);
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// A UUID in its usual 8-4-4-4-12 form.
pub fn random_uuid() -> String {
    let h = random_hex();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

pub fn sleep_secs(s: f64) {
    std::thread::sleep(std::time::Duration::from_secs_f64(s));
}

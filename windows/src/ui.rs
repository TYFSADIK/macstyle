//! What macstyle prints, in colour on the console and as plain text in the log of the run.
use std::{fs::File, io::Write, path::Path, sync::Mutex};

static LOG: Mutex<Option<File>> = Mutex::new(None);
static COLOUR: Mutex<bool> = Mutex::new(false);

pub fn init_console() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Console::*;
        let _ = SetConsoleOutputCP(65001);
        if let Ok(h) = GetStdHandle(STD_OUTPUT_HANDLE) {
            let mut mode = CONSOLE_MODE(0);
            if GetConsoleMode(h, &mut mode).is_ok() && SetConsoleMode(h, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING).is_ok() {
                *COLOUR.lock().unwrap() = true;
            }
        }
    }
}

pub fn open_log(path: &Path) {
    if let Some(d) = path.parent() { let _ = std::fs::create_dir_all(d); }
    if let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        *LOG.lock().unwrap() = Some(f);
    }
}

pub fn close_log() { *LOG.lock().unwrap() = None; }

fn out(colour: &str, text: &str) {
    let c = *COLOUR.lock().unwrap();
    let mut o = std::io::stdout().lock();
    if c && !colour.is_empty() { let _ = writeln!(o, "\x1b[{colour}m{text}\x1b[0m"); } else { let _ = writeln!(o, "{text}"); }
    let _ = o.flush();
    if let Some(f) = LOG.lock().unwrap().as_mut() { let _ = writeln!(f, "{}", text.replace('\n', "\r\n")); }
}

pub fn step(t: &str) { out("", ""); out("1;37", &format!("==> {t}")); }
pub fn ok(t: &str) { out("32", &format!("  [ok] {t}")); }
pub fn info(t: &str) { out("", &format!("       {t}")); }
pub fn warn(t: &str) { out("33", &format!("  [!]  {t}")); }
pub fn error(t: &str) { out("31", t); }
pub fn title(t: &str) { out("36", t); }
pub fn plain(t: &str) { out("", t); }

/// A question on the console; Enter takes the default
pub fn ask(q: &str, default_yes: bool) -> bool {
    print!("       {q} ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).unwrap_or(0) == 0 { return default_yes; }
    let a = line.trim().to_lowercase();
    if a.is_empty() { default_yes } else { a.starts_with('y') }
}

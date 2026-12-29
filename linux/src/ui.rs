// What macstyle prints: steps, results, notes and warnings, in colour on a terminal, and the same
// lines in the log of the run when there is one.
use std::fs::File;
use std::io::{IsTerminal, Write};
use std::sync::Mutex;

static LOG: Mutex<Option<File>> = Mutex::new(None);

pub fn color() -> bool {
    std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none()
}

fn paint(code: &str, text: &str) -> String {
    if color() { format!("\x1b[{code}m{text}\x1b[0m") } else { text.to_string() }
}

pub fn bold(text: &str) -> String {
    paint("1", text)
}

/// Every line printed from now on also goes to this file.
pub fn open_log(path: &std::path::Path) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        *LOG.lock().unwrap() = Some(f);
    }
}

pub fn close_log() {
    *LOG.lock().unwrap() = None;
}

fn to_log(plain: &str) {
    if let Some(f) = LOG.lock().unwrap().as_mut() {
        let _ = writeln!(f, "{plain}");
    }
}

pub fn say(line: &str) {
    println!("{line}");
    to_log(line);
}

pub fn step(text: &str) {
    println!("\n{}", paint("1", &format!("==> {text}")));
    to_log(&format!("\n==> {text}"));
}

pub fn ok(text: &str) {
    println!("  {} {text}", paint("32", "✓"));
    to_log(&format!("  ✓ {text}"));
}

pub fn info(text: &str) {
    say(&format!("    {text}"));
}

pub fn warn(text: &str) {
    eprintln!("  {} {text}", paint("33", "!"));
    to_log(&format!("  ! {text}"));
}

pub fn error(text: &str) {
    eprintln!("\n{} {text}", paint("31", "Error:"));
    to_log(&format!("\nError: {text}"));
}

/// Stop with a message (and clean up the unpacked files of this run).
pub fn die(text: &str) -> ! {
    error(text);
    crate::assets::cleanup();
    std::process::exit(1)
}

static ASSUME_YES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_assume_yes(yes: bool) {
    ASSUME_YES.store(yes, std::sync::atomic::Ordering::Relaxed);
}

pub fn assume_yes() -> bool {
    ASSUME_YES.load(std::sync::atomic::Ordering::Relaxed)
}

/// A yes/no question; the default answer is `default` (also with --yes or without a terminal).
pub fn ask(question: &str, default: bool) -> bool {
    if ASSUME_YES.load(std::sync::atomic::Ordering::Relaxed) || !std::io::stdin().is_terminal() {
        return default;
    }
    print!("{question} ");
    let _ = std::io::stdout().flush();
    let mut a = String::new();
    if std::io::stdin().read_line(&mut a).is_err() {
        return default;
    }
    let a = a.trim();
    if a.is_empty() {
        return default;
    }
    matches!(a.chars().next(), Some('y' | 'Y' | 'o' | 'O'))
}

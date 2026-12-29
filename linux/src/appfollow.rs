// macstyle appfollow: Chromium browsers and Electron apps follow the top bar.
//
// On GNOME (Wayland) these apps draw their own title bar and menu, out of reach of AppMenu and
// Unite. As X11 clients with the system title bar they hand their menu to the top bar, and mutter
// draws their title bar, which Unite removes while the window is maximized. This sets that up for
// every such app it finds; its systemd path unit runs it again whenever an app is installed,
// updated or removed.
//
//   launcher  A copy of the app's .desktop file in ~/.local/share/applications, with
//             --ozone-platform=x11 after the program on each Exec line and a marker line naming the
//             source file and its checksum. Rewritten when the source changes, deleted when it is
//             gone. A copy without the marker belongs to the user and is left alone, unless it is
//             exactly what this would write (then it is taken over).
//   settings  The system title bar, written once per setting and only while the app is closed:
//             VS Code and its forks "window.titleBarStyle": "native" and
//             "window.customTitleBarVisibility": "never"; Chromium browsers
//             browser.custom_chrome_frame false in each profile. A value the user set is kept, and a
//             setting the user removes later stays removed.
//
//   macstyle appfollow              scan and apply
//   macstyle appfollow --dry-run    show what it would do, write nothing
//   macstyle appfollow --verbose    also list what needs nothing
//   macstyle appfollow --settle N   wait N seconds first, scan again while the launcher folders
//                                   keep changing (what the systemd units run)
//   macstyle appfollow --skip ID    leave the launcher ID alone from now on (deletes this copy)
//   macstyle appfollow --unskip ID
use crate::files;
use crate::sys::{self, R};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

const FLAG: &str = "--ozone-platform=x11";
pub const MARK: &str = "# macstyle-appfollow: copy of ";

fn kind_name(k: &str) -> &'static str {
    match k {
        "vscode" => "VS Code family",
        "electron" => "Electron app",
        "chromium" => "Chromium browser",
        "gecko" => "Firefox family",
        "cef" => "CEF app",
        "flatpak" => "Flatpak app",
        _ => "app",
    }
}
const ACT_ON: &[&str] = &["vscode", "electron", "chromium"];

/// Chromium browsers: install folder -> (config folder under XDG_CONFIG_HOME, tested).
const CHROMIUM_CONFIG: &[(&str, &str, bool)] = &[
    ("/opt/google/chrome", "google-chrome", true),
    ("/opt/google/chrome-beta", "google-chrome-beta", false),
    ("/opt/google/chrome-unstable", "google-chrome-unstable", false),
    ("/usr/lib64/chromium-browser", "chromium", false),
    ("/usr/lib64/chromium", "chromium", false),
    ("/usr/lib/chromium", "chromium", false),
    ("/opt/brave.com/brave", "BraveSoftware/Brave-Browser", false),
    ("/opt/microsoft/msedge", "microsoft-edge", false),
    ("/opt/vivaldi", "vivaldi", false),
];
const VSCODE_SETTINGS: &[(&str, &str)] = &[("window.titleBarStyle", "native"), ("window.customTitleBarVisibility", "never")];

struct Env {
    home: PathBuf,
    data_home: PathBuf,
    config_home: PathBuf,
    target: PathBuf,
    state_dir: PathBuf,
    state_file: PathBuf,
    backup_dir: PathBuf,
    path_dirs: Vec<PathBuf>,
}

fn env() -> Env {
    let ps = crate::paths::get();
    let state_dir = ps.state_home.join("macstyle-appfollow");
    // Programs are looked up the way GNOME Shell starts them: its PATH has no folder in the home.
    let mut path_dirs: Vec<PathBuf> = Vec::new();
    let home_prefix = format!("{}/", ps.home.display());
    for d in
        sys::env("PATH").split(':').map(String::from).chain(["/usr/local/bin", "/usr/bin", "/bin", "/usr/local/sbin", "/usr/sbin", "/sbin"].map(String::from))
    {
        let p = PathBuf::from(&d);
        if !d.is_empty() && p.is_absolute() && !d.starts_with(&home_prefix) && !path_dirs.contains(&p) {
            path_dirs.push(p);
        }
    }
    Env {
        home: ps.home.clone(),
        data_home: ps.data_home.clone(),
        config_home: ps.config_home.clone(),
        target: ps.data_home.join("applications"),
        state_file: state_dir.join("state.json"),
        backup_dir: state_dir.join("backup"),
        state_dir,
        path_dirs,
    }
}

fn short(e: &Env, p: &Path) -> String {
    let s = p.display().to_string();
    let h = format!("{}/", e.home.display());
    if s.starts_with(&h) { format!("~{}", &s[e.home.display().to_string().len()..]) } else { s }
}

fn normpath(p: &str) -> String {
    let abs = p.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                if parts.last().map(|l| *l != "..").unwrap_or(false) {
                    parts.pop();
                } else if !abs {
                    parts.push("..");
                }
            }
            c => parts.push(c),
        }
    }
    let j = parts.join("/");
    if abs {
        format!("/{j}")
    } else if j.is_empty() {
        ".".into()
    } else {
        j
    }
}

fn source_dirs(e: &Env) -> Vec<PathBuf> {
    let envd = sys::env("XDG_DATA_DIRS");
    let dirs: Vec<String> = if !envd.is_empty() {
        envd.split(':').map(String::from).collect()
    } else {
        vec![
            e.data_home.join("flatpak/exports/share").display().to_string(),
            "/var/lib/flatpak/exports/share".into(),
            "/usr/local/share".into(),
            "/usr/share".into(),
        ]
    };
    let home = normpath(&e.data_home.display().to_string());
    let mut out: Vec<PathBuf> = Vec::new();
    for d in dirs {
        if d.is_empty() {
            continue;
        }
        let d = normpath(&d);
        if d != home && !out.contains(&PathBuf::from(&d)) {
            out.push(PathBuf::from(d));
        }
    }
    out
}

/// os.walk with sorted names: (dirpath, files)
fn walk(root: &Path, out: &mut Vec<(PathBuf, Vec<String>)>) {
    let Ok(rd) = std::fs::read_dir(root) else { return };
    let mut dirs = Vec::new();
    let mut fls = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        // os.walk: a link to a folder counts as a folder (not followed); others as files
        if std::fs::metadata(e.path()).map(|m| m.is_dir()).unwrap_or(false) {
            dirs.push(name);
        } else {
            fls.push(name);
        }
    }
    dirs.sort();
    fls.sort();
    out.push((root.to_path_buf(), fls));
    for d in dirs {
        let p = root.join(&d);
        if std::fs::symlink_metadata(&p).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
            continue;
        }
        walk(&p, out);
    }
}

/// {desktop id: path}, the first file of each id in XDG_DATA_DIRS order (the one GNOME uses).
fn scan_sources(e: &Env) -> BTreeMap<String, PathBuf> {
    let mut found: BTreeMap<String, PathBuf> = BTreeMap::new();
    for d in source_dirs(e) {
        let root = d.join("applications");
        let mut w = Vec::new();
        walk(&root, &mut w);
        for (dirpath, fls) in w {
            for f in fls {
                if f.ends_with(".desktop") {
                    let path = dirpath.join(&f);
                    let rel = path.strip_prefix(&root).unwrap().to_string_lossy().replace('/', "-");
                    found.entry(rel).or_insert(path);
                }
            }
        }
    }
    found
}

fn fingerprint(e: &Env) -> Vec<(PathBuf, i128)> {
    let mut out = Vec::new();
    for d in source_dirs(e) {
        let mut w = Vec::new();
        walk(&d.join("applications"), &mut w);
        for (dirpath, _) in w {
            if let Ok(m) = std::fs::metadata(&dirpath) {
                use std::os::unix::fs::MetadataExt;
                out.push((dirpath, m.mtime() as i128 * 1_000_000_000 + m.mtime_nsec() as i128));
            }
        }
    }
    out
}

// --- desktop files -------------------------------------------------------------------------------

fn read_file(p: &Path) -> Option<(Vec<u8>, String)> {
    let data = std::fs::read(p).ok()?;
    let text = String::from_utf8_lossy(&data).into_owned();
    Some((data, text))
}

fn main_group(text: &str) -> BTreeMap<String, String> {
    let mut group: Option<String> = None;
    let mut keys = BTreeMap::new();
    for ln in text.lines() {
        let s = ln.trim();
        if s.starts_with('[') {
            group = Some(match s.find(']') {
                Some(i) => s[1..i].to_string(),
                None => s.strip_prefix('[').unwrap_or(s).to_string(),
            });
        } else if group.as_deref() == Some("Desktop Entry") && s.contains('=') && !s.starts_with('#') {
            let (k, v) = s.split_once('=').unwrap();
            keys.entry(k.trim().to_string()).or_insert_with(|| v.trim().to_string());
        }
    }
    keys
}

/// Desktop-file string escapes undone; pos[i] is where character i starts in raw (in chars).
fn unescape_string(raw: &[char]) -> (Vec<char>, Vec<usize>) {
    let (mut out, mut pos) = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == '\\' && i + 1 < raw.len() && matches!(raw[i + 1], 's' | 'n' | 't' | 'r' | '\\') {
            out.push(match raw[i + 1] {
                's' => ' ',
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                _ => '\\',
            });
            pos.push(i);
            i += 2;
        } else {
            out.push(raw[i]);
            pos.push(i);
            i += 1;
        }
    }
    pos.push(raw.len());
    (out, pos)
}

/// Words of an Exec value as (start, end, text), with the spec's double quotes and escapes.
fn exec_words(v: &[char]) -> Vec<(usize, usize, String)> {
    let mut words = Vec::new();
    let (mut i, n) = (0, v.len());
    while i < n {
        if matches!(v[i], ' ' | '\t' | '\n') {
            i += 1;
            continue;
        }
        let start = i;
        let mut buf = String::new();
        while i < n && !matches!(v[i], ' ' | '\t' | '\n') {
            if v[i] == '"' {
                i += 1;
                while i < n && v[i] != '"' {
                    if v[i] == '\\' && i + 1 < n && matches!(v[i + 1], '"' | '`' | '$' | '\\') {
                        i += 1;
                    }
                    buf.push(v[i]);
                    i += 1;
                }
                i += 1;
            } else {
                buf.push(v[i]);
                i += 1;
            }
        }
        words.push((start, i.min(n), buf));
    }
    words
}

fn basename(s: &str) -> &str {
    s.rsplit('/').next().unwrap_or(s)
}

/// Index of the program word, after an "env NAME=VALUE ..." prefix.
fn program_index(words: &[(usize, usize, String)]) -> Option<usize> {
    let mut k = 0;
    if !words.is_empty() && basename(&words[0].2) == "env" {
        k = 1;
        while k < words.len() {
            let w = words[k].2.as_str();
            if ["-i", "--ignore-environment", "-0", "--null"].contains(&w) {
                k += 1;
            } else if w == "-u" || w == "--unset" {
                k += 2;
            } else if w.starts_with('-') {
                return None;
            } else if w.contains('=') {
                k += 1;
            } else {
                break;
            }
        }
    }
    (k < words.len()).then_some(k)
}

fn resolve_program(e: &Env, word: &str) -> Option<PathBuf> {
    let path = if word.contains('/') {
        word.starts_with('/').then(|| PathBuf::from(word))
    } else {
        e.path_dirs.iter().map(|d| d.join(word)).find(|p| p.is_file() && sys::is_exec(p))
    }?;
    if !path.exists() {
        return None;
    }
    std::fs::canonicalize(&path).ok()
}

fn script_paths(p: &Path) -> Vec<String> {
    use std::io::Read;
    let Ok(f) = std::fs::File::open(p) else { return vec![] };
    let mut head = Vec::new();
    let _ = f.take(65536).read_to_end(&mut head);
    if !head.starts_with(b"#!") {
        return vec![];
    }
    let text = String::from_utf8_lossy(&head);
    let re = fancy_regex::Regex::new(r"(?<![\w$/])(/(?:[\w.+-]+/)*[\w.+-]+)").unwrap();
    re.captures_iter(text.as_ref()).filter_map(|c| c.ok()).map(|c| c[1].to_string()).collect()
}

fn vscode_product(d: &Path) -> Option<Map<String, Value>> {
    let text = std::fs::read_to_string(d.join("resources/app/product.json")).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let o = v.as_object()?.clone();
    let ok = |k: &str| o.get(k).map(|x| !x.is_null() && x != &json!("") && x != &json!(false)).unwrap_or(false);
    (ok("nameShort") && ok("dataFolderName")).then_some(o)
}

fn kind_of(d: &Path) -> Option<&'static str> {
    let has = |p: &str| d.join(p).exists();
    if has("libxul.so") {
        return Some("gecko");
    }
    if has("libcef.so") {
        return Some("cef");
    }
    if !(has("chrome_100_percent.pak") || (has("resources.pak") && has("icudtl.dat"))) {
        return None;
    }
    if vscode_product(d).is_some() {
        return Some("vscode");
    }
    if has("resources/app.asar") || has("resources/app") {
        return Some("electron");
    }
    Some("chromium")
}

/// (install folder, kind) of a program, from the files next to it.
fn detect(real: &Path) -> Option<(PathBuf, &'static str)> {
    let first = real.parent()?.to_path_buf();
    let mut cands = vec![first.clone()];
    if first.file_name().map(|n| n == "bin").unwrap_or(false) {
        cands.push(first.parent()?.to_path_buf());
    }
    let name = real.file_name()?.to_string_lossy().into_owned();
    for p in script_paths(real) {
        for c in [PathBuf::from(&p), PathBuf::from(&p).join(&name)] {
            if c.file_name().map(|n| n.to_string_lossy() == name).unwrap_or(false)
                && c.is_dir()
                && let Ok(r) = std::fs::canonicalize(&c)
            {
                cands.push(r);
            }
        }
    }
    let mut seen = HashSet::new();
    for d in cands {
        if seen.insert(d.clone())
            && let Some(k) = kind_of(&d)
        {
            return Some((d, k));
        }
    }
    None
}

struct App {
    id: String,
    path: PathBuf,
    data: Vec<u8>,
    text: String,
    dbus: bool,
    kind: Option<&'static str>,
    dir: String,
    missing: Option<String>,
    product: Option<Map<String, Value>>,
}

fn classify(e: &Env, id: &str, path: &Path) -> Option<App> {
    let (data, text) = read_file(path)?;
    let keys = main_group(&text);
    if keys.get("Type").map(String::as_str) != Some("Application")
        || keys.get("Hidden").map(|h| h.to_lowercase() == "true").unwrap_or(false)
        || !keys.contains_key("Exec")
    {
        return None;
    }
    let mut app = App {
        id: id.into(),
        path: path.into(),
        data,
        dbus: keys.get("DBusActivatable").map(|v| v.to_lowercase() == "true").unwrap_or(false),
        text,
        kind: None,
        dir: String::new(),
        missing: None,
        product: None,
    };
    let exec: Vec<char> = keys["Exec"].chars().collect();
    let words = exec_words(&unescape_string(&exec).0);
    let k = program_index(&words)?;
    let prog = words[k].2.clone();
    if basename(&prog) == "flatpak" && words[k + 1..].iter().any(|w| w.2 == "run") {
        let refs: Vec<&String> = words.get(k + 2..).unwrap_or(&[]).iter().map(|w| &w.2).filter(|w| !w.starts_with('-')).collect();
        app.kind = Some("flatpak");
        app.dir = refs.first().map(|s| s.to_string()).unwrap_or_else(|| "?".into());
        return Some(app);
    }
    let Some(real) = resolve_program(e, &prog) else {
        app.missing = Some(prog);
        return Some(app);
    };
    let (d, kind) = detect(&real)?;
    app.kind = Some(kind);
    app.dir = d.display().to_string();
    if kind == "vscode" {
        app.product = vscode_product(&d);
    }
    Some(app)
}

/// Split a line as EXEC_RE does: (prefix, value, line end), or None if it is not an Exec line.
fn exec_line(line: &str) -> Option<(String, String, String)> {
    let re = regex::Regex::new(r"(?s)\A(Exec[ \t]*=[ \t]*)(.*?)(\r?\n)?\z").unwrap();
    let c = re.captures(line)?;
    Some((c[1].to_string(), c[2].to_string(), c.get(3).map(|m| m.as_str().to_string()).unwrap_or_default()))
}

/// An Exec line with FLAG after its program; (line, None) or (unchanged line, reason).
fn add_flag(e: &Env, line: &str, app_dir: &str) -> (String, Option<&'static str>) {
    let Some((pre, raw, end)) = exec_line(line) else { return (line.into(), Some("no program found")) };
    let rawc: Vec<char> = raw.chars().collect();
    let (value, pos) = unescape_string(&rawc);
    let words = exec_words(&value);
    let Some(k) = program_index(&words) else { return (line.into(), Some("no program found")) };
    if words.iter().any(|w| w.2 == "--ozone-platform" || w.2.starts_with("--ozone-platform=")) {
        return (line.into(), Some("has its own --ozone-platform"));
    }
    let same = resolve_program(e, &words[k].2).and_then(|r| detect(&r)).map(|(d, _)| d.display().to_string() == app_dir).unwrap_or(false);
    if !same {
        return (line.into(), Some("starts another program"));
    }
    let at = pos[words[k].1];
    let head: String = rawc[..at].iter().collect();
    let tail: String = rawc[at..].iter().collect();
    (format!("{pre}{head} {FLAG}{tail}{end}"), None)
}

fn make_copy(e: &Env, app: &App) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut notes = Vec::new();
    for ln in app.text.split_inclusive('\n') {
        let mut ln = ln.to_string();
        if exec_line(&ln).is_some() {
            let (new, why) = add_flag(e, &ln, &app.dir);
            if let Some(why) = why {
                notes.push(format!("Exec line left as it is ({why}): {}", ln.trim()));
            }
            ln = new;
        }
        out.push_str(&ln);
    }
    let sha = sys::sha256(&app.data);
    let head = format!(
        "{MARK}{} (sha256 {sha})\n# with {FLAG} on each Exec line: the app runs as an X11 client, so its menu and window buttons\n# go to the top bar. Rewritten when the source changes, deleted when it is gone. To keep a version of your\n# own, delete these four lines. To stop this for the app: macstyle appfollow --skip {}\n",
        app.path.display(),
        app.id
    );
    (head + &out, notes)
}

/// Source path named by the marker, or None for a file that is not this tool's copy.
fn our_source(p: &Path) -> Option<String> {
    let text = std::fs::read(p).ok()?;
    let text = String::from_utf8_lossy(&text);
    let first = text.split_inclusive('\n').next().unwrap_or("");
    let rest = first.strip_prefix(MARK)?;
    Some(rest.split(" (sha256 ").next().unwrap_or("").to_string())
}

fn body(text: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut i = 0;
    while i < lines.len() && (lines[i].starts_with('#') || lines[i].trim().is_empty()) {
        i += 1;
    }
    lines[i..].concat()
}

// --- settings ------------------------------------------------------------------------------------

/// VS Code's settings.json (comments, trailing commas) as plain JSON.
pub fn jsonc_to_json(text: &str) -> String {
    let t: Vec<char> = text.chars().collect();
    let n = t.len();
    let starts = |j: usize, s: &str| s.chars().enumerate().all(|(k, c)| j + k < n && t[j + k] == c);
    let skip_blank = |mut j: usize| -> usize {
        while j < n {
            if starts(j, "//") {
                j = (j..n).find(|&k| t[k] == '\n').unwrap_or(n);
            } else if starts(j, "/*") {
                j = (j + 2..n).find(|&k| starts(k, "*/")).map(|k| k + 2).unwrap_or(n);
            } else if matches!(t[j], ' ' | '\t' | '\r' | '\n') {
                j += 1;
            } else {
                break;
            }
        }
        j
    };
    let mut out = String::new();
    let mut i = 0;
    while i < n {
        let c = t[i];
        if c == '"' {
            let mut j = i + 1;
            while j < n && t[j] != '"' {
                j += if t[j] == '\\' { 2 } else { 1 };
            }
            out.extend(&t[i..(j + 1).min(n)]);
            i = j + 1;
        } else if starts(i, "//") || starts(i, "/*") {
            let j = skip_blank(i);
            out.push(' ');
            i = j;
        } else if c == ',' && skip_blank(i + 1) < n && matches!(t[skip_blank(i + 1)], '}' | ']') {
            i += 1;
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

/// Byte index of the first '{' outside strings and comments.
fn first_brace(text: &str) -> Option<usize> {
    let b = text.as_bytes();
    let n = b.len();
    let mut i = 0;
    while i < n {
        if b[i] == b'"' {
            let mut j = i + 1;
            while j < n && b[j] != b'"' {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            i = j + 1;
        } else if text[i..].starts_with("//") {
            i = text[i..].find('\n').map(|k| i + k).unwrap_or(n);
        } else if text[i..].starts_with("/*") {
            i = text[i + 2..].find("*/").map(|k| i + 2 + k + 2).unwrap_or(n);
        } else if b[i] == b'{' {
            return Some(i);
        } else {
            i += 1;
        }
    }
    None
}

/// True while a process of this user runs a program from the app's install folder.
pub fn running(app_dir: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    let me = sys::uid();
    let prefix = format!("{app_dir}/");
    let Ok(rd) = std::fs::read_dir("/proc") else { return false };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if std::fs::metadata(e.path()).map(|m| m.uid() != me).unwrap_or(true) {
            continue;
        }
        let Ok(exe) = std::fs::read_link(e.path().join("exe")) else { continue };
        let exe = exe.display().to_string();
        let exe = exe.strip_suffix(" (deleted)").unwrap_or(&exe).to_string();
        if exe.starts_with(&prefix) && !basename(&exe).contains("crashpad") {
            return true;
        }
    }
    false
}

fn ts() -> String {
    let t = sys::now();
    format!("{:04}-{:02}-{:02} {:02}:{:02}", t.year, t.month, t.day, t.hour, t.minute)
}

fn dumps(v: &Value) -> String {
    serde_json::to_string(v).unwrap()
}

struct Run {
    e: Env,
    dry: bool,
    verbose: bool,
    skip: Vec<String>,
    settings: BTreeMap<String, String>,
    changed: bool,
    waiting: bool,
}

impl Run {
    fn new(dry: bool, verbose: bool) -> Run {
        let e = env();
        let st: Value = std::fs::read_to_string(&e.state_file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
        let skip = st.get("skip").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
        let settings = st
            .get("settings")
            .and_then(Value::as_object)
            .map(|o| o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect())
            .unwrap_or_default();
        Run { e, dry, verbose: dry || verbose, skip, settings, changed: false, waiting: false }
    }

    fn save_state(&self) -> R<()> {
        if self.dry || !self.changed {
            return Ok(());
        }
        files::mkdir_p(&self.e.state_dir)?;
        let mut o = Map::new();
        o.insert("settings".into(), Value::Object(self.settings.iter().map(|(k, v)| (k.clone(), json!(v))).collect()));
        o.insert("skip".into(), json!(self.skip));
        let mut buf = Vec::new();
        let fmt = serde_json::ser::PrettyFormatter::with_indent(b" ");
        let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
        serde::Serialize::serialize(&Value::Object(o), &mut ser).map_err(|e| e.to_string())?;
        files::write_atomic(&self.e.state_file, &(String::from_utf8_lossy(&buf).into_owned() + "\n"), Some(0o644))
    }

    fn note(&mut self, path: &Path, key: &str, what: &str) {
        self.settings.insert(format!("{}#{key}", path.display()), format!("{what}, {}", ts()));
        self.changed = true;
    }

    fn done(&self, path: &Path, key: &str) -> bool {
        self.settings.contains_key(&format!("{}#{key}", path.display()))
    }

    fn say(&self, line: &str) {
        crate::ui::say(line);
    }

    fn info(&self, line: &str) {
        if self.verbose {
            self.say(line);
        }
    }

    fn backup_once(&self, path: &Path) -> R<()> {
        files::mkdir_p(&self.e.backup_dir)?;
        let dst = self.e.backup_dir.join(path.display().to_string().trim_matches('/').replace('/', "%"));
        if !dst.exists() {
            std::fs::copy(path, &dst).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn launchers(&mut self, apps: &[App]) -> R<()> {
        let mut wanted = HashSet::new();
        for app in apps {
            let Some(kind) = app.kind.filter(|k| ACT_ON.contains(k)) else { continue };
            let head = format!("{:<40} {}, {}", app.id, kind_name(kind), app.dir);
            if self.skip.contains(&app.id) {
                self.info(&format!("{head}\n  launcher: skipped (macstyle appfollow --skip)"));
                continue;
            }
            wanted.insert(app.id.clone());
            let (content, notes) = make_copy(&self.e, app);
            let dst = self.e.target.join(&app.id);
            let act: Option<&str> = if files::exists(&dst) {
                let cur = read_file(&dst).map(|(_, t)| t);
                if our_source(&dst).is_some() {
                    Some(if cur.as_deref() == Some(content.as_str()) { "up to date" } else { "rewrite (source or rule changed)" })
                } else if cur.as_deref().map(|c| body(c) == body(&content)).unwrap_or(false) {
                    Some("take over (a copy with the same lines, without the marker)")
                } else {
                    self.info(&format!("{head}\n  launcher: {} is the user's own copy, left alone", short(&self.e, &dst)));
                    None
                }
            } else {
                Some("create")
            };
            match act {
                Some("up to date") => self.info(&format!("{head}\n  launcher: up to date {}", short(&self.e, &dst))),
                Some(act) => {
                    self.say(&format!("{head}\n  launcher: {act} {}", short(&self.e, &dst)));
                    for ln in content.lines().filter(|l| exec_line(l).is_some()) {
                        self.say(&format!("    {}", ln.trim()));
                    }
                    if !self.dry {
                        files::mkdir_p(&self.e.target)?;
                        files::write_atomic(&dst, &content, Some(0o644))?;
                    }
                }
                None => {}
            }
            for n in &notes {
                self.info(&format!("  {n}"));
            }
            if app.dbus {
                self.info("  note: DBusActivatable=true, GNOME may start it without the Exec line");
            }
        }
        if self.e.target.is_dir() {
            let mut names: Vec<String> =
                std::fs::read_dir(&self.e.target).map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
            names.sort();
            for f in names {
                let path = self.e.target.join(&f);
                if f.ends_with(".desktop")
                    && !wanted.contains(&f)
                    && let Some(src) = our_source(&path)
                {
                    self.say(&format!("{f:<40} launcher: delete {} (source {src} gone, skipped or no longer such an app)", short(&self.e, &path)));
                    if !self.dry {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }
        }
        Ok(())
    }

    fn settings_step(&mut self, apps: &[App]) -> R<()> {
        let mut seen = HashSet::new();
        for app in apps {
            if matches!(app.kind, Some("vscode") | Some("chromium")) && !seen.contains(&app.dir) && !self.skip.contains(&app.id) {
                seen.insert(app.dir.clone());
                if app.kind == Some("vscode") { self.vscode(app)? } else { self.chromium(app)? }
            }
        }
        Ok(())
    }

    fn vscode(&mut self, app: &App) -> R<()> {
        let name = app.product.as_ref().and_then(|p| p.get("nameShort")).and_then(Value::as_str).unwrap_or("Code").to_string();
        let path = self.e.config_home.join(&name).join("User/settings.json");
        let todo: Vec<(&str, &str)> = VSCODE_SETTINGS.iter().filter(|(k, _)| !self.done(&path, k)).cloned().collect();
        let head = format!("  setting: {} ", short(&self.e, &path));
        if todo.is_empty() {
            self.info(&format!("{head}done earlier"));
            return Ok(());
        }
        let (text, data): (Option<String>, Map<String, Value>) = if path.exists() {
            let Some((_, text)) = read_file(&path) else {
                self.say(&format!("{head}could not be read, not changed"));
                return Ok(());
            };
            match serde_json::from_str::<Value>(&jsonc_to_json(&text)) {
                Ok(Value::Object(o)) => (Some(text), o),
                _ => {
                    self.say(&format!("{head}could not be read, not changed"));
                    return Ok(());
                }
            }
        } else {
            (None, Map::new())
        };
        let mut add = Vec::new();
        for (k, v) in todo {
            if let Some(cur) = data.get(k) {
                self.say(&format!("{head}{k}: already {}, noted", dumps(cur)));
                if !self.dry {
                    self.note(&path, k, &format!("found {}", dumps(cur)));
                }
            } else {
                add.push((k, v));
            }
        }
        if add.is_empty() {
            return Ok(());
        }
        if running(&app.dir) {
            self.say(&format!("{head}{}: waiting, the app is running", add.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", ")));
            self.waiting = true;
            return Ok(());
        }
        self.say(&format!(
            "{head}{}{}",
            add.iter().map(|(k, v)| format!("{k}: set {}", dumps(&json!(v)))).collect::<Vec<_>>().join(", "),
            if text.is_none() { " (new file)" } else { "" }
        ));
        if self.dry {
            return Ok(());
        }
        let new = match &text {
            None => {
                files::mkdir_p(path.parent().unwrap())?;
                format!("{{\n{}\n}}\n", add.iter().map(|(k, v)| format!("    {}: {}", dumps(&json!(k)), dumps(&json!(v)))).collect::<Vec<_>>().join(",\n"))
            }
            Some(text) => {
                let Some(at) = first_brace(text) else {
                    self.say(&format!("{head}edit did not check out, not written"));
                    return Ok(());
                };
                let after = &text[at + 1..];
                let indent = regex::Regex::new(r"\n([ \t]+)\S").unwrap().captures(after).map(|c| c[1].to_string()).unwrap_or_else(|| "    ".into());
                let lines: String = add.iter().map(|(k, v)| format!("\n{indent}{}: {},", dumps(&json!(k)), dumps(&json!(v)))).collect();
                let lines = if data.is_empty() { lines[..lines.len() - 1].to_string() } else { lines };
                let new = format!("{}{lines}{after}", &text[..at + 1]);
                let check: Option<Map<String, Value>> = serde_json::from_str::<Value>(&jsonc_to_json(&new)).ok().and_then(|v| v.as_object().cloned());
                let good = check.map(|c| add.iter().all(|(k, v)| c.get(*k) == Some(&json!(v))) && c.len() == data.len() + add.len()).unwrap_or(false);
                if !good {
                    self.say(&format!("{head}edit did not check out, not written"));
                    return Ok(());
                }
                self.backup_once(&path)?;
                new
            }
        };
        files::write_atomic(&path, &new, if text.is_some() { None } else { Some(0o644) })?;
        for (k, v) in add {
            self.note(&path, k, &format!("set {}", dumps(&json!(v))));
        }
        Ok(())
    }

    fn chromium(&mut self, app: &App) -> R<()> {
        let Some((_, sub, tested)) = CHROMIUM_CONFIG.iter().find(|(d, _, _)| *d == app.dir) else {
            self.info("  setting: config folder unknown, launcher only (in the browser: Settings > Appearance > \"Use system title bar and borders\")");
            return Ok(());
        };
        let base = self.e.config_home.join(sub);
        let key = "browser.custom_chrome_frame";
        let profiles: Vec<String> = std::fs::read_to_string(base.join("Local State"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.get("profile")?.get("info_cache")?.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()))
            .map(|mut v| {
                v.sort();
                v
            })
            .unwrap_or_default();
        let is_running = running(&app.dir);
        if profiles.is_empty() && !base.join("Default").exists() {
            let path = base.join("Default/Preferences");
            if !tested || self.done(&path, key) {
                self.info(&format!("  setting: {} not there yet{}", short(&self.e, &base), if *tested { "" } else { " (folder untested)" }));
            } else if is_running {
                self.say(&format!("  setting: {} waiting, the browser is running", short(&self.e, &path)));
                self.waiting = true;
            } else {
                self.say(&format!("  setting: {} {key}: set false (new file, before the first start)", short(&self.e, &path)));
                if !self.dry {
                    files::mkdir_p(path.parent().unwrap())?;
                    files::write_atomic(&path, "{\"browser\":{\"custom_chrome_frame\":false}}", Some(0o600))?;
                    self.note(&path, key, "set false (new file)");
                }
            }
            return Ok(());
        }
        for p in profiles {
            let path = base.join(&p).join("Preferences");
            let head = format!("  setting: {} ", short(&self.e, &path));
            if self.done(&path, key) {
                self.info(&format!("{head}done earlier"));
                continue;
            }
            let prefs = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
            let Some(Value::Object(mut prefs)) = prefs else {
                self.say(&format!("{head}not readable yet, later"));
                continue;
            };
            let browser = prefs.entry("browser").or_insert_with(|| json!({}));
            let Some(browser) = browser.as_object_mut() else {
                self.say(&format!("{head}not readable yet, later"));
                continue;
            };
            if let Some(cur) = browser.get("custom_chrome_frame") {
                let cur = dumps(cur);
                self.say(&format!("{head}{key}: already {cur}, noted"));
                if !self.dry {
                    self.note(&path, key, &format!("found {cur}"));
                }
                continue;
            }
            if is_running {
                self.say(&format!("{head}waiting, the browser is running"));
                self.waiting = true;
                continue;
            }
            self.say(&format!("{head}{key}: set false"));
            if !self.dry {
                self.backup_once(&path)?;
                browser.insert("custom_chrome_frame".into(), json!(false));
                files::write_atomic(&path, &serde_json::to_string(&Value::Object(prefs)).unwrap(), None)?;
                self.note(&path, key, "set false");
            }
        }
        Ok(())
    }

    fn scan_once(&mut self) -> R<bool> {
        let apps: Vec<App> = scan_sources(&self.e).iter().filter_map(|(id, p)| classify(&self.e, id, p)).collect();
        self.launchers(&apps)?;
        self.settings_step(&apps)?;
        let mut missing = false;
        for a in apps.iter().filter(|a| !a.kind.map(|k| ACT_ON.contains(&k)).unwrap_or(false)) {
            match a.kind {
                Some(k) => self.info(&format!("{:<40} {}, {}: no rule yet, nothing done", a.id, kind_name(k), a.dir)),
                None => {
                    missing = true;
                    self.info(&format!("{:<40} program {} not found (yet), nothing done", a.id, a.missing.as_deref().unwrap_or("?")));
                }
            }
        }
        self.save_state()?;
        Ok(missing)
    }
}

pub fn run(argv: &[String]) -> R<()> {
    let has = |o: &str| argv.iter().any(|a| a == o);
    let dry = has("--dry-run");
    let verbose = has("--verbose");
    let mut run = Run::new(dry, verbose);
    for opt in ["--skip", "--unskip"] {
        if let Some(i) = argv.iter().position(|a| a == opt) {
            let mut id = argv.get(i + 1).cloned().ok_or_else(|| format!("{opt} needs a launcher id"))?;
            if !id.ends_with(".desktop") {
                id.push_str(".desktop");
            }
            if opt == "--skip" && !run.skip.contains(&id) {
                run.skip.push(id);
            } else if opt == "--unskip" {
                run.skip.retain(|s| *s != id);
            }
            run.changed = true;
        }
    }
    let Some(i) = argv.iter().position(|a| a == "--settle") else {
        run.scan_once()?;
        return Ok(());
    };
    let secs: f64 = argv.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(3.0);
    sys::sleep_secs(secs);
    for _ in 0..12 {
        // at most about a minute of follow-up scans
        let before = fingerprint(&run.e);
        let missing = run.scan_once()?;
        if fingerprint(&run.e) == before && !missing {
            break;
        }
        sys::sleep_secs(5.0);
        run = Run::new(dry, verbose);
    }
    Ok(())
}

// --- undo ------------------------------------------------------------------------------------------

fn chrome_running(prefs: &Path) -> bool {
    prefs.parent().and_then(|p| p.parent()).map(|root| files::exists(&root.join("SingletonLock"))).unwrap_or(false)
}

/// Undo what appfollow did: its launcher copies and the settings it wrote. A setting it only found
/// (already set by you) stays.
pub fn undo() -> R<()> {
    let e = env();
    let mut removed = 0;
    if e.target.is_dir() {
        let mut names: Vec<String> =
            std::fs::read_dir(&e.target).map(|rd| rd.flatten().map(|x| x.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
        names.sort();
        for n in names {
            let p = e.target.join(&n);
            if n.ends_with(".desktop") && p.is_file() && files::read(&p).lines().any(|l| l.starts_with(MARK)) {
                std::fs::remove_file(&p).map_err(|x| x.to_string())?;
                removed += 1;
            }
        }
    }
    crate::ui::info(&format!("launcher copies removed: {removed}"));
    let Some(st) = std::fs::read_to_string(&e.state_file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return Ok(()) };
    let Some(settings) = st.get("settings").and_then(Value::as_object) else { return Ok(()) };
    for (item, what) in settings {
        let what = what.as_str().unwrap_or("");
        if let Err(x) = undo_setting(item, what) {
            crate::ui::info(&format!("{item}: left as it is ({x})"));
        }
    }
    Ok(())
}

fn undo_setting(item: &str, what: &str) -> R<()> {
    let Some(rest) = what.strip_prefix("set ") else { return Ok(()) };
    let Some((path, key)) = item.rsplit_once('#') else { return Ok(()) };
    let mut de = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
    let value = de.next().ok_or("no value")?.map_err(|x| x.to_string())?;
    let path = Path::new(path);
    if !path.exists() {
        return Ok(());
    }
    if path.to_string_lossy().ends_with("settings.json") {
        let text = files::read(path);
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text).to_string();
        let cur: Value = serde_json::from_str(&crate::vscode::strip_jsonc(&text)).map_err(|x| x.to_string())?;
        if cur.get(key) == Some(&value) {
            let new = crate::vscode::remove_top_level(&text, key);
            serde_json::from_str::<Value>(&crate::vscode::strip_jsonc(&new)).map_err(|x| x.to_string())?;
            files::write_atomic(path, &new, None)?;
            crate::ui::info(&format!("{}: {key} removed", path.display()));
        }
    } else if path.to_string_lossy().ends_with("Preferences") {
        if chrome_running(path) {
            crate::ui::info(&format!("{}: browser open, close it and set \"Use system title bar and borders\" off by hand", path.display()));
            return Ok(());
        }
        let mut data: Value = serde_json::from_str(&files::read(path)).map_err(|x| x.to_string())?;
        let (section, leaf) = key.split_once('.').unwrap_or((key, ""));
        let matches = data.get(section).and_then(|s| s.get(leaf)) == Some(&value);
        if matches {
            let obj = data.as_object_mut().ok_or("not an object")?;
            let sec = obj.get_mut(section).and_then(Value::as_object_mut).ok_or("not an object")?;
            sec.remove(leaf);
            if sec.is_empty() {
                obj.remove(section);
            }
            if obj.is_empty() {
                std::fs::remove_file(path).map_err(|x| x.to_string())?;
            } else {
                files::write_atomic(path, &serde_json::to_string(&data).unwrap(), None)?;
            }
            crate::ui::info(&format!("{}: {key} removed", path.display()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exec_words_and_flag_position() {
        let v: Vec<char> = r#"env FOO=1 "/opt/My App/app" %U"#.chars().collect();
        let w = exec_words(&v);
        assert_eq!(w[2].2, "/opt/My App/app");
        assert_eq!(program_index(&w), Some(2));
    }
    #[test]
    fn jsonc() {
        let t = "{\n // c\n \"a\": 1, /* x */\n \"b\": [1,2,],\n}";
        let v: Value = serde_json::from_str(&jsonc_to_json(t)).unwrap();
        assert_eq!(v["b"][1], 2);
        assert_eq!(first_brace("// {\n{"), Some(5));
    }
}

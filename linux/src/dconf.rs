// GNOME settings: gsettings and dconf, GVariant string lists, `dconf dump` files, and the jobs of
// the shell version's lib/dconf-tool.py (switching extensions on and off, the dock's favourites,
// putting keys back as they were).
use crate::sys::{self, R};

pub fn gget(schema: &str, key: &str) -> String {
    sys::out("gsettings", &["get", schema, key])
}

pub fn gset(schema: &str, key: &str, value: &str) -> R<()> {
    let (ok, _, err) = sys::capture("gsettings", &["set", schema, key, value]);
    if ok { Ok(()) } else { Err(format!("gsettings set {schema} {key} {value}: {}", err.trim())) }
}

/// Does this schema (and key) exist on this computer?
pub fn has_key(schema: &str, key: &str) -> bool {
    let (ok, out, _) = sys::capture("gsettings", &["list-keys", schema]);
    ok && out.lines().any(|l| l.trim() == key)
}

pub fn has_schema(schema: &str) -> bool {
    sys::out("gsettings", &["list-schemas"]).lines().any(|l| l.trim() == schema)
}

pub fn read(key: &str) -> String {
    sys::out("dconf", &["read", key])
}

pub fn write(key: &str, value: &str) -> R<()> {
    let (ok, _, err) = sys::capture("dconf", &["write", key, value]);
    if ok { Ok(()) } else { Err(format!("dconf write {key} {value}: {}", err.trim())) }
}

pub fn reset(key: &str) -> R<()> {
    let (ok, _, err) = sys::capture("dconf", &["reset", key]);
    if ok { Ok(()) } else { Err(format!("dconf reset {key}: {}", err.trim())) }
}

pub fn reset_dir(dir: &str) -> R<()> {
    let (ok, _, err) = sys::capture("dconf", &["reset", "-f", dir]);
    if ok { Ok(()) } else { Err(format!("dconf reset -f {dir}: {}", err.trim())) }
}

pub fn load(dir: &str, text: &str) -> R<()> {
    sys::feed("dconf", &["load", dir], text)
}

pub fn dump(dir: &str) -> R<String> {
    let (ok, out, err) = sys::capture("dconf", &["dump", dir]);
    if ok { Ok(out) } else { Err(format!("dconf dump {dir}: {}", err.trim())) }
}

/// A GVariant text value as a list of strings: "['a', 'b']", "@as []" or "".
pub fn parse_strv(text: &str) -> Vec<String> {
    let mut t = text.trim();
    if let Some(rest) = t.strip_prefix("@as") {
        t = rest.trim();
    }
    let mut out = Vec::new();
    let chars: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' || c == '"' {
            let q = c;
            let mut s = String::new();
            i += 1;
            while i < chars.len() && chars[i] != q {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    s.push(match chars[i] {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                } else {
                    s.push(chars[i]);
                }
                i += 1;
            }
            out.push(s);
        }
        i += 1;
    }
    out
}

pub fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
}

pub fn format_strv(items: &[String]) -> String {
    if items.is_empty() { "@as []".into() } else { format!("[{}]", items.iter().map(|s| quote(s)).collect::<Vec<_>>().join(", ")) }
}

/// A list key of org.gnome.shell as GNOME has it in effect (gsettings, so a default that the
/// distribution sets counts).
fn shell_list(name: &str) -> Vec<String> {
    parse_strv(&gget("org.gnome.shell", name))
}

/// Switch on ENABLE (taking them out of disabled-extensions); switch off DISABLE if they are on.
pub fn enable_extensions(enable: &[String], disable: &[String]) -> R<()> {
    let was_on = shell_list("enabled-extensions");
    let mut off = shell_list("disabled-extensions");
    let mut on: Vec<String> = was_on.iter().filter(|u| !disable.contains(u)).cloned().collect();
    on.extend(enable.iter().filter(|u| !was_on.contains(u)).cloned());
    off.retain(|u| !enable.contains(u));
    for u in disable {
        if !off.contains(u) && was_on.contains(u) {
            off.push(u.clone());
        }
    }
    write("/org/gnome/shell/enabled-extensions", &format_strv(&on))?;
    write("/org/gnome/shell/disabled-extensions", &format_strv(&off))
}

/// Add a launcher to the end of the dock's favourites, once.
pub fn add_favorite(app: &str) -> R<()> {
    let mut fav = shell_list("favorite-apps");
    if !fav.iter().any(|f| f == app) {
        fav.push(app.into());
        write("/org/gnome/shell/favorite-apps", &format_strv(&fav))?;
    }
    Ok(())
}

/// Add ITEM to the string list at the dconf KEY, once.
pub fn add_to_list(key: &str, item: &str) -> R<()> {
    let mut items = parse_strv(&read(key));
    if !items.iter().any(|i| i == item) {
        items.push(item.into());
        write(key, &format_strv(&items))?;
    }
    Ok(())
}

/// A `dconf dump` file: section -> key -> value text (as Python's configparser read it).
#[derive(Default, Clone)]
pub struct Ini {
    pub sections: Vec<(String, Vec<(String, String)>)>,
}

impl Ini {
    pub fn parse(text: &str) -> Ini {
        let mut ini = Ini::default();
        let mut cur: Option<usize> = None;
        for raw in text.lines() {
            let line = raw.trim_end();
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
                continue;
            }
            if t.starts_with('[') && t.ends_with(']') {
                let name = t[1..t.len() - 1].to_string();
                cur = Some(match ini.sections.iter().position(|(n, _)| *n == name) {
                    Some(i) => i,
                    None => {
                        ini.sections.push((name, Vec::new()));
                        ini.sections.len() - 1
                    }
                });
                continue;
            }
            if let (Some(i), Some((k, v))) = (cur, t.split_once('=')) {
                let (k, v) = (k.trim().to_string(), v.trim().to_string());
                let sec = &mut ini.sections[i].1;
                match sec.iter_mut().find(|(kk, _)| *kk == k) {
                    Some(e) => e.1 = v,
                    None => sec.push((k, v)),
                }
            }
        }
        ini
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections.iter().find(|(n, _)| n == section)?.1.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }
}

/// The top-level dconf folder of each extension a settings file writes to.
pub fn extension_folders(settings: &Ini) -> Vec<String> {
    let mut folders: Vec<String> = Vec::new();
    for (section, _) in &settings.sections {
        let parts: Vec<&str> = section.trim_matches('/').split('/').collect();
        if parts.len() < 5 {
            continue;
        }
        // org/gnome/shell/extensions/NAME[/sub...]; reverse-DNS names keep their whole path
        let depth = if ["com", "org", "io", "net"].contains(&parts[4]) { parts.len() } else { 5 };
        let folder = format!("/{}/", parts[..depth].join("/"));
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders
}

/// Put back the extension folders named in SETTINGS and the KEYS as they were in ORIGINAL (a
/// `dconf dump /` from before the first install); a key or folder that was not there is reset.
pub fn restore(original: &Ini, settings: &Ini, keys: &[String]) -> R<()> {
    for folder in extension_folders(settings) {
        restore_folder(original, &folder)?;
    }
    restore_keys(original, keys)
}

pub fn restore_folder(original: &Ini, folder: &str) -> R<()> {
    reset_dir(folder)?;
    let rel = folder.trim_matches('/');
    let mut lines: Vec<String> = Vec::new();
    for (section, kv) in &original.sections {
        if section == rel || section.starts_with(&format!("{rel}/")) {
            let sub = section[rel.len()..].trim_matches('/');
            lines.push(format!("[{}]", if sub.is_empty() { "/" } else { sub }));
            lines.extend(kv.iter().map(|(k, v)| format!("{k}={v}")));
            lines.push(String::new());
        }
    }
    if !lines.is_empty() {
        load(folder, &(lines.join("\n") + "\n"))?;
    }
    Ok(())
}

pub fn restore_keys(original: &Ini, keys: &[String]) -> R<()> {
    for key in keys {
        let k = key.trim_matches('/');
        let Some((section, name)) = k.rsplit_once('/') else { continue };
        match original.get(section, name) {
            Some(v) => write(key, v)?,
            None => reset(key)?,
        }
    }
    Ok(())
}

/// The macstyle record of the settings before the first install.
pub fn original_ini() -> Option<Ini> {
    let p = crate::paths::get().original.join("dconf.ini");
    std::fs::read_to_string(p).ok().map(|t| Ini::parse(&t))
}

// VS Code (and VSCodium, Code - OSS): one colour from the title bar down, in light and dark.
//
// The system title bar (set by appfollow) is drawn in the GTK theme's colours. These colour blocks
// make VS Code's own top area match it, so there is no seam:
//   light theme in use: bars #f3f3f5 and editor #f7f7f8 (the soft WhiteSur-Light-soft values)
//   dark theme in use:  shell #373737 (WhiteSur-Dark's title bar), side bar, tabs and panel in the
//                       theme's own editor colour
// It also sets window.autoDetectColorScheme, so VS Code follows GNOME's Dark Style. A block or key
// that is already there is left alone. With the terminal, VS Code's terminal runs zsh in the
// macstyle terminal font (these two keys replace other values; the old ones are recorded). Every
// change is recorded, so the undo takes out exactly what was added.
use crate::files;
use crate::sys::{Ctx, R};
use crate::ui;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

const APP_DIRS: &[&str] =
    &["/usr/share/code", "/usr/share/codium", "/usr/share/code-oss", "/usr/lib/code-oss", "/usr/lib/code", "/opt/visual-studio-code", "/opt/vscodium-bin"];

fn light() -> Map<String, Value> {
    let pairs = [
        ("modernUI.shellBackground", "#f3f3f5"),
        ("modernUI.inactiveShellBackground", "#f3f3f5"),
        ("surface.border", "#00000000"),
        ("sideBar.background", "#f3f3f5"),
        ("sideBarSectionHeader.background", "#f3f3f5"),
        ("editorGroupHeader.tabsBackground", "#f3f3f5"),
        ("tab.inactiveBackground", "#f3f3f5"),
        ("panel.background", "#f3f3f5"),
        ("activityBar.background", "#f3f3f5"),
        ("statusBar.background", "#f3f3f5"),
        ("statusBar.noFolderBackground", "#f3f3f5"),
        ("editor.background", "#f7f7f8"),
        ("tab.activeBackground", "#f7f7f8"),
        ("tab.unfocusedActiveBackground", "#f7f7f8"),
    ];
    pairs.iter().map(|(k, v)| (k.to_string(), json!(v))).collect()
}
const TERMINAL: &[(&str, &str)] =
    &[("terminal.integrated.defaultProfile.linux", "zsh"), ("terminal.integrated.fontFamily", "'JetBrainsMono Nerd Font', monospace")];
const DARK_SHELL: &[(&str, &str)] =
    &[("modernUI.shellBackground", "#373737"), ("modernUI.inactiveShellBackground", "#373737"), ("surface.border", "#00000000")];
const DARK_PANELS: &[&str] =
    &["sideBar.background", "sideBarSectionHeader.background", "editorGroupHeader.tabsBackground", "tab.inactiveBackground", "panel.background"];

fn renamed(name: &str) -> String {
    match name {
        "Default Dark Modern" => "Dark Modern",
        "Default Light Modern" => "Light Modern",
        "Default Dark+" => "Dark+",
        "Default Light+" => "Light+",
        "VS Code Dark" | "Experimental Dark" => "Dark 2026",
        "VS Code Light" | "Experimental Light" => "Light 2026",
        other => other,
    }
    .to_string()
}

fn defaults(kind: &str) -> &'static [&'static str] {
    if kind == "light" { &["Light 2026", "Light Modern", "Light+"] } else { &["Dark 2026", "Dark Modern", "Dark+"] }
}

/// JSON with comments and trailing commas -> JSON.
pub fn strip_jsonc(text: &str) -> String {
    let t: Vec<char> = text.chars().collect();
    let n = t.len();
    let mut out = String::new();
    let mut i = 0;
    let starts = |j: usize, s: &str| s.chars().enumerate().all(|(k, c)| j + k < n && t[j + k] == c);
    while i < n {
        let c = t[i];
        if c == '"' {
            let mut j = i + 1;
            while j < n && t[j] != '"' {
                j += if t[j] == '\\' { 2 } else { 1 };
            }
            out.extend(&t[i..(j + 1).min(n)]);
            i = j + 1;
        } else if starts(i, "//") {
            i = (i..n).find(|&k| t[k] == '\n').unwrap_or(n);
        } else if starts(i, "/*") {
            i = (i + 2..n).find(|&k| starts(k, "*/")).map(|k| k + 2).unwrap_or(n);
        } else {
            out.push(c);
            i += 1;
        }
    }
    regex::Regex::new(r",(\s*[}\]])").unwrap().replace_all(&out, "$1").into_owned()
}

fn load_jsonc(p: &Path) -> Option<Value> {
    let t = std::fs::read_to_string(p).ok()?;
    let t = t.strip_prefix('\u{feff}').unwrap_or(&t);
    serde_json::from_str(&strip_jsonc(t)).ok()
}

/// (key, key_start, value_start, value_end) of each top-level key of a JSONC object (byte offsets).
fn scan_top_level(text: &str) -> Vec<(String, usize, usize, usize)> {
    let b = text.as_bytes();
    let n = b.len();
    let (mut i, mut depth) = (0usize, 0i32);
    let mut found = Vec::new();
    let (mut key, mut key_start, mut key_pending, mut vstart): (String, usize, bool, Option<usize>) = (String::new(), 0, false, None);
    let close = |at: usize, vs: usize, key: &str, ks: usize, found: &mut Vec<(String, usize, usize, usize)>| {
        let end = vs + text[vs..at].trim_end().len();
        found.push((key.to_string(), ks, vs, end));
    };
    while i < n {
        let c = b[i];
        if text[i..].starts_with("//") {
            i = text[i..].find('\n').map(|k| i + k).unwrap_or(n);
            continue;
        }
        if text[i..].starts_with("/*") {
            i = text[i + 2..].find("*/").map(|k| i + 2 + k + 2).unwrap_or(n);
            continue;
        }
        if c == b'"' {
            let mut j = i + 1;
            while j < n && b[j] != b'"' {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            if depth == 1 && vstart.is_none() {
                key = serde_json::from_str::<String>(&text[i..(j + 1).min(n)]).unwrap_or_default();
                key_start = i;
                key_pending = true;
            }
            i = j + 1;
            continue;
        }
        if c == b':' && depth == 1 && key_pending {
            key_pending = false;
            vstart = Some(i + 1);
        } else if c == b'{' || c == b'[' {
            depth += 1;
        } else if c == b'}' || c == b']' {
            depth -= 1;
            if depth == 0
                && let Some(vs) = vstart.take()
            {
                close(i, vs, &key, key_start, &mut found);
            }
        } else if c == b','
            && depth == 1
            && let Some(vs) = vstart.take()
        {
            close(i, vs, &key, key_start, &mut found);
        }
        i += 1;
    }
    found
}

fn pretty(v: &Value, indent: &str) -> String {
    let mut buf = Vec::new();
    let fmt = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
    serde::Serialize::serialize(v, &mut ser).unwrap();
    String::from_utf8(buf).unwrap().replace('\n', &format!("\n{indent}"))
}

/// The text with the top-level KEY set to VALUE (added after the first brace if new).
pub fn set_top_level(text: &str, key: &str, value: &Value) -> String {
    let entries = scan_top_level(text);
    for (k, kstart, vstart, vend) in &entries {
        if k == key {
            let line_start = text[..*kstart].rfind('\n').map(|x| x + 1).unwrap_or(0);
            let ind = &text[line_start..*kstart];
            let ind = if ind.trim().is_empty() { ind.to_string() } else { "    ".into() };
            return format!("{} {}{}", &text[..*vstart], pretty(value, &ind), &text[*vend..]);
        }
    }
    let at = text.find('{').unwrap_or(0);
    let after = &text[at + 1..];
    let ind = regex::Regex::new(r"\n([ \t]+)\S").unwrap().captures(after).map(|c| c[1].to_string()).unwrap_or_else(|| "    ".into());
    format!("{}\n{ind}{}: {}{}{after}", &text[..at + 1], serde_json::to_string(key).unwrap(), pretty(value, &ind), if entries.is_empty() { "" } else { "," })
}

/// The text without the top-level KEY; comments around it stay.
pub fn remove_top_level(text: &str, key: &str) -> String {
    let entries = scan_top_level(text);
    for (idx, (k, kstart, _vstart, vend)) in entries.iter().enumerate() {
        if k != key {
            continue;
        }
        let line_start = text[..*kstart].rfind('\n').map(|x| x + 1).unwrap_or(0);
        let start = if text[line_start..*kstart].trim().is_empty() { line_start } else { *kstart };
        if idx + 1 < entries.len() {
            // a comma follows: cut through it and its line end
            let end = text[*vend..].find(',').map(|x| vend + x + 1).unwrap_or(*vend);
            let m = regex::Regex::new(r"\A[ \t]*\n").unwrap().find(&text[end..]).map(|m| m.end()).unwrap_or(0);
            return format!("{}{}", &text[..start], &text[end + m..]);
        }
        let mut head = text[..start].to_string();
        if idx > 0 {
            // last key: drop the comma after the key before it
            let prev_end = entries[idx - 1].3;
            if let Some(c) = text[prev_end..].find(',').map(|x| prev_end + x)
                && c < head.len()
            {
                head.remove(c);
            }
        }
        let mut tail = text[*vend..].trim_start_matches(',').to_string();
        if head.ends_with('\n') && tail.starts_with('\n') {
            tail.remove(0);
        }
        return head + &tail;
    }
    text.to_string()
}

fn theme_dirs(app_dir: &Path, product: &Value) -> Vec<PathBuf> {
    let mut dirs = vec![app_dir.join("resources/app/extensions")];
    if let Some(d) = product.get("dataFolderName").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        dirs.push(crate::paths::get().home.join(d).join("extensions"));
    }
    dirs
}

fn theme_file(theme: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    for d in dirs {
        let mut pkgs: Vec<PathBuf> = std::fs::read_dir(d).ok()?.flatten().map(|e| e.path().join("package.json")).filter(|p| p.is_file()).collect();
        pkgs.sort();
        for pkg in pkgs {
            let Some(v) = load_jsonc(&pkg) else { continue };
            let Some(themes) = v.get("contributes").and_then(|c| c.get("themes")).and_then(Value::as_array) else { continue };
            for t in themes {
                let id = t.get("id").and_then(Value::as_str);
                let label = t.get("label").and_then(Value::as_str);
                if let Some(path) = t.get("path").and_then(Value::as_str).filter(|_| id == Some(theme) || label == Some(theme)) {
                    let p = pkg.parent().unwrap().join(path);
                    return Some(PathBuf::from(normalize(&p)));
                }
            }
        }
    }
    None
}

fn normalize(p: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for c in p.components() {
        match c {
            std::path::Component::ParentDir => {
                parts.pop();
            }
            std::path::Component::CurDir => {}
            std::path::Component::RootDir => parts.clear(),
            other => parts.push(other.as_os_str().to_string_lossy().into_owned()),
        }
    }
    format!("/{}", parts.join("/"))
}

fn editor_background(path: Option<PathBuf>, depth: u32) -> Option<String> {
    let path = path?;
    if depth > 5 {
        return None;
    }
    let data = load_jsonc(&path)?;
    if let Some(c) = data.get("colors").and_then(|c| c.get("editor.background")).and_then(Value::as_str) {
        return Some(c.to_string());
    }
    let inc = data.get("include").and_then(Value::as_str)?;
    editor_background(Some(path.parent()?.join(inc)), depth + 1)
}

fn pick_theme(settings: &Map<String, Value>, kind: &str, dirs: &[PathBuf]) -> String {
    let key = format!("workbench.preferred{}ColorTheme", if kind == "light" { "Light" } else { "Dark" });
    if let Some(n) = settings.get(&key).and_then(Value::as_str).filter(|s| !s.is_empty()) {
        return renamed(n);
    }
    for n in defaults(kind) {
        if theme_file(n, dirs).is_some() {
            return n.to_string();
        }
    }
    defaults(kind)[0].to_string()
}

fn apps() -> Vec<(PathBuf, Value)> {
    APP_DIRS
        .iter()
        .filter_map(|d| {
            let p = Path::new(d).join("resources/app/product.json");
            load_jsonc(&p).map(|v| (PathBuf::from(d), v))
        })
        .collect()
}

pub fn apply(state_dir: &Path, terminal: bool) -> R<()> {
    let record_path = state_dir.join("vscode.json");
    let mut records: Map<String, Value> = std::fs::read_to_string(&record_path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut done = Vec::new();
    for (app_dir, product) in apps() {
        let name = product.get("nameShort").and_then(Value::as_str).unwrap_or("Code").to_string();
        let path = crate::paths::get().config_home.join(&name).join("User/settings.json");
        if done.contains(&path) {
            continue;
        }
        done.push(path.clone());
        let raw = if path.exists() { files::read(&path) } else { "{\n}\n".into() };
        let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw).to_string();
        let settings: Map<String, Value> = if text.trim().is_empty() {
            Map::new()
        } else {
            match serde_json::from_str::<Value>(&strip_jsonc(&text)) {
                Ok(Value::Object(o)) => o,
                _ => {
                    ui::info(&format!("{}: could not be read, left alone", path.display()));
                    continue;
                }
            }
        };
        let dirs = theme_dirs(&app_dir, &product);
        let key = path.display().to_string();
        let rec = records.entry(key).or_insert_with(|| json!({"keys": {}, "blocks": {}}));
        let rec = rec.as_object_mut().ok_or("vscode.json: not an object")?;
        rec.entry("keys").or_insert_with(|| json!({}));
        rec.entry("blocks").or_insert_with(|| json!({}));
        rec.entry("replaced").or_insert_with(|| json!({}));
        let mut new = if text.trim().is_empty() { "{\n}\n".to_string() } else { text.clone() };
        if !settings.contains_key("window.autoDetectColorScheme") {
            new = set_top_level(&new, "window.autoDetectColorScheme", &json!(true));
            rec["keys"]["window.autoDetectColorScheme"] = json!(true);
        }
        let mut term = Vec::new();
        if terminal {
            for (k, v) in TERMINAL {
                match settings.get(*k) {
                    None => {
                        rec["keys"][*k] = json!(v);
                    }
                    Some(cur) if cur != &json!(v) && rec["replaced"].get(*k).is_none() => {
                        rec["replaced"][*k] = json!({"old": cur, "new": v});
                    }
                    _ => continue,
                }
                new = set_top_level(&new, k, &json!(v));
                term.push(*k);
            }
        }
        let mut colours: Map<String, Value> = settings.get("workbench.colorCustomizations").and_then(Value::as_object).cloned().unwrap_or_default();
        let lt = pick_theme(&settings, "light", &dirs);
        let dk = pick_theme(&settings, "dark", &dirs);
        let mut added = Vec::new();
        if !colours.contains_key(&format!("[{lt}]")) {
            colours.insert(format!("[{lt}]"), Value::Object(light()));
            added.push(format!("[{lt}]"));
        }
        if !colours.contains_key(&format!("[{dk}]")) {
            match editor_background(theme_file(&dk, &dirs), 0) {
                Some(bg) => {
                    let mut block: Map<String, Value> = DARK_SHELL.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
                    for k in DARK_PANELS {
                        block.insert(k.to_string(), json!(bg));
                    }
                    colours.insert(format!("[{dk}]"), Value::Object(block));
                    added.push(format!("[{dk}]"));
                }
                None => ui::info(&format!("{name}: colours of the dark theme \"{dk}\" not found, dark block skipped")),
            }
        }
        for b in &added {
            rec["blocks"][b] = colours[b].clone();
        }
        if !added.is_empty() {
            if !settings.contains_key("workbench.colorCustomizations") {
                rec.insert("created_colours".into(), json!(true));
            }
            new = set_top_level(&new, "workbench.colorCustomizations", &Value::Object(colours.clone()));
        }
        if new == text {
            ui::info(&format!("{name}: nothing to add"));
            continue;
        }
        let check: Option<Value> = serde_json::from_str(&strip_jsonc(&new)).ok();
        let good =
            check.as_ref().map(|c| added.iter().all(|b| c.get("workbench.colorCustomizations").and_then(|w| w.get(b)) == colours.get(b))).unwrap_or(false);
        if !good {
            ui::info(&format!("{name}: the edit did not check out, not written"));
            continue;
        }
        files::mkdir_p(path.parent().unwrap())?;
        if path.exists() {
            let backup = state_dir.join("backup").join(format!("vscode-{}-settings.json", name.replace(' ', "_")));
            files::mkdir_p(backup.parent().unwrap())?;
            if !backup.exists() {
                std::fs::copy(&path, &backup).ctx(backup.display())?;
            }
            files::write_atomic(&path, &new, None)?;
        } else {
            files::write_atomic(&path, &new, Some(0o644))?;
        }
        ui::info(&format!(
            "{name}: light \"{lt}\", dark \"{dk}\"{}{}",
            if added.is_empty() { "" } else { " (colour blocks added)" },
            if term.is_empty() { "" } else { "; terminal: zsh, JetBrainsMono Nerd Font" }
        ));
    }
    files::mkdir_p(state_dir)?;
    std::fs::write(&record_path, serde_json::to_string_pretty(&Value::Object(records)).unwrap()).ctx(record_path.display())
}

pub fn remove(state_dir: &Path) -> R<()> {
    let record_path = state_dir.join("vscode.json");
    let Some(records) = std::fs::read_to_string(&record_path).ok().and_then(|t| serde_json::from_str::<Map<String, Value>>(&t).ok()) else { return Ok(()) };
    for (path, rec) in &records {
        let path = Path::new(path);
        if !path.exists() {
            continue;
        }
        let raw = files::read(path);
        let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw).to_string();
        let Ok(Value::Object(settings)) = serde_json::from_str::<Value>(&strip_jsonc(&text)) else {
            ui::info(&format!("{}: could not be read, left alone", path.display()));
            continue;
        };
        let mut new = text.clone();
        if let Some(keys) = rec.get("keys").and_then(Value::as_object) {
            for (k, v) in keys {
                if settings.get(k) == Some(v) {
                    new = remove_top_level(&new, k);
                }
            }
        }
        if let Some(rep) = rec.get("replaced").and_then(Value::as_object) {
            for (k, change) in rep {
                if settings.get(k) == change.get("new") {
                    new = set_top_level(&new, k, change.get("old").unwrap_or(&Value::Null));
                }
            }
        }
        let mut colours: Map<String, Value> = serde_json::from_str::<Value>(&strip_jsonc(&new))
            .ok()
            .and_then(|v| v.get("workbench.colorCustomizations").and_then(Value::as_object).cloned())
            .unwrap_or_default();
        let mut changed = false;
        if let Some(blocks) = rec.get("blocks").and_then(Value::as_object) {
            for (b, v) in blocks {
                if colours.get(b) == Some(v) {
                    colours.remove(b);
                    changed = true;
                }
            }
        }
        if changed && colours.is_empty() && rec.get("created_colours") == Some(&json!(true)) {
            new = remove_top_level(&new, "workbench.colorCustomizations");
        } else if changed {
            new = set_top_level(&new, "workbench.colorCustomizations", &Value::Object(colours));
        }
        if new != text {
            if serde_json::from_str::<Value>(&strip_jsonc(&new)).is_err() {
                ui::info(&format!("{}: the undo would break the file, left alone", path.display()));
                continue;
            }
            files::write_atomic(path, &new, None)?;
            ui::info(&format!("{}: macstyle colours and keys removed", path.display()));
        }
    }
    let _ = std::fs::remove_file(&record_path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn set_and_remove_round_trip() {
        let text = "{\n    // mine\n    \"editor.fontSize\": 14\n}\n";
        let added = set_top_level(text, "window.autoDetectColorScheme", &json!(true));
        let v: Value = serde_json::from_str(&strip_jsonc(&added)).unwrap();
        assert_eq!(v["window.autoDetectColorScheme"], json!(true));
        assert_eq!(remove_top_level(&added, "window.autoDetectColorScheme"), text);
        let blocks = set_top_level(&added, "workbench.colorCustomizations", &json!({"[Dark+]": {"a": "#000"}}));
        let v: Value = serde_json::from_str(&strip_jsonc(&blocks)).unwrap();
        assert_eq!(v["workbench.colorCustomizations"]["[Dark+]"]["a"], "#000");
    }
}

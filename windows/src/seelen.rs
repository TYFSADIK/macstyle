//! Seelen UI: the dock and the top bar. Its settings are JSON, its layouts YAML (JSON is valid YAML).
use crate::shell::{self, StartApp};
use crate::store::Store;
use crate::sys::{self, Ctx, Res};
use crate::{assets, text};
use regex::Regex;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const THEME_ID: &str = "@macstyle/dock";
pub const ICON_PACK_ID: &str = "@macstyle/icons";

pub fn root() -> PathBuf { sys::appdata().join("com.seelen.seelen-ui") }
fn settings_file() -> PathBuf { root().join("settings.json") }
pub fn toolbar_file() -> PathBuf { root().join(r"data\seelen-fancy-toolbar\state.yml") }
pub fn dock_file() -> PathBuf { root().join(r"data\seelen-weg\state.yml") }

pub fn app(apps: &[StartApp]) -> Option<&StartApp> { apps.iter().find(|a| a.name == "Seelen UI") }
pub fn present(apps: &[StartApp]) -> bool { app(apps).is_some() || root().exists() }

/// Seelen UI keeps its settings and layouts in memory and writes them back, and its service (which
/// runs as administrator) starts it again when it is killed: it is asked to quit (slu quit), and
/// only stopped by force if it does not. Returns whether it was running.
pub fn stop() -> bool {
    if !sys::running("seelen-ui") { return false; }
    let slu = Some(sys::localappdata().join(r"Microsoft\WindowsApps\slu.exe")).filter(|p| p.is_file()).or_else(|| sys::find_exe("slu"));
    if let Some(slu) = slu { let _ = sys::run(&slu.to_string_lossy(), &["quit"]); }
    for _ in 0..15 {
        if !sys::running("seelen-ui") { break; }
        std::thread::sleep(Duration::from_secs(1));
    }
    sys::kill("seelen-ui");
    std::thread::sleep(Duration::from_secs(1));
    true
}

/// Runs `write` while Seelen UI is not running, and again if something (its service) started it in
/// between, so the files written are the ones it reads next. Returns whether it was running before.
pub fn while_stopped(mut write: impl FnMut() -> Res) -> Res<bool> {
    let mut was = false;
    for _ in 0..3 {
        if stop() { was = true; }
        write()?;
        std::thread::sleep(Duration::from_secs(3));
        if !sys::running("seelen-ui") { break; }
    }
    Ok(was)
}

pub fn start(apps: &[StartApp]) {
    if let Some(a) = app(apps) { if !sys::running("seelen-ui") { let _ = shell::open_app(&a.id); } }
}

fn read_settings() -> Value {
    text::read_json(&settings_file()).filter(|v| v.is_object()).unwrap_or_else(|| json!({}))
}
fn write_settings(v: &Value) -> Res { text::write_json(&settings_file(), v).ctx("Seelen UI settings") }

// ------------------------------------------------------------------------------- JSON paths

pub fn get_path<'a>(v: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut o = v;
    for n in path { o = o.as_object()?.get(*n)?; }
    Some(o)
}

pub fn set_path(v: &mut Value, path: &[&str], value: Value) {
    let mut o = v;
    for n in &path[..path.len() - 1] {
        if !o.is_object() { *o = json!({}); }
        let m = o.as_object_mut().unwrap();
        let e = m.entry(n.to_string()).or_insert_with(|| json!({}));
        if !e.is_object() { *e = json!({}); }
        o = e;
    }
    if !o.is_object() { *o = json!({}); }
    o.as_object_mut().unwrap().insert(path[path.len() - 1].to_string(), value);
}

fn remove_path(v: &mut Value, path: &[&str]) {
    if path.len() == 1 { if let Some(m) = v.as_object_mut() { m.shift_remove(path[0]); } return; }
    let parent_path = &path[..path.len() - 1];
    let mut emptied = false;
    if let Some(Value::Object(m)) = get_mut(v, parent_path) {
        m.shift_remove(path[path.len() - 1]);
        emptied = m.is_empty();
    }
    // a section macstyle made for it, now empty, goes too
    if emptied && path.len() >= 3 {
        if let Some(Value::Object(gp)) = get_mut(v, &path[..path.len() - 2]) { gp.shift_remove(path[path.len() - 2]); }
    }
}

fn get_mut<'a>(v: &'a mut Value, path: &[&str]) -> Option<&'a mut Value> {
    let mut o = v;
    for n in path { o = o.as_object_mut()?.get_mut(*n)?; }
    Some(o)
}

/// The settings macstyle sets: the bar and dock look, the clock like the macOS menu bar, and
/// Seelen's own wallpaper off (it covered the macstyle wallpaper, and stops with an error whenever
/// File Explorer restarts)
fn settings() -> Vec<(Vec<&'static str>, Value)> {
    vec![
        (vec!["byWidget", "@seelen/wallpaper-manager", "enabled"], json!(false)),
        (vec!["byWidget", "@seelen/fancy-toolbar", "enabled"], json!(true)),
        (vec!["byWidget", "@seelen/fancy-toolbar", "position"], json!("Top")),
        (vec!["byWidget", "@seelen/fancy-toolbar", "hideMode"], json!("Never")),
        (vec!["byWidget", "@seelen/weg", "enabled"], json!(true)),
        (vec!["byWidget", "@seelen/weg", "position"], json!("Bottom")),
        (vec!["byWidget", "@seelen/weg", "size"], json!(48)),
        (vec!["byWidget", "@seelen/weg", "spaceBetweenItems"], json!(6)),
        (vec!["byWidget", "@seelen/weg", "hideMode"], json!("OnOverlap")),
        // every screen has a dock: the main one with the pinned apps, the others with the windows open on them
        (vec!["byWidget", "@seelen/weg", "pinnedItemsVisibility"], json!("WhenPrimary")),
        (vec!["byWidget", "@seelen/weg", "temporalItemsVisibility"], json!("OnMonitor")),
        (vec!["byWidget", "@seelen/weg", "showInstanceCounter"], json!(false)),
        (vec!["byWidget", "@seelen/weg", "showWindowTitle"], json!(false)),
        (vec!["dateFormat"], json!("ddd D MMM  h:mm A")),
    ]
}

fn new_id() -> String {
    let g = sys::guid_n();
    format!("{}-{}-{}-{}-{}", &g[0..8], &g[8..12], &g[12..16], &g[16..20], &g[20..32])
}

/// The macOS menu bar: the system menu (sleep, restart, shut down, lock, sign out) behind the
/// Windows logo where the Apple menu is, the name of the app in front in bold; on the right the
/// status icons, Control Centre, notifications and the date and time
pub fn toolbar_layout() -> Value {
    let logo = json!({
        "id": new_id(), "scopes": [], "template": "return Icon({ name: \"BsWindows\" })", "render": null, "canvasSize": null,
        "tooltip": "return \"Shut down, restart, sleep, lock, sign out\"", "badge": null,
        "onClick": "trigger(\"@seelen/power-menu\")", "onWheelUp": null, "onWheelDown": null,
        "style": { "paddingLeft": "6px", "paddingRight": "10px" }, "remoteData": {}
    });
    json!({
        "isReorderDisabled": false,
        "left": [logo, "@default/focused-app"],
        "center": [],
        "right": ["@seelen/tb-system-tray", "@seelen/tb-keyboard-selector", "@seelen/tb-bluetooth-popup",
            "@seelen/tb-network-popup", "@seelen/tb-media-popup", "@default/power", "@seelen/tb-notifications",
            "@seelen/tb-quick-settings", "@seelen/tb-calendar-popup"]
    })
}

fn yaml_scalar(v: &Value) -> String {
    match v {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::String(s) => format!("'{}'", s.replace('\'', "''")),
        other => format!("'{}'", other.to_string().replace('\'', "''")),
    }
}

/// One dock item (type, id, and an app's fields) as Seelen UI writes it
pub fn dock_yaml(item: &Map<String, Value>) -> String {
    let t = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let id = item.get("id").map(|v| v.as_str().map(String::from).unwrap_or_else(|| v.to_string())).unwrap_or_default();
    let mut o = format!("- type: {t}\n  id: {id}");
    for k in ["displayName", "umid", "path", "pinned", "preventPinning", "plugin"] {
        if let Some(v) = item.get(k) { o += &format!("\n  {k}: {}", yaml_scalar(v)); }
    }
    if t == "AppOrFile" { o += "\n  relaunch: null"; }
    o
}

/// The apps pinned in the dock, each as its YAML text, in order (File Explorer left out: it is
/// Finder, first). Seelen writes state.yml as YAML: an item starts with "- type:" at the start of a
/// line and its fields follow, indented. A file macstyle wrote itself may be JSON.
pub fn dock_pinned_blocks(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    if text.trim_start().starts_with('{') {
        if let Ok(j) = serde_json::from_str::<Value>(text) {
            for side in ["left", "center", "right"] {
                for i in j.get(side).and_then(|v| v.as_array()).cloned().unwrap_or_default() {
                    let Some(m) = i.as_object() else { continue };
                    let pinned = m.get("pinned").map(|p| p.as_bool().unwrap_or(!p.is_null())).unwrap_or(false);
                    if m.get("type").and_then(|v| v.as_str()) != Some("AppOrFile") || !pinned { continue; }
                    let path = m.get("path").and_then(|v| v.as_str()).unwrap_or("");
                    if Path::new(path).file_name().map(|f| f.eq_ignore_ascii_case("explorer.exe")).unwrap_or(false) { continue; }
                    blocks.push(dock_yaml(m));
                }
            }
        }
        return blocks;
    }
    let start = Regex::new(r"(?i)^- type: (AppOrFile|PinnedApp|Pinned)\b").unwrap();
    let pinned = Regex::new(r"(?im)^  pinned: true").unwrap();
    let explorer = Regex::new(r"(?im)^  path: '?.*\\explorer\.exe'?\s*$").unwrap();
    let mut cur: Option<String> = None;
    let flush = |cur: &Option<String>, blocks: &mut Vec<String>| {
        if let Some(c) = cur {
            if start.is_match(c) && pinned.is_match(c) && !explorer.is_match(c) { blocks.push(c.trim_end().to_string()); }
        }
    };
    for l in text.split('\n').map(|l| l.trim_end_matches('\r')) {
        if l.starts_with("- ") { flush(&cur, &mut blocks); cur = Some(format!("{l}\n")); }
        else if l.starts_with(|c: char| c.is_whitespace()) && cur.is_some() { cur.as_mut().unwrap().push_str(&format!("{l}\n")); }
        else { flush(&cur, &mut blocks); cur = None; }
    }
    flush(&cur, &mut blocks);
    blocks
}

fn obj(v: Value) -> Map<String, Value> { v.as_object().cloned().unwrap_or_default() }

/// The macOS dock: Finder first, then Launchpad (all apps), the apps already pinned (kept, in their
/// order); the Trash at the end, after a divider. Returns the YAML and how many items are in the middle.
pub fn dock_layout(current: &str) -> (String, usize) {
    let mut center = vec![
        dock_yaml(&obj(json!({ "type": "AppOrFile", "id": new_id(), "displayName": "Finder", "umid": null,
            "path": sys::windir().join("explorer.exe").display().to_string(), "pinned": true, "preventPinning": false }))),
        dock_yaml(&obj(json!({ "type": "Plugin", "id": new_id(), "plugin": "@default/weg-start-menu" }))),
    ];
    center.extend(dock_pinned_blocks(current));
    let right = [dock_yaml(&obj(json!({ "type": "Separator", "id": new_id() }))),
        dock_yaml(&obj(json!({ "type": "Plugin", "id": new_id(), "plugin": "@default/weg-trash-bin" })))];
    let yaml = format!("isReorderDisabled: false\nleft: []\ncenter:\n{}\nright:\n{}\n", center.join("\n"), right.join("\n"));
    (yaml, center.len())
}

/// Writes the macOS layout of the top bar and the dock, and the settings above. What was there is
/// kept first: the two layout files with save_file, each setting in original\seelen.json. Seelen UI
/// must not be running while this writes. Returns how many items the dock has in the middle.
pub fn set_look(st: &Store) -> Res<usize> {
    let mut cfg = read_settings();
    let saved = st.orig("seelen.json");
    let list = settings();
    if !saved.exists() {
        let mut out = Vec::new();
        let mut paths: Vec<Vec<&str>> = list.iter().map(|(p, _)| p.clone()).collect();
        paths.push(vec!["activeThemes"]);
        for p in paths {
            let now = get_path(&cfg, &p);
            out.push(json!({ "Path": p, "Exists": now.is_some(), "Value": now.cloned().unwrap_or(Value::Null) }));
        }
        text::write_json(&saved, &Value::Array(out)).ctx("seelen.json")?;
    }
    for (p, v) in &list { set_path(&mut cfg, p, v.clone()); }
    // the dock theme: its files, then switched on after Seelen's own (activeThemes was saved above)
    let theme = root().join(r"themes\macstyle-dock");
    assets::extract("windows/seelen-theme", &theme).ctx("dock theme")?;
    st.add_installed_path(&theme);
    let mut themes: Vec<Value> = get_path(&cfg, &["activeThemes"]).and_then(|v| v.as_array()).cloned().unwrap_or_default()
        .into_iter().filter(|t| t.as_str().map(|s| !s.is_empty() && s != THEME_ID).unwrap_or(false)).collect();
    if themes.is_empty() { themes.push(json!("@default/theme")); }
    themes.push(json!(THEME_ID));
    set_path(&mut cfg, &["activeThemes"], Value::Array(themes));
    write_settings(&cfg)?;

    let (tb, dk) = (toolbar_file(), dock_file());
    st.save_file(&tb)?;
    st.save_file(&dk)?;
    let current = text::read(&dk).unwrap_or_default();
    let (yaml, count) = dock_layout(&current);
    text::write_json(&tb, &toolbar_layout()).ctx("top bar layout")?;
    text::write(&dk, &yaml).ctx("dock layout")?;
    Ok(count)
}

/// The settings set_look changed, as they were (the layout files come back with the saved files)
pub fn restore_look(st: &Store) -> Res {
    let saved = st.orig("seelen.json");
    if !saved.exists() || !settings_file().exists() { return Ok(()); }
    let mut cfg = read_settings();
    for s in text::flat_list(text::read_json(&saved)) {
        let path: Vec<String> = text::flat_list(Some(s["Path"].clone())).iter().filter_map(|x| x.as_str().map(String::from)).collect();
        if path.is_empty() { continue; }
        let p: Vec<&str> = path.iter().map(|s| s.as_str()).collect();
        if s["Exists"].as_bool() == Some(true) { set_path(&mut cfg, &p, s["Value"].clone()); } else { remove_path(&mut cfg, &p); }
    }
    write_settings(&cfg)
}

/// Adds or removes the macstyle icon pack in Seelen UI's settings (activeIconPacks), keeping every
/// other setting. Seelen UI must not be running while this writes.
pub fn set_icon_pack(on: bool) -> Res {
    if !settings_file().exists() && !on { return Ok(()); }
    let mut cfg = read_settings();
    let mut packs: Vec<Value> = cfg.get("activeIconPacks").and_then(|v| v.as_array()).cloned().unwrap_or_default()
        .into_iter().filter(|p| p.as_str().map(|s| !s.is_empty() && s != ICON_PACK_ID).unwrap_or(false)).collect();
    if on {
        if !packs.iter().any(|p| p == "@system/icon-pack") { packs.insert(0, json!("@system/icon-pack")); }
        packs.push(json!(ICON_PACK_ID));
    }
    cfg.as_object_mut().unwrap().insert("activeIconPacks".into(), Value::Array(packs));
    write_settings(&cfg)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEELEN: &str = "isReorderDisabled: false\nleft: []\ncenter:\n- type: AppOrFile\n  id: a\n  displayName: Explorer\n  path: 'C:\\Windows\\explorer.exe'\n  pinned: true\n- type: AppOrFile\n  id: b\n  displayName: Edge\n  path: 'C:\\edge.exe'\n  pinned: true\n- type: AppOrFile\n  id: c\n  displayName: Temp\n  pinned: false\nright: []\n";

    #[test]
    fn keeps_pinned_apps_but_not_explorer() {
        let b = dock_pinned_blocks(SEELEN);
        assert_eq!(b.len(), 1);
        assert!(b[0].contains("Edge"));
    }

    #[test]
    fn dock_is_finder_launchpad_then_the_trash() {
        let (y, n) = dock_layout(SEELEN);
        assert_eq!(n, 3);
        let re = Regex::new(r"center:\n- type: AppOrFile\n  id: [^\n]+\n  displayName: '?Finder'?\n(  [^\n]*\n)*- type: Plugin\n  id: [^\n]+\n  plugin: '?@default/weg-start-menu'?").unwrap();
        assert!(re.is_match(&y), "{y}");
        assert!(y.trim_end().ends_with("plugin: '@default/weg-trash-bin'"));
        // a second install keeps the apps
        assert_eq!(dock_pinned_blocks(&y).len(), 1);
    }

    #[test]
    fn json_dock_from_an_old_install() {
        let j = r#"{"center":[{"type":"AppOrFile","id":"x","displayName":"Code","path":"C:\\code.exe","pinned":true}]}"#;
        let b = dock_pinned_blocks(j);
        assert_eq!(b, vec!["- type: AppOrFile\n  id: x\n  displayName: 'Code'\n  path: 'C:\\code.exe'\n  pinned: true\n  relaunch: null".to_string()]);
    }

    #[test]
    fn restore_removes_sections_it_made() {
        let mut v = json!({"dateFormat": "x"});
        set_path(&mut v, &["byWidget", "@seelen/weg", "size"], json!(48));
        remove_path(&mut v, &["byWidget", "@seelen/weg", "size"]);
        assert_eq!(v, json!({"dateFormat": "x", "byWidget": {}}));
    }
}

//! PowerToys: Alt+Space search, Mac shortcuts with the key where Cmd is (Alt), and only the
//! modules macstyle uses running.
use crate::store::Store;
use crate::sys::{self, Ctx, Res};
use crate::{text, ui};
use serde_json::{json, Value};
use std::path::PathBuf;

fn dir() -> PathBuf { sys::localappdata().join(r"Microsoft\PowerToys") }

/// Only what macstyle uses keeps running: Command Palette (Alt+Space) and Keyboard Manager. These
/// modules each run in the background (about 400 MB together) and are switched off; File Explorer
/// add-ons (PowerRename, Image Resizer, previews) only load when used and stay.
pub fn lean(s: &mut Value) {
    if !s.is_object() { *s = json!({}); }
    let m = s.as_object_mut().unwrap();
    let en = m.entry("enabled").or_insert_with(|| json!({}));
    if !en.is_object() { *en = json!({}); }
    let en = en.as_object_mut().unwrap();
    for k in ["AlwaysOnTop", "Awake", "ColorPicker", "FancyZones", "FindMyMouse", "MouseHighlighter", "Measure Tool", "Peek", "Shortcut Guide"] {
        en.insert(k.into(), json!(false));
    }
    en.insert("CmdPal".into(), json!(true));
}

/// With --no-keyboard the keyboard step is skipped; the unused modules still go off
pub fn only_search(st: &Store) -> Res {
    let f = dir().join("settings.json");
    if !f.exists() { return Ok(()); }
    st.save_file(&f)?;
    let Some(mut s) = text::read_json(&f) else { return Ok(()) };
    if s.get("enabled").is_none() { return Ok(()); }
    lean(&mut s);
    text::write_json(&f, &s).ctx("PowerToys settings")
}

pub fn exe() -> Option<PathBuf> {
    [sys::localappdata().join(r"PowerToys\PowerToys.exe"), sys::programfiles().join(r"PowerToys\PowerToys.exe")].into_iter().find(|p| p.is_file())
}

/// Alt (18) + key -> Ctrl (17) + key, in Keyboard Manager (key codes as PowerToys stores them)
pub fn mappings() -> Vec<Value> {
    let mut maps = Vec::new();
    for k in [67, 86, 88, 90, 65, 83, 70, 84, 87, 78, 80, 82, 76] {   // C V X Z A S F T W N P R L
        maps.push(json!({ "originalKeys": format!("18;{k}"), "exactMatch": false, "newRemapKeys": format!("17;{k}") }));
    }
    for k in [90, 84] {   // Alt+Shift+Z redo, Alt+Shift+T reopen tab
        maps.push(json!({ "originalKeys": format!("18;16;{k}"), "exactMatch": false, "newRemapKeys": format!("17;16;{k}") }));
    }
    maps.push(json!({ "originalKeys": "18;81", "exactMatch": false, "newRemapKeys": "18;115" }));   // Alt+Q quits (Alt+F4)
    maps
}

pub fn merge_keyboard(cfg: Option<Value>) -> Value {
    let mut cfg = cfg.filter(|c| c.is_object()).unwrap_or_else(|| json!({
        "remapKeys": { "inProcess": [] }, "remapKeysToText": { "inProcess": [] },
        "remapShortcuts": { "global": [], "appSpecific": [] }, "remapShortcutsToText": { "global": [], "appSpecific": [] }
    }));
    let mut global: Vec<Value> = cfg.pointer("/remapShortcuts/global").and_then(|v| v.as_array()).cloned().unwrap_or_default()
        .into_iter().filter(|v| !v.is_null()).collect();
    let taken: Vec<String> = global.iter().filter_map(|m| m["originalKeys"].as_str().map(String::from)).collect();
    for m in mappings() { if !taken.iter().any(|t| Some(t.as_str()) == m["originalKeys"].as_str()) { global.push(m); } }
    let o = cfg.as_object_mut().unwrap();
    let rs = o.entry("remapShortcuts").or_insert_with(|| json!({ "global": [], "appSpecific": [] }));
    if !rs.is_object() { *rs = json!({ "appSpecific": [] }); }
    rs.as_object_mut().unwrap().insert("global".into(), Value::Array(global));
    cfg
}

pub fn mac_keyboard(st: &Store) -> Res<bool> {
    let Some(exe) = exe() else { ui::warn("PowerToys is not installed: skipped"); return Ok(false) };
    let file = dir().join(r"Keyboard Manager\default.json");
    st.save_file(&file)?;
    let cfg = merge_keyboard(text::read_json(&file));
    text::write_json(&file, &cfg).ctx("Keyboard Manager")?;

    // Keyboard Manager switched on in PowerToys' own settings
    let settings = dir().join("settings.json");
    st.save_file(&settings)?;
    let mut s = text::read_json(&settings).filter(|v| v.is_object()).unwrap_or_else(|| json!({}));
    lean(&mut s);
    s["enabled"]["Keyboard Manager"] = json!(true);
    text::write_json(&settings, &s).ctx("PowerToys settings")?;

    // PowerToys reads them when it starts
    if sys::running("PowerToys") {
        sys::kill("PowerToys");
        std::thread::sleep(std::time::Duration::from_secs(2));
        let _ = sys::start(&exe, "");
    }
    ui::ok("Alt+C, V, X, Z, A, S, F, T, W, N, P, R, L work like Cmd; Alt+Q quits (PowerToys Keyboard Manager)");
    ui::ok("PowerToys: only search (Alt+Space) and Keyboard Manager run; 9 unused modules off");
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_your_own_remaps() {
        let mine = json!({ "remapShortcuts": { "global": [{ "originalKeys": "18;67", "newRemapKeys": "91;67" }], "appSpecific": [] } });
        let c = merge_keyboard(Some(mine));
        let g = c["remapShortcuts"]["global"].as_array().unwrap();
        assert_eq!(g.iter().filter(|m| m["originalKeys"] == "18;67").count(), 1);
        assert_eq!(g[0]["newRemapKeys"], "91;67");
        assert_eq!(g.len(), mappings().len());
    }
}

//! What macstyle changes is recorded before it changes it, once (on the first install), in the
//! same files the PowerShell version used, so either can undo the other's install:
//!   original\registry.json  each registry value as it was, or that it did not exist
//!   original\files.json     each file as it was (a copy in original\files\), or that it did not exist
//!   original\values.json    anything else (the PowerShell execution policy, in old installs)
//!   installed.txt           files, folders, registry keys and tasks macstyle added
//!   winget.txt              apps macstyle installed (the uninstall offers to remove them)
use crate::reg::{self, Val};
use crate::sys::{self, Ctx, Res};
use crate::{text, ui};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub struct Store { pub state: PathBuf, pub original: PathBuf }

impl Store {
    pub fn at(state: PathBuf) -> Store { let original = state.join("original"); Store { state, original } }
    pub fn user() -> Store { Store::at(sys::localappdata().join("macstyle")) }
    pub fn machine() -> Store { Store::at(sys::programdata().join("macstyle")) }

    pub fn path(&self, rel: &str) -> PathBuf { self.state.join(rel) }
    pub fn orig(&self, rel: &str) -> PathBuf { self.original.join(rel) }

    pub fn begin(&self) -> Res {
        std::fs::create_dir_all(&self.original).ctx(&self.original.display().to_string())?;
        let d = self.orig("date.txt");
        if !d.exists() { text::write(&d, &format!("{}\r\n", sys::now().iso())).ctx("date.txt")?; }
        Ok(())
    }

    fn append_line(&self, file: &Path, line: &str) {
        let mut lines = text::lines(file);
        if !lines.iter().any(|l| l == line) {
            lines.push(line.to_string());
            let _ = text::write(file, &(lines.join("\r\n") + "\r\n"));
        }
    }

    pub fn add_installed(&self, p: &str) { self.append_line(&self.path("installed.txt"), p) }
    pub fn add_installed_path(&self, p: &Path) { self.add_installed(&p.display().to_string()) }
    pub fn installed(&self) -> Vec<String> { text::lines(&self.path("installed.txt")) }
    pub fn add_winget(&self, id: &str) { self.append_line(&self.path("winget.txt"), id) }
    pub fn winget(&self) -> Vec<String> {
        let mut v = text::lines(&self.path("winget.txt"));
        v.dedup();
        v
    }

    // --------------------------------------------------------------------------------- registry

    fn list(&self, name: &str) -> Vec<Value> { text::flat_list(text::read_json(&self.orig(name))) }
    fn write_list(&self, name: &str, v: Vec<Value>) -> Res { text::write_json(&self.orig(name), &Value::Array(v)).ctx(name) }

    pub fn save_reg(&self, key: &str, name: &str) -> Res {
        let mut all = self.list("registry.json");
        if all.iter().any(|e| e["Key"].as_str() == Some(key) && e["Name"].as_str().unwrap_or("") == name) { return Ok(()); }
        let mut entry = json!({ "Key": key, "Name": name, "Exists": false, "Value": null, "Kind": null });
        if let Some(v) = reg::get(key, name) {
            let (val, kind) = reg::to_json(&v);
            entry["Exists"] = json!(true);
            entry["Value"] = val;
            entry["Kind"] = json!(kind);
        }
        all.push(entry);
        self.write_list("registry.json", all)
    }

    /// Sets a value, saving the old one first. A key macstyle creates is removed by the uninstall.
    pub fn set_reg(&self, key: &str, name: &str, v: Val) -> Res {
        self.save_reg(key, name)?;
        if !reg::key_exists(key) {
            let mut top = key.to_string();
            while let Some(p) = reg::parent(&top) { if reg::key_exists(&p) { break; } top = p; }
            self.add_installed(&top);
        }
        reg::set(key, name, &v)
    }
    pub fn set_str(&self, key: &str, name: &str, v: impl Into<String>) -> Res { self.set_reg(key, name, Val::Str(v.into())) }
    pub fn set_dword(&self, key: &str, name: &str, v: u32) -> Res { self.set_reg(key, name, Val::DWord(v)) }

    pub fn restore_registry(&self) {
        for e in self.list("registry.json") {
            let (Some(key), name) = (e["Key"].as_str(), e["Name"].as_str().unwrap_or("")) else { continue };
            if e["Exists"].as_bool() == Some(true) {
                let kind = e["Kind"].as_str().unwrap_or("String");
                match reg::from_json(&e["Value"], kind) {
                    Some(v) => if let Err(err) = reg::set(key, name, &v) { ui::warn(&err) },
                    None => ui::warn(&format!("{key}\\{name}: a saved value of kind {kind} could not be read")),
                }
            } else if reg::key_exists(key) {
                reg::delete_value(key, name);
            }
        }
    }

    // ------------------------------------------------------------------------------------ files

    pub fn save_file(&self, path: &Path) -> Res {
        let mut all = self.list("files.json");
        let p = path.display().to_string();
        if all.iter().any(|e| e["Path"].as_str().map(|x| x.eq_ignore_ascii_case(&p)) == Some(true)) { return Ok(()); }
        let mut entry = json!({ "Path": p, "Backup": null });
        if path.exists() {
            let leaf = path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
            let backup = self.orig(&format!("files\\{}-{}", sys::guid_n(), leaf));
            sys::copy_any(path, &backup).ctx(&format!("keeping a copy of {}", path.display()))?;
            entry["Backup"] = json!(backup.display().to_string());
        }
        all.push(entry);
        self.write_list("files.json", all)
    }

    /// Writes a file, saving the old one first
    pub fn put(&self, dest: &Path, bytes: &[u8]) -> Res {
        self.save_file(dest)?;
        if let Some(d) = dest.parent() { std::fs::create_dir_all(d).ctx(&d.display().to_string())?; }
        std::fs::write(dest, bytes).ctx(&dest.display().to_string())
    }

    /// The saved copy of a file, if there was one
    pub fn backup_of(&self, path: &Path) -> Option<PathBuf> {
        let p = path.display().to_string();
        self.list("files.json").iter()
            .find(|e| e["Path"].as_str().map(|x| x.eq_ignore_ascii_case(&p)) == Some(true))
            .and_then(|e| e["Backup"].as_str().map(PathBuf::from))
            .filter(|b| b.exists())
    }

    pub fn saved_files(&self) -> Vec<(PathBuf, Option<PathBuf>)> {
        self.list("files.json").iter().filter_map(|e| {
            Some((PathBuf::from(e["Path"].as_str()?), e["Backup"].as_str().map(PathBuf::from)))
        }).collect()
    }

    /// Every file as it was. One that Windows will not let us write (some shared shortcuts belong
    /// to Windows itself) is reported and skipped: the others are still put back.
    pub fn restore_files(&self, except: &[PathBuf]) {
        for (path, backup) in self.saved_files() {
            if except.iter().any(|x| x.as_os_str().eq_ignore_ascii_case(path.as_os_str())) { continue; }
            if let Err(e) = restore_one(&path, backup.as_deref()) { ui::warn(&format!("{} could not be put back: {e}", path.display())); }
        }
    }

    // ----------------------------------------------------------------------------------- values

    pub fn saved_value(&self, name: &str) -> Option<String> {
        self.list("values.json").iter().find(|e| e["Name"].as_str() == Some(name)).and_then(|e| e["Value"].as_str().map(String::from))
    }
}

pub fn restore_one(path: &Path, backup: Option<&Path>) -> Res {
    match backup {
        Some(b) if b.exists() => sys::copy_any(b, path).ctx("copy"),
        _ => if path.exists() { sys::remove(path).ctx("remove") } else { Ok(()) },
    }
}

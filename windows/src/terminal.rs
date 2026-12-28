//! The terminal: the macstyle prompt (Starship), the colours, the font and a see-through window.
//! PowerShell itself stays the shell: macstyle adds its lines to your PowerShell profile.
use crate::store::Store;
use crate::sys::{self, Ctx, Res};
use crate::{assets, reg, text, ui};
use regex::Regex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const PROFILE_GUID: &str = "{4c3b0f1e-5a6d-4d2b-9a3e-6d6163737479}";   // a valid GUID, or Windows Terminal ignores the profile
pub const MARKER: &str = "# >>> macstyle";
pub const MARKER_END: &str = "# <<< macstyle";
const EXEC_POLICY_KEY: &str = r"HKCU:\Software\Microsoft\PowerShell\1\ShellIds\Microsoft.PowerShell";
const PSREADLINE: &str = "2.3.6";

pub fn profiles() -> [PathBuf; 2] {
    let d = sys::documents();
    [d.join(r"WindowsPowerShell\Microsoft.PowerShell_profile.ps1"), d.join(r"PowerShell\Microsoft.PowerShell_profile.ps1")]
}

pub fn remove_block(t: &str) -> String {
    let re = Regex::new(&format!(r"(?s){}.*?{}[^\r\n]*\r?\n?", regex::escape(MARKER), regex::escape(MARKER_END))).unwrap();
    re.replace_all(t, "").into_owned()
}

pub fn add_profile_block(st: &Store, path: &Path, block: &str) -> Res {
    st.save_file(path)?;
    let mut t = if path.exists() { text::read(path).ctx(&path.display().to_string())? } else { String::new() };
    t = remove_block(&t);
    if !t.is_empty() && !t.ends_with('\n') { t.push_str("\r\n"); }
    let mut b = block.replace("\r\n", "\n").replace('\n', "\r\n");
    if !b.ends_with("\r\n") { b.push_str("\r\n"); }
    text::write_bom(path, &(t + &b)).ctx(&path.display().to_string())
}

/// Takes the macstyle lines out of a profile. True: you changed the profile after the install, so
/// it stays as it is now, without those lines. False: the old file can be put back as it was.
pub fn remove_profile_block(st: &Store, path: &Path) -> bool {
    if !path.exists() { return false; }
    let t = text::read(path).unwrap_or_default();
    let own = remove_block(&t);
    let old = st.backup_of(path).and_then(|b| text::read(&b).ok()).unwrap_or_default();
    if own != t { let _ = text::write_bom(path, &own); }
    own.trim() != old.trim()
}

/// The macstyle palette (shared with Linux) as two Windows Terminal colour schemes and a profile
pub fn fragment(palette: &str, shell: &str) -> Value {
    let mut sections: std::collections::HashMap<String, std::collections::HashMap<String, String>> = Default::default();
    let mut cur: Option<String> = None;
    for line in palette.lines().map(|l| l.trim_end_matches('\r')) {
        if line.starts_with('[') && line.ends_with(']') { let n = line[1..line.len() - 1].to_string(); sections.entry(n.clone()).or_default(); cur = Some(n); continue; }
        if let (Some(c), Some((k, v))) = (&cur, line.split_once('=')) { sections.get_mut(c).unwrap().insert(k.to_string(), v.to_string()); }
    }
    let names = ["black", "red", "green", "yellow", "blue", "purple", "cyan", "white",
        "brightBlack", "brightRed", "brightGreen", "brightYellow", "brightBlue", "brightPurple", "brightCyan", "brightWhite"];
    let mut schemes = Vec::new();
    for mode in ["Light", "Dark"] {
        let empty = Default::default();
        let s = sections.get(mode).unwrap_or(&empty);
        let g = |k: &str| json!(s.get(k).cloned().unwrap_or_default());
        let mut m = serde_json::Map::new();
        m.insert("name".into(), json!(format!("macstyle {mode}")));
        m.insert("background".into(), g("Background"));
        m.insert("foreground".into(), g("Foreground"));
        m.insert("cursorColor".into(), g("Cursor"));
        m.insert("selectionBackground".into(), g("Color4"));
        for (i, n) in names.iter().enumerate() { m.insert(n.to_string(), g(&format!("Color{i}"))); }
        schemes.push(Value::Object(m));
    }
    json!({
        "profiles": [{
            "guid": PROFILE_GUID, "name": "macstyle", "commandline": shell, "hidden": false,
            "font": { "face": "JetBrainsMono Nerd Font", "size": 11 },
            "colorScheme": { "light": "macstyle Light", "dark": "macstyle Dark" },
            "opacity": 88, "useAcrylic": true, "padding": "12", "cursorShape": "bar"
        }],
        "schemes": schemes
    })
}

pub fn set_default_profile(settings_text: &str) -> Option<String> {
    let line = format!("\"defaultProfile\": \"{PROFILE_GUID}\"");
    let re = Regex::new(r#""defaultProfile"\s*:\s*"[^"]*""#).unwrap();
    let new = if re.is_match(settings_text) { re.replace(settings_text, regex::NoExpand(&line)).into_owned() }
        else { Regex::new(r"^\s*\{").unwrap().replace(settings_text, regex::NoExpand(&format!("{{\n    {line},"))).into_owned() };
    if new.contains(&line) { Some(new) } else { None }   // not a settings file as Windows Terminal writes it
}

fn module_version(dir: &Path) -> Option<(u32, u32, u32)> {
    let mut best = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        let v: Vec<u32> = n.split('.').filter_map(|p| p.parse().ok()).collect();
        if v.len() >= 2 { let t = (v[0], v[1], *v.get(2).unwrap_or(&0)); if Some(t) > best { best = Some(t); } }
    }
    // Windows' own copy has no version folder: its manifest says
    if best.is_none() {
        let psd1 = text::read(&dir.join("PSReadLine.psd1")).ok()?;
        let re = Regex::new(r"(?i)ModuleVersion\s*=\s*'(\d+)\.(\d+)\.?(\d*)").unwrap();
        let c = re.captures(&psd1)?;
        best = Some((c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().unwrap_or(0)));
    }
    best
}

/// Grey suggestions as you type need PSReadLine 2.1 or newer (Windows PowerShell 5.1 has 2.0). It is
/// put in your own modules folder from the PowerShell Gallery, as Install-Module does.
fn ensure_psreadline(st: &Store) -> Res {
    let dirs = [
        sys::documents().join(r"WindowsPowerShell\Modules\PSReadLine"),
        sys::programfiles().join(r"WindowsPowerShell\Modules\PSReadLine"),
        sys::windir().join(r"System32\WindowsPowerShell\v1.0\Modules\PSReadLine"),
    ];
    if dirs.iter().filter_map(|d| module_version(d)).any(|v| v >= (2, 1, 0)) { return Ok(()); }
    let dest = dirs[0].join(PSREADLINE);
    let tmp = sys::temp_dir()?;
    let pkg = tmp.join("psreadline.nupkg");
    let r = sys::download(&format!("https://www.powershellgallery.com/api/v2/package/PSReadLine/{PSREADLINE}"), &pkg)
        .and_then(|_| crate::archive::extract_where(&pkg, &dest, |name| {
            let l = name.to_lowercase();
            !(l.starts_with("_rels/") || l.starts_with("package/") || l == "[content_types].xml" || l.ends_with(".nuspec"))
        }).map(|_| ()));
    let _ = sys::remove(&tmp);
    r?;
    st.add_installed_path(&dest);
    ui::ok("PSReadLine updated (suggestions from your history as you type)");
    Ok(())
}

pub struct Opts { pub winget: bool }

pub fn install(st: &Store, o: &Opts) -> Res {
    if o.winget {
        for (id, what) in [
            ("Starship.Starship", "Starship: the prompt"), ("Fastfetch-cli.Fastfetch", "fastfetch: system summary in new windows"),
            ("ajeetdsouza.zoxide", "zoxide: z NAME jumps to a folder"), ("junegunn.fzf", "fzf: fuzzy search"), ("lsd-rs.lsd", "lsd: ls with icons"),
        ] { crate::apps::winget_install(st, id, what, "winget", true); }
        if sys::find_exe("wt").is_none() { crate::apps::winget_install(st, "Microsoft.WindowsTerminal", "Windows Terminal", "winget", false); }
    }
    sys::refresh_path();

    // Configs: the prompt, fastfetch and lsd
    let cfg = sys::home().join(".config");
    st.put(&cfg.join(r"macstyle\starship.toml"), assets::get("windows/terminal/starship.toml").unwrap())?;
    st.put(&cfg.join(r"fastfetch\config.jsonc"), assets::get("terminal/fastfetch.jsonc").unwrap())?;
    st.put(&sys::appdata().join(r"lsd\config.yaml"), assets::get("terminal/lsd/config.yaml").unwrap())?;
    st.put(&sys::appdata().join(r"lsd\colors.yaml"), assets::get("terminal/lsd/colors.yaml").unwrap())?;

    // PowerShell runs profile scripts only with this policy (for you only)
    let policy = reg::get_string(EXEC_POLICY_KEY, "ExecutionPolicy").unwrap_or_default();
    if !["remotesigned", "unrestricted", "bypass"].contains(&policy.to_lowercase().as_str()) {
        st.set_str(EXEC_POLICY_KEY, "ExecutionPolicy", "RemoteSigned")?;
        ui::ok("PowerShell may run your profile (RemoteSigned, for you only)");
    }
    if let Err(e) = ensure_psreadline(st) { ui::warn(&format!("PSReadLine was not updated: {e}")); }

    // The profile block, in Windows PowerShell's and PowerShell 7's profiles
    let block = assets::text("windows/terminal/profile.ps1");
    for p in profiles() { add_profile_block(st, &p, &block)?; }
    ui::ok("PowerShell: the prompt, suggestions, z jumps, ls with icons, fastfetch in new windows");

    // Windows Terminal: the macstyle colours (light and dark), the font, see-through, as default
    let wt_dir = sys::localappdata().join(r"Microsoft\Windows Terminal\Fragments\macstyle");
    let shell = if sys::find_exe("pwsh").is_some() { "pwsh.exe -NoLogo" } else { "powershell.exe -NoLogo" };
    text::write_json(&wt_dir.join("macstyle.json"), &fragment(&assets::text("terminal/macstyle.palette"), shell)).ctx("Windows Terminal profile")?;
    st.add_installed_path(&wt_dir);
    // (from the Store, its Preview, and installed without the Store)
    let mut files: Vec<PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(sys::localappdata().join("Packages")) {
        for e in rd.flatten() {
            if e.file_name().to_string_lossy().starts_with("Microsoft.WindowsTerminal") {
                let f = e.path().join(r"LocalState\settings.json");
                if f.is_file() { files.push(f); }
            }
        }
    }
    let unpackaged = sys::localappdata().join(r"Microsoft\Windows Terminal\settings.json");
    if unpackaged.is_file() { files.push(unpackaged); }
    let mut set = 0;
    for f in files {
        let t = text::read(&f).unwrap_or_default();
        if let Some(new) = set_default_profile(&t) {
            st.save_file(&f)?;
            text::write(&f, &new).ctx(&f.display().to_string())?;
            set += 1;
        }
    }
    if set > 0 { ui::ok("Windows Terminal: the macstyle profile opens by default"); }
    else { ui::ok("Windows Terminal: the macstyle profile is ready (choose it as default in its settings after the first start)"); }
    Ok(())
}

/// For an install made by the PowerShell version: it kept the old policy in values.json
pub fn restore_old_exec_policy(st: &Store) {
    if let Some(p) = st.saved_value("executionpolicy") {
        if p.eq_ignore_ascii_case("Undefined") || p.is_empty() { reg::delete_value(EXEC_POLICY_KEY, "ExecutionPolicy"); }
        else { let _ = reg::set(EXEC_POLICY_KEY, "ExecutionPolicy", &reg::Val::Str(p.clone())); }
        ui::ok(&format!("execution policy back to {p}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profile_block_comes_out_and_your_lines_stay() {
        let t = "# café\r\n# >>> macstyle: x >>>\r\nstuff\r\n# <<< macstyle <<<\r\n# mine after\r\n";
        assert_eq!(remove_block(t), "# café\r\n# mine after\r\n");
    }
    #[test]
    fn default_profile_is_set() {
        let s = set_default_profile("{\n    \"defaultProfile\": \"{abc}\",\n    \"x\": 1\n}").unwrap();
        assert!(s.contains(PROFILE_GUID) && !s.contains("{abc}"));
        let s = set_default_profile("{\n    \"x\": 1\n}").unwrap();
        assert!(s.starts_with("{\n    \"defaultProfile\""));
        assert!(set_default_profile("not json").is_none());
    }
    #[test]
    fn palette_to_schemes() {
        let p = "[Light]\nBackground=#fff\nColor0=#000\nColor4=#00f\n[Dark]\nBackground=#000\n";
        let f = fragment(p, "powershell.exe");
        assert_eq!(f["schemes"].as_array().unwrap().len(), 2);
        assert_eq!(f["schemes"][0]["black"], "#000");
        assert_eq!(f["schemes"][0]["selectionBackground"], "#00f");
        assert_eq!(f["profiles"][0]["font"]["face"], "JetBrainsMono Nerd Font");
    }
}

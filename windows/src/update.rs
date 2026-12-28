//! The automatic update, every 5 days: a new macstyle release from GitHub (checked against its
//! SHA-256 before it runs) sets itself up again quietly, and the apps macstyle installed are
//! updated with winget.
use crate::store::Store;
use crate::sys::{self, Ctx, Res};
use crate::{apps, ui};
use sha2::{Digest, Sha256};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

const RELEASES: &str = "https://api.github.com/repos/TYFSADIK/macstyle/releases/latest";

pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.trim().trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+']).next()?;
    let mut p = core.split('.').map(|x| x.parse::<u32>());
    Some((p.next()?.ok()?, p.next().unwrap_or(Ok(0)).ok()?, p.next().unwrap_or(Ok(0)).ok()?))
}

pub fn newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) { (Some(a), Some(b)) => a > b, _ => false }
}

pub struct Release { pub version: String, pub exe: Option<String>, pub sha256: Option<String> }

pub fn latest() -> Res<Release> {
    let url = std::env::var("MACSTYLE_UPDATE_URL").unwrap_or_else(|_| RELEASES.to_string());
    let body = match sys::http_get(&url) {
        Ok(b) => b,
        Err(e) if e.contains("HTTP 404") => return Err("no release yet".into()),
        Err(e) => return Err(e),
    };
    let j: serde_json::Value = serde_json::from_slice(&body).ctx("the release list")?;
    let version = j["tag_name"].as_str().ok_or("no release yet")?.to_string();
    let assets = j["assets"].as_array().cloned().unwrap_or_default();
    let find = |n: &str| assets.iter().find(|a| a["name"].as_str().map(|x| x.eq_ignore_ascii_case(n)) == Some(true))
        .and_then(|a| a["browser_download_url"].as_str().map(String::from));
    Ok(Release { exe: find("macstyle.exe"), sha256: find("macstyle.exe.sha256"), version })
}

pub fn sha256_hex(b: &[u8]) -> String { Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect() }

/// Downloads the new macstyle.exe and checks it. Returns its path in a new temporary folder.
pub fn fetch(r: &Release) -> Res<PathBuf> {
    let exe_url = r.exe.as_ref().ok_or(format!("release {} has no macstyle.exe", r.version))?;
    let sum_url = r.sha256.as_ref().ok_or(format!("release {} has no macstyle.exe.sha256: not installed without a checksum", r.version))?;
    let want = String::from_utf8_lossy(&sys::http_get(sum_url)?).split_whitespace().next().unwrap_or("").to_lowercase();
    let bytes = sys::http_get(exe_url)?;
    let got = sha256_hex(&bytes);
    if want.len() != 64 || got != want { return Err(format!("the download of {} does not match its checksum: not installed", r.version)); }
    let dir = sys::temp_dir()?;
    let exe = dir.join("macstyle.exe");
    std::fs::write(&exe, sys::with_subsystem(&bytes, false)).ctx(&exe.display().to_string())?;
    Ok(exe)
}

fn run_hidden(exe: &Path, args: &[&str]) -> Res<i32> {
    let st = std::process::Command::new(exe).args(args).creation_flags(sys::CREATE_NO_WINDOW).status().ctx(&exe.display().to_string())?;
    Ok(st.code().unwrap_or(-1))
}

/// For you: started by the task "macstyle update (you)" every 5 days
pub fn run_user(check_only: bool) -> i32 {
    let st = Store::user();
    if !check_only { ui::open_log(&st.path("update.log")); }
    ui::plain(&format!("--- {} macstyle {} automatic update", sys::now().log(), env!("CARGO_PKG_VERSION")));
    let mut code = 0;
    match latest() {
        Ok(r) if newer(&r.version, env!("CARGO_PKG_VERSION")) => {
            ui::ok(&format!("new version {}", r.version));
            if !check_only {
                match fetch(&r) {
                    Ok(exe) => {
                        let c = run_hidden(&exe, &["install", "--yes", "--no-admin", "--from-update"]).unwrap_or(-1);
                        if c == 0 { ui::ok(&format!("macstyle {} set up", r.version)); } else { ui::warn(&format!("the new version's install ended with exit code {c}")); code = 1; }
                        if let Some(d) = exe.parent() { let _ = sys::remove(d); }
                    }
                    Err(e) => { ui::warn(&e); code = 1; }
                }
            }
        }
        Ok(r) => ui::ok(&format!("macstyle is up to date ({})", r.version)),
        Err(e) => { ui::warn(&format!("could not check for a new version: {e}")); code = 1; }
    }
    if !check_only && st.state.exists() { apps::upgrade(&st); }
    ui::close_log();
    code
}

/// For every account (allusers): the task \macstyle\macstyle-update, as SYSTEM. The new version
/// copies itself to Program Files; everyone gets it at their next sign-in.
pub fn run_all_users() -> i32 {
    ui::open_log(&sys::programdata().join(r"macstyle-allusers\update.log"));
    ui::plain(&format!("--- {} macstyle {} automatic update (all users)", sys::now().log(), env!("CARGO_PKG_VERSION")));
    let code = match latest() {
        Ok(r) if newer(&r.version, env!("CARGO_PKG_VERSION")) => match fetch(&r) {
            Ok(exe) => {
                let c = run_hidden(&exe, &["all-users", "--from-update"]).unwrap_or(-1);
                if let Some(d) = exe.parent() { let _ = sys::remove(d); }
                if c == 0 { ui::ok(&format!("macstyle {} copied for everyone", r.version)); 0 } else { ui::warn(&format!("exit code {c}")); 1 }
            }
            Err(e) => { ui::warn(&e); 1 }
        },
        Ok(r) => { ui::ok(&format!("macstyle is up to date ({})", r.version)); 0 }
        Err(e) => { ui::warn(&format!("could not check for a new version: {e}")); 1 }
    };
    ui::close_log();
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert!(newer("v2.0.1", "2.0.0"));
        assert!(newer("v2.10.0", "2.9.9"));
        assert!(!newer("v2.0.0", "2.0.0"));
        assert!(!newer("v1.9.0", "2.0.0"));
        assert!(!newer("nightly", "2.0.0"));
        assert_eq!(parse_version("v3"), Some((3, 0, 0)));
    }
    #[test]
    fn checksum() {
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}

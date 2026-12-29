// macstyle update: a new release from GitHub, checked against its SHA-256 checksum, then set up
// again with the same choices. The timer runs `update --auto` daily (and after a start that missed
// a day); --auto looks only when 5 days have passed since the last look, so it is every 5 days and
// not at every start.
use crate::paths;
use crate::sys::{self, Ctx, R};
use crate::{files, net, ui};

const LATEST: &str = "https://api.github.com/repos/TYFSADIK/macstyle/releases/latest";
const EVERY: i64 = 5 * 86400;

pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches('v');
    let mut it = s.split(['.', '-', '+']);
    let a = it.next()?.parse().ok()?;
    let b = it.next().unwrap_or("0").parse().ok()?;
    let c = it.next().unwrap_or("0").parse().unwrap_or(0);
    Some((a, b, c))
}

pub fn newer(tag: &str, current: &str) -> bool {
    match (parse_version(tag), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

fn asset_name() -> Option<&'static str> {
    match sys::machine().as_str() {
        "x86_64" => Some("macstyle-linux-x86_64"),
        "aarch64" | "arm64" => Some("macstyle-linux-aarch64"),
        _ => None,
    }
}

pub struct Release {
    pub tag: String,
    pub exe: Option<String>,
    pub sha: Option<String>,
}

/// The newest release; None when there is none yet.
pub fn latest() -> R<Option<Release>> {
    let url = std::env::var("MACSTYLE_UPDATE_URL").unwrap_or_else(|_| LATEST.into());
    let (code, body) = net::fetch(&url)?;
    if code == 404 {
        return Ok(None);
    }
    if code != 200 {
        return Err(format!("{url}: HTTP {code}"));
    }
    let v: serde_json::Value = serde_json::from_slice(&body).ctx("the release")?;
    let tag = v.get("tag_name").and_then(|t| t.as_str()).unwrap_or("").to_string();
    let want = asset_name();
    let mut exe = None;
    let mut sha = None;
    for a in v.get("assets").and_then(|a| a.as_array()).cloned().unwrap_or_default() {
        let name = a.get("name").and_then(|n| n.as_str()).unwrap_or("");
        let dl = a.get("browser_download_url").and_then(|n| n.as_str()).map(String::from);
        if Some(name) == want {
            exe = dl;
        } else if want.map(|w| name == format!("{w}.sha256")).unwrap_or(false) {
            sha = dl;
        }
    }
    Ok(Some(Release { tag, exe, sha }))
}

/// The new program's bytes, checked.
pub fn fetch(rel: &Release) -> R<Vec<u8>> {
    let exe = rel.exe.as_ref().ok_or("the release has no program for this processor")?;
    let sha = rel.sha.as_ref().ok_or("the release has no checksum file")?;
    let want = net::get_text(sha)?;
    let want = want.split_whitespace().next().unwrap_or("").to_lowercase();
    let data = net::get(exe)?;
    if want.len() != 64 || sys::sha256(&data) != want {
        return Err("the download does not match its checksum; nothing was changed".into());
    }
    Ok(data)
}

fn stamp() -> std::path::PathBuf {
    paths::get().state.join("update-checked")
}

pub fn run(args: &[String]) -> R<()> {
    let auto = args.iter().any(|a| a == "--auto");
    let check = args.iter().any(|a| a == "--check");
    let ps = paths::get();
    if auto {
        if !crate::config::Config::load().auto_update {
            return Ok(());
        }
        let last: i64 = files::read(&stamp()).trim().parse().unwrap_or(0);
        if sys::now_epoch() - last < EVERY {
            return Ok(());
        }
        ui::open_log(&ps.state.join("update.log"));
        ui::say(&format!("{} looking for a new macstyle", sys::now().iso()));
    }
    let current = env!("CARGO_PKG_VERSION");
    let rel = match latest() {
        Ok(Some(r)) => r,
        Ok(None) => {
            ui::ok(&format!("macstyle {current}: no release published yet"));
            if auto {
                let _ = std::fs::write(stamp(), sys::now_epoch().to_string());
            }
            return Ok(());
        }
        Err(e) => {
            // an offline computer tries again at the next run of the timer
            return Err(format!("could not look for a new version: {e}"));
        }
    };
    if auto {
        let _ = std::fs::write(stamp(), sys::now_epoch().to_string());
    }
    if !newer(&rel.tag, current) {
        ui::ok(&format!("macstyle {current} is up to date (newest release: {})", rel.tag));
        return Ok(());
    }
    if check {
        ui::ok(&format!("macstyle {} is out (this is {current}); macstyle update sets it up", rel.tag));
        return Ok(());
    }
    ui::info(&format!("downloading macstyle {}...", rel.tag));
    let data = fetch(&rel)?;
    let dest = paths::program();
    files::mkdir_p(dest.parent().unwrap())?;
    let tmp = dest.with_file_name(".macstyle.update");
    std::fs::write(&tmp, &data).ctx(tmp.display())?;
    files::chmod(&tmp, 0o755)?;
    if !sys::quiet(&tmp.to_string_lossy(), &["version"]) {
        let _ = std::fs::remove_file(&tmp);
        return Err("the new program does not run on this computer; nothing was changed".into());
    }
    std::fs::rename(&tmp, &dest).ctx(dest.display())?;
    ui::ok(&format!("macstyle {} is in {}", rel.tag, dest.display()));
    if crate::install::edition_installed().is_some() {
        ui::info("setting it up again with your choices...");
        let ok = std::process::Command::new(&dest).args(["install", "--from-update"]).status().map(|s| s.success()).unwrap_or(false);
        if !ok {
            return Err(format!("macstyle {} is in place, but setting it up stopped; run macstyle install", rel.tag));
        }
        // the background services run the new program from now on
        for svc in ["macstyle-darkswitch.service", "macstyle-autodark.service"] {
            sys::quiet("systemctl", &["--user", "try-restart", svc]);
        }
    }
    ui::ok(&format!("updated to {}; log out and back in for new extensions to start", rel.tag));
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions() {
        assert!(super::newer("v2.1.1", "2.1.0"));
        assert!(super::newer("v3.0.0", "2.9.9"));
        assert!(!super::newer("v2.1.0", "2.1.0"));
        assert!(!super::newer("v2.0.9", "2.1.0"));
    }
}

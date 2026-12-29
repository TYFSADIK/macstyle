// Steps both Linux editions (GNOME and KDE Plasma) share: the MacTahoe icons and cursor, the
// frosted icons, and the zsh setup of the terminal.
use crate::files::{self, put};
use crate::paths::{self, NAME};
use crate::sys::{self, Ctx, R};
use crate::{archive, net, ui, zshrc};
use std::path::{Path, PathBuf};

pub const ICONS_COMMIT: &str = "839848b9a8a38a92a6936e30c4abe35cc6f2546d"; // MacTahoe icon theme, 2026-09-10
const FASTFETCH_TAG: &str = "2.71.0";
const LSD_TAG: &str = "v1.2.0";
const ZSH_SUGGEST_TAG: &str = "v0.7.1";
const ZSH_HIGHLIGHT_TAG: &str = "0.8.0";
const FONT_URL: &str = "https://github.com/ryanoasis/nerd-fonts/releases/download/v3.5.1/JetBrainsMono.tar.xz";
const FONT_SHA256: &str = "04d5e8f903693f9dd13e16f867e994834e681eb3c72c0d337a770dcda09010cf";
const P10K_COMMIT: &str = "d05a1b00f9a61f9578bf9dc19b8451942dde8734"; // 2026-09-06
pub const WALLPAPERS: &[(&str, &str)] =
    &[("mountain", "Mountain"), ("sub-arctic", "Sub-Arctic"), ("coast", "Coast"), ("waterfall", "Waterfall"), ("orionids", "Orionids"), ("nuvole", "Nuvole")];
pub const DEFAULT_WALLPAPER: &str = "mountain";

/// The first folder directly in DIR whose name starts with PREFIX.
pub fn find_dir(dir: &Path, prefix: &str) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false) && e.file_name().to_string_lossy().starts_with(prefix))
        .map(|e| e.path())
        .collect();
    v.sort();
    v.into_iter().next()
}

/// A folder of stand-in programs that do nothing (for upstream installers that call tools a
/// computer may not have, or that fail without a terminal).
pub fn stand_ins(tmp: &Path, names: &[&str]) -> R<PathBuf> {
    let bin = tmp.join("bin");
    files::mkdir_p(&bin)?;
    for n in names {
        let p = bin.join(n);
        std::fs::write(&p, "#!/bin/sh\nexit 0\n").ctx(p.display())?;
        files::chmod(&p, 0o755)?;
    }
    Ok(bin)
}

pub fn path_with(dir: &Path) -> String {
    format!("{}:{}", dir.display(), sys::env("PATH"))
}

/// Run an upstream installer (a shell script of the theme's own project) in DIR, its output to LOG.
pub fn run_upstream(dir: &Path, prog: &str, args: &[&str], path: &str, log: &Path) -> bool {
    let Ok(logf) = std::fs::File::create(log) else { return false };
    let Ok(err) = logf.try_clone() else { return false };
    std::process::Command::new(prog)
        .args(args)
        .current_dir(dir)
        .env("PATH", path)
        .stdin(std::process::Stdio::null())
        .stdout(logf)
        .stderr(err)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn tail(log: &Path, n: usize) {
    let text = files::read(log);
    let lines: Vec<&str> = text.lines().collect();
    for l in &lines[lines.len().saturating_sub(n)..] {
        eprintln!("{l}");
    }
}

/// MacTahoe icons and cursor (light and dark), from the project, at a fixed commit.
pub fn icons() -> R<()> {
    let ps = paths::get();
    if ps.icons_dir.join("MacTahoe-light/index.theme").is_file() && ps.icons_dir.join("MacTahoe-dark/index.theme").is_file() {
        ui::ok("MacTahoe icons are already installed");
        return Ok(());
    }
    let url = format!("https://github.com/vinceliuice/MacTahoe-icon-theme/archive/{ICONS_COMMIT}.tar.gz");
    ui::info("downloading the MacTahoe icon theme (about 10 MB)...");
    let tmp = sys::temp_dir("icons")?;
    let data = net::get(&url).map_err(|e| format!("could not download {url} ({e}). Check the internet connection and run macstyle install again."))?;
    archive::untar_gz(&data, &tmp)?;
    let src = find_dir(&tmp, "MacTahoe-icon-theme-").filter(|s| sys::is_exec(&s.join("install.sh")));
    let Some(src) = src else { return Err(format!("the icon download looks wrong ({url}).")) };
    for t in ["MacTahoe", "MacTahoe-light", "MacTahoe-dark"] {
        files::keep_original(&ps.icons_dir.join(t))?;
    }
    // It ends with gtk-update-icon-cache, which a KDE-only system may not have; the cache only
    // speeds up GTK apps, so without the command a stand-in that does nothing is used
    let missing: Vec<&str> = if sys::have("gtk-update-icon-cache") { vec![] } else { vec!["gtk-update-icon-cache"] };
    let bin = stand_ins(&tmp, &missing)?;
    let log = tmp.join("icons.log");
    let dest = ps.icons_dir.to_string_lossy().into_owned();
    if !run_upstream(&src, "./install.sh", &["-d", &dest], &path_with(&bin), &log) {
        tail(&log, 15);
        return Err("the MacTahoe icon installer failed (see above).".into());
    }
    for t in ["MacTahoe", "MacTahoe-light", "MacTahoe-dark"] {
        files::mark_installed(&ps.icons_dir.join(t))?;
    }
    let _ = files::rm_rf(&tmp);
    ui::ok("MacTahoe icons and cursor installed");
    Ok(())
}

/// Frosted-glass copies of the MacTahoe icons, under their own names: the MacTahoe themes stay as
/// they are. Light and dark mode each use their own.
pub fn frosted_icons(frosted: bool) -> R<()> {
    if !frosted {
        return Ok(());
    }
    ui::step("Frosted-glass icons (about a minute)");
    let ps = paths::get();
    let tmp = sys::temp_dir("frosted")?;
    // Each from its own side: MacTahoe-dark has the light toolbar and tray icons dark panels need
    for (theme, src, mode) in [("MacTahoe-Frosted-Light", "MacTahoe-light", "light"), ("MacTahoe-Frosted-Dark", "MacTahoe-dark", "frosted-dark")] {
        let out = tmp.join(theme);
        crate::frost::theme::generate(&ps.icons_dir.join(src), &out, mode, false, true).map_err(|e| format!("could not make the {theme} icons: {e}"))?;
        put(&out, &ps.icons_dir.join(theme))?;
    }
    let _ = files::rm_rf(&tmp);
    ui::ok("MacTahoe-Frosted-Light and MacTahoe-Frosted-Dark");
    Ok(())
}

/// A program for the terminal the distribution does not package.
fn terminal_tool(name: &str, arch: Option<&str>, without: &str, url: impl Fn(&str) -> String) -> R<()> {
    let ps = paths::get();
    if sys::have(name) || sys::is_exec(&ps.bin_dir.join(name)) {
        return Ok(());
    }
    let Some(arch) = arch else {
        ui::warn(&format!("no {name} for this processor ({}); {without}", sys::machine()));
        return Ok(());
    };
    let tmp = sys::temp_dir("tool")?;
    let fetched = net::get(&url(arch)).and_then(|d| archive::untar_gz(&d, &tmp));
    if fetched.is_err() {
        ui::warn(&format!("could not download {name}; {without}"));
        let _ = files::rm_rf(&tmp);
        return Ok(());
    }
    match find_exec_named(&tmp, name) {
        Some(src) if sys::quiet(&src.to_string_lossy(), &["--version"]) => {
            put(&src, &ps.bin_dir.join(name))?;
            ui::ok(&format!("{name} in {}", ps.bin_dir.display()));
        }
        _ => ui::warn(&format!("the downloaded {name} does not run on this system; {without}")),
    }
    let _ = files::rm_rf(&tmp);
    Ok(())
}

fn find_exec_named(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        let ft = e.file_type().ok()?;
        if ft.is_dir() {
            if let Some(f) = find_exec_named(&p, name) {
                return Some(f);
            }
        } else if ft.is_file() && e.file_name() == name && sys::is_exec(&p) {
            return Some(p);
        }
    }
    None
}

/// A zsh plugin: the distribution's (terminal/macstyle.zsh looks in the same folders), or a download.
fn zsh_plugin(plugin: &str, tag: &str) -> R<()> {
    let ps = paths::get();
    let own = ps.data_home.join(NAME).join("zsh-plugins");
    for d in [Path::new("/usr/share"), Path::new("/usr/share/zsh/plugins"), Path::new("/usr/share/zsh/site-functions"), own.as_path()] {
        if d.join(plugin).join(format!("{plugin}.zsh")).is_file() {
            return Ok(());
        }
    }
    let tmp = sys::temp_dir("zsh")?;
    let url = format!("https://github.com/zsh-users/{plugin}/archive/refs/tags/{tag}.tar.gz");
    let dir = tmp.join(format!("{plugin}-{}", tag.trim_start_matches('v')));
    if net::get(&url).and_then(|d| archive::untar_gz(&d, &tmp)).is_ok() && dir.join(format!("{plugin}.zsh")).is_file() {
        put(&dir, &own.join(plugin))?;
        ui::ok(&format!("{plugin} {tag}"));
    } else {
        ui::warn(&format!("could not download {plugin}; the terminal works without it"));
    }
    let _ = files::rm_rf(&tmp);
    Ok(())
}

/// zsh with the round-pill prompt: the font, fastfetch, lsd, Powerlevel10k and the ~/.zshrc block.
pub fn terminal_shell(repo: &Path) -> R<()> {
    let ps = paths::get();
    let fontdir = ps.data_home.join("fonts/JetBrainsMonoNerdFont");
    let p10k = ps.data_home.join(NAME).join("powerlevel10k");
    if fontdir.join("JetBrainsMonoNerdFont-Regular.ttf").is_file() {
        ui::ok("JetBrainsMono Nerd Font is already installed");
    } else {
        ui::info("downloading the JetBrainsMono Nerd Font (about 7 MB)...");
        let data =
            net::get(FONT_URL).map_err(|e| format!("could not download {FONT_URL} ({e}). Check the internet connection and run macstyle install again."))?;
        if sys::sha256(&data) != FONT_SHA256 {
            return Err(format!("the font download does not match its checksum ({FONT_URL})."));
        }
        let tmp = sys::temp_dir("font")?;
        let font = tmp.join("font");
        files::mkdir_p(&font)?;
        archive::untar_xz(
            &data,
            &font,
            &[
                "OFL.txt",
                "JetBrainsMonoNerdFont-Regular.ttf",
                "JetBrainsMonoNerdFont-Bold.ttf",
                "JetBrainsMonoNerdFont-Italic.ttf",
                "JetBrainsMonoNerdFont-BoldItalic.ttf",
            ],
        )?;
        put(&font, &fontdir)?;
        let _ = files::rm_rf(&tmp);
        sys::quiet("fc-cache", &["-f", &ps.data_home.join("fonts").to_string_lossy()]);
        ui::ok("JetBrainsMono Nerd Font");
    }

    // fastfetch and lsd, from their projects when the distribution does not package them
    let (ffa, lsda) = match sys::machine().as_str() {
        "x86_64" => (Some("amd64"), Some("x86_64")),
        "aarch64" | "arm64" => (Some("aarch64"), Some("aarch64")),
        _ => (None, None),
    };
    terminal_tool("fastfetch", ffa, "new terminals open without the system summary", |a| {
        format!("https://github.com/fastfetch-cli/fastfetch/releases/download/{FASTFETCH_TAG}/fastfetch-linux-{a}.tar.gz")
    })?;
    terminal_tool("lsd", lsda, "ls stays as it is", |a| {
        format!("https://github.com/lsd-rs/lsd/releases/download/{LSD_TAG}/lsd-{LSD_TAG}-{a}-unknown-linux-gnu.tar.gz")
    })?;
    zsh_plugin("zsh-autosuggestions", ZSH_SUGGEST_TAG)?;
    zsh_plugin("zsh-syntax-highlighting", ZSH_HIGHLIGHT_TAG)?;

    // Powerlevel10k draws the prompt. A setup that loads it already keeps its own copy.
    let zshrc_path = ps.home.join(".zshrc");
    if zshrc_path.is_file() && files::read(&zshrc_path).contains("powerlevel10k") {
        ui::ok("Powerlevel10k: your own, loaded by ~/.zshrc");
    } else if p10k.join("powerlevel10k.zsh-theme").is_file() {
        ui::ok("Powerlevel10k is already downloaded");
    } else {
        ui::info("downloading Powerlevel10k...");
        let url = format!("https://github.com/romkatv/powerlevel10k/archive/{P10K_COMMIT}.tar.gz");
        let data = net::get(&url).map_err(|e| format!("could not download {url} ({e}). Check the internet connection and run macstyle install again."))?;
        let tmp = sys::temp_dir("p10k")?;
        archive::untar_gz(&data, &tmp)?;
        let src = find_dir(&tmp, "powerlevel10k-").filter(|s| s.join("powerlevel10k.zsh-theme").is_file());
        let Some(src) = src else { return Err(format!("the Powerlevel10k download looks wrong ({url}).")) };
        put(&src, &p10k)?;
        let _ = files::rm_rf(&tmp);
        ui::ok(&format!("Powerlevel10k (commit {})", &P10K_COMMIT[..7]));
    }
    // gitstatusd, Powerlevel10k's fast git helper: fetched now, so the first prompt needs no download.
    let gs = p10k.join("gitstatus/install");
    if gs.is_file() && !sys::quiet("sh", &[gs.as_os_str()]) {
        ui::warn("gitstatusd was not downloaded now; Powerlevel10k fetches it when you first open a terminal");
    }

    for f in ["macstyle.zsh", "p10k-base.zsh", "p10k-macstyle.zsh"] {
        put(&repo.join("terminal").join(f), &ps.config_home.join(NAME).join("zsh").join(f))?;
    }
    put(&repo.join("terminal/fastfetch.jsonc"), &ps.config_home.join("fastfetch/config.jsonc"))?;
    put(&repo.join("terminal/lsd/config.yaml"), &ps.config_home.join("lsd/config.yaml"))?;
    put(&repo.join("terminal/lsd/colors.yaml"), &ps.config_home.join("lsd/colors.yaml"))?;
    crate::completions::install()?;
    files::keep_original(&zshrc_path)?;
    let created = ps.state.join("zshrc-created");
    if !files::exists(&zshrc_path) && !files::exists(&created) {
        files::touch(&created)?;
    }
    zshrc::add(&zshrc_path)?;
    ui::ok("zsh: round pills prompt, typing help, Ctrl+R search, z jumps, ls with icons");
    Ok(())
}

/// Undo the ~/.zshrc lines (both editions).
pub fn terminal_undo() -> R<()> {
    let ps = paths::get();
    ui::step("Terminal");
    let z = ps.home.join(".zshrc");
    if z.is_file() && files::read(&z).contains(zshrc::MARK) {
        zshrc::remove(&z, files::exists(&ps.state.join("zshrc-created")))?;
        ui::ok("~/.zshrc: the macstyle lines are out (your own lines stay)");
    } else {
        ui::ok("nothing to undo in ~/.zshrc");
    }
    Ok(())
}

/// The account's login shell is zsh already?
pub fn login_is_zsh() -> bool {
    sys::login_shell().rsplit('/').next() == Some("zsh")
}

// macstyle darkswitch (GNOME): keep the GTK 3 theme, icon theme, shell theme, Blur my Shell styles,
// the dock's colours and the window-corner shadows in step with GNOME's Dark Style switch. Run by
// macstyle-darkswitch.service. It also does Auto Dark (Dark Style at sunset, light at sunrise),
// moves Night Shift's times along with the sun, and writes each day's dynamic wallpaper.
// GTK 4 and libadwaita apps follow through ~/.config/gtk-4.0/gtk.css, the wallpaper through
// picture-uri-dark; neither needs this.
use crate::config::Config;
use crate::dconf::{self, gget, gset};
use crate::{features, paths, sun, sys};
use std::io::BufRead;

const S: &str = "org.gnome.desktop.interface";
const U: &str = "/org/gnome/shell/extensions/user-theme/name";
const B: &str = "/org/gnome/shell/extensions/blur-my-shell";
const RWC: &str = "/org/gnome/shell/extensions/rounded-window-corners-reborn";
const D: &str = "/org/gnome/shell/extensions/dash2dock-lite"; // the dock on GNOME 43 to 49

fn shadow(v: &str) -> String {
    let p: Vec<&str> = v.split_whitespace().collect();
    format!("{{'horizontalOffset': 0, 'verticalOffset': {}, 'blurOffset': {}, 'spreadRadius': {}, 'opacity': {}}}", p[0], p[1], p[2], p[3])
}

/// Rounded Window Corners Reborn has one outline colour and one pair of shadows for both modes;
/// these match WhiteSur's own window outline and shadows in each mode.
fn corners(alpha: &str, focused: &str, unfocused: &str) {
    let _ = dconf::write(
        &format!("{RWC}/global-rounded-corner-settings"),
        &format!(
            "{{'padding': <{{'left': uint32 1, 'right': uint32 1, 'top': uint32 1, 'bottom': uint32 1}}>, 'keepRoundedCorners': <{{'maximized': false, 'fullscreen': false}}>, 'borderRadius': <uint32 12>, 'smoothing': <0.0>, 'borderColor': <(0.0, 0.0, 0.0, {alpha})>, 'enabled': <true>}}"
        ),
    );
    let _ = dconf::write(&format!("{RWC}/focused-shadow"), &shadow(focused));
    let _ = dconf::write(&format!("{RWC}/unfocused-shadow"), &shadow(unfocused));
}

pub fn is_dark() -> bool {
    gget(S, "color-scheme") == "'prefer-dark'"
}

pub fn apply() {
    let state = &paths::get().state;
    let dark = is_dark();
    let (v, i) = if dark { ("Dark", "dark") } else { ("Light", "light") };
    // Light uses WhiteSur-Light-soft: WhiteSur-Light with softer backgrounds.
    let g = if dark { "WhiteSur-Dark" } else { "WhiteSur-Light-soft" };
    if gget(S, "gtk-theme") != format!("'{g}'") {
        let _ = gset(S, "gtk-theme", g);
    }
    let icons = if state.join("frosted-icons").is_file() { format!("MacTahoe-Frosted-{v}") } else { format!("MacTahoe-{i}") };
    if gget(S, "icon-theme") != format!("'{icons}'") {
        let _ = gset(S, "icon-theme", &icons);
    }
    if dconf::read(U) != format!("'WhiteSur-{v}'") {
        let _ = dconf::write(U, &format!("'WhiteSur-{v}'"));
    }
    // GTK 4 older than 4.20 cannot follow Dark Style in CSS: point macstyle's marked line at this mode
    let css = paths::get().config_home.join("gtk-4.0/gtk.css");
    let text = crate::files::read(&css);
    if text.contains("macstyle: follows Dark Style") {
        let re = regex::Regex::new(r"WhiteSur-[A-Za-z-]*/gtk-4.0/gtk.css(.*macstyle: follows Dark Style)").unwrap();
        let new = re.replace_all(&text, |c: &regex::Captures| format!("{g}/gtk-4.0/gtk.css{}", &c[1])).into_owned();
        if new != text {
            let _ = std::fs::write(&css, new);
        }
    }
    if dark {
        let _ = dconf::write(&format!("{B}/panel/style-panel"), "2");
        let _ = dconf::write(&format!("{B}/dash-to-dock/style-dash-to-dock"), "2");
        let _ = dconf::write(&format!("{D}/background-color"), "(0.0, 0.0, 0.0, 0.25)");
        let _ = dconf::write(&format!("{D}/running-indicator-color"), "(1.0, 1.0, 1.0, 1.0)");
        corners("0.75", "9 20 -4 85", "6 16 -5 65");
    } else {
        // 0 = transparent: the light WhiteSur bar shows through the blur. Not a reset: since Blur my
        // Shell 78 the default is 4 (automatic), which follows GNOME's dark shell style.
        let _ = dconf::write(&format!("{B}/panel/style-panel"), "0");
        let _ = dconf::write(&format!("{B}/dash-to-dock/style-dash-to-dock"), "1");
        let _ = dconf::write(&format!("{D}/background-color"), "(1.0, 1.0, 1.0, 0.65)"); // the light theme's icons are dark
        let _ = dconf::write(&format!("{D}/running-indicator-color"), "(0.2, 0.2, 0.2, 1.0)");
        corners("0.12", "8 18 -4 68", "6 16 -5 50");
    }
    gterm();
}

/// GNOME Terminal (Ubuntu 24.04, Debian) has one set of colours: switch them too.
fn gterm() {
    let ps = paths::get();
    let id = crate::files::read(&ps.state.join("gnome-terminal-profile"));
    let id = id.trim();
    if id.is_empty() {
        return;
    }
    let palette = ps.data_home.join("org.gnome.Ptyxis/palettes/macstyle.palette");
    let _ = crate::palette::gterm_apply(&palette, &format!("/org/gnome/terminal/legacy/profiles:/:{id}"), None);
}

/// Sun-driven jobs, checked twice a minute (so a computer that slept catches up when it wakes).
fn sun_jobs(day_stamp: &mut String) {
    let cfg = Config::load();
    let ps = paths::get();
    let place = sun::place();
    if cfg.auto_dark {
        let stamp = ps.state.join("auto-dark-period");
        let period = sun::period(place);
        let last = std::fs::read_to_string(&stamp).unwrap_or_default();
        if last.trim() != period {
            // the first period after the install is only noted: Dark Style changes at the next
            // sunrise or sunset, and a switch you make by hand stays until then
            if !last.trim().is_empty() {
                let night = period.ends_with("night");
                if night != is_dark() {
                    let _ = gset(S, "color-scheme", if night { "prefer-dark" } else { "default" });
                }
            }
            let _ = std::fs::write(&stamp, period + "\n");
        }
    }
    let now = sys::now();
    let today = format!("{:04}-{:02}-{:02}", now.year, now.month, now.day);
    if *day_stamp != today {
        *day_stamp = today;
        if cfg.night_shift && dconf::has_schema("org.gnome.settings-daemon.plugins.color") {
            let _ = features::gnome_night_times(place);
        }
        if cfg.dynamic_wallpaper {
            let _ = features::gnome_dynamic_wallpaper(&cfg, place);
        }
    }
}

/// The service: apply now, then on every change of Dark Style; the sun's jobs alongside.
pub fn run() {
    apply();
    std::thread::spawn(|| {
        let mut day = String::new();
        loop {
            sun_jobs(&mut day);
            sys::sleep_secs(30.0);
        }
    });
    loop {
        let child = std::process::Command::new("gsettings")
            .args(["monitor", S, "color-scheme"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn();
        let Ok(mut child) = child else {
            sys::sleep_secs(10.0);
            continue;
        };
        let out = child.stdout.take().unwrap();
        for line in std::io::BufReader::new(out).lines() {
            if line.is_err() {
                break;
            }
            apply();
        }
        let _ = child.wait();
        sys::sleep_secs(2.0);
    }
}

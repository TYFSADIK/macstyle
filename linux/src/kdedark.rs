// KDE Plasma: when the global theme changes between light and dark, Konsole follows (the default
// profile for new windows, and every open macstyle tab), and so do the window buttons in the top
// bar. Run by macstyle-kde-darkswitch.path whenever ~/.config/kdeglobals changes, and at login.
// Also the Auto Dark service for Plasma: MacTahoe Dark at sunset, MacTahoe Light at sunrise.
use crate::kde::{self, kread};
use crate::{config::Config, paths, sun, sys};

fn write_kde(file: &str, group: &str, key: &str, value: &str) {
    for k in ["kwriteconfig6", "kwriteconfig5"] {
        if sys::have(k) {
            sys::quiet(k, &["--file", file, "--group", group, "--key", key, value]);
            return;
        }
    }
}

pub fn switch() {
    let dark = kde::is_dark_scheme();
    let (want, deco) = if dark { ("dark", "MacTahoe-Dark") } else { ("light", "MacTahoe-Light") };
    // The top bar's window buttons: written only when they change
    let js = format!(
        "panels().forEach(function (p) {{
        p.widgets('com.github.antroids.application-title-bar').forEach(function (w) {{
            w.currentConfigGroup = ['Appearance'];
            var now = String(w.readConfig('widgetButtonsAuroraeTheme'));
            if (now.indexOf('MacTahoe-') === 0 && now !== '{deco}') {{
                w.writeConfig('widgetButtonsAuroraeTheme', '{deco}');
                w.reloadConfig();
            }}
        }});
    }});"
    );
    let _ = kde::plasma_script(&js);
    if kread("konsolerc", "Desktop Entry", "DefaultProfile") != format!("macstyle-{want}.profile") {
        write_kde("konsolerc", "Desktop Entry", "DefaultProfile", &format!("macstyle-{want}.profile"));
    }
    // Open Konsole windows: every tab on a macstyle profile switches
    let names = sys::out(
        "gdbus",
        &["call", "--session", "--dest", "org.freedesktop.DBus", "--object-path", "/org/freedesktop/DBus", "--method", "org.freedesktop.DBus.ListNames"],
    );
    let re = regex::Regex::new(r"org\.kde\.konsole-[0-9]+").unwrap();
    let node = regex::Regex::new(r"^\s*node ([0-9]+) ").unwrap();
    for svc in re.find_iter(&names).map(|m| m.as_str().to_string()) {
        let intro = sys::out("gdbus", &["introspect", "--session", "--dest", &svc, "--object-path", "/Sessions"]);
        for s in intro.lines().filter_map(|l| node.captures(l).map(|c| c[1].to_string())) {
            let obj = format!("/Sessions/{s}");
            let cur = sys::out("gdbus", &["call", "--session", "--dest", &svc, "--object-path", &obj, "--method", "org.kde.konsole.Session.profile"]);
            let cur = cur.trim_start_matches("('").trim_end_matches("',)");
            if (cur == "macstyle light" || cur == "macstyle dark") && cur != format!("macstyle {want}") {
                sys::quiet(
                    "gdbus",
                    &[
                        "call",
                        "--session",
                        "--dest",
                        &svc,
                        "--object-path",
                        &obj,
                        "--method",
                        "org.kde.konsole.Session.setProfile",
                        &format!("macstyle {want}"),
                    ],
                );
            }
        }
    }
}

/// Plasma's Auto Dark: switch the global theme at sunrise and sunset. A switch you make by hand
/// stays until the next sunrise or sunset, as on a Mac.
pub fn auto_loop() {
    let stamp = paths::get().state.join("auto-dark-period");
    loop {
        let cfg = Config::load();
        if cfg.auto_dark {
            let place = sun::place();
            let period = sun::period(place);
            let last = std::fs::read_to_string(&stamp).unwrap_or_default();
            if last.trim() != period {
                if !last.trim().is_empty() {
                    let night = period.ends_with("night");
                    if night != kde::is_dark_scheme() {
                        let _ = kde::apply_lookandfeel(if night { kde::LAF_DARK } else { kde::LAF_LIGHT });
                        switch();
                    }
                }
                let _ = std::fs::write(&stamp, period + "\n");
            }
        }
        sys::sleep_secs(30.0);
    }
}

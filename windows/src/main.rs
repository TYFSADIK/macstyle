//! macstyle for Windows, in Rust: one program that sets up a macOS-like Windows 10 or 11 and puts
//! it all back again. See `macstyle help`.
#![cfg_attr(not(windows), allow(dead_code))]

mod allusers;
mod apps;
mod archive;
mod assets;
mod buttons;
mod darkswitch;
mod deploy;
mod desktop;
mod icons;
mod install;
mod lockscreen;
mod powertoys;
mod reg;
mod seelen;
mod shell;
mod store;
mod sys;
mod tasks;
mod terminal;
mod text;
mod ui;
mod uninstall;
mod update;

const HELP: &str = r#"macstyle for Windows: a macOS-like Windows 10 or 11, in one program.

  macstyle install [options]     set it up for you (run it as your normal user, not as administrator)
      --yes                      answer every question with its default
      --no-apps                  without the dock, top bar, Quick Look, search and dark-mode apps
      --no-terminal              leave the terminal and PowerShell alone
      --no-icons                 leave all icons alone
      --no-keyboard              no Mac shortcuts with Alt
      --no-admin                 skip the one step that needs administrator (every folder's icon)
      --window-buttons           also draw red, yellow and green window buttons at the top left
      --no-auto-update           no automatic update every 5 days
  macstyle uninstall [--yes] [--keep-apps]
                                 put everything back as it was before the first install
  macstyle all-users [--remove [--purge]] [--no-auto-update]
                                 as administrator: macstyle for every account on this computer
  macstyle update [--check]      look for a new version now (it runs by itself every 5 days)
  macstyle version

Double-click macstyle.exe to install with questions. Old PowerShell-style options (-Yes, -NoApps,
-WindowButtons...) work too."#;

/// "--no-apps", "-NoApps" and "/noapps" are the same option
fn norm(a: &str) -> String { a.trim_start_matches(['-', '/']).replace(['-', '_'], "").to_lowercase() }

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flags: Vec<String> = args.iter().filter(|a| a.starts_with(['-', '/'])).map(|a| norm(a)).collect();
    let has = |f: &str| flags.iter().any(|x| x == f);
    let mut cmd = args.iter().find(|a| !a.starts_with(['-', '/'])).map(|s| s.to_lowercase());
    // the background parts can also be told apart by the name they run under
    if cmd.is_none() {
        let me = std::env::current_exe().ok().and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase())).unwrap_or_default();
        cmd = match me.as_str() { "macstyle-darkswitch" => Some("darkswitch".into()), "macstyle-buttons" => Some("buttons".into()), "macstyle-update" => Some("update".into()), _ => None };
    }
    let background = matches!(cmd.as_deref(), Some("darkswitch" | "buttons" | "logon" | "machine-icons"));
    if !background { ui::init_console(); }
    shell::com_init();
    let double_clicked = cmd.is_none() && !background && sys::own_console();

    let unknown: Vec<&String> = flags.iter().filter(|f| ![
        "yes", "noapps", "noterminal", "noicons", "noadmin", "nokeyboard", "windowbuttons", "noautoupdate", "managed",
        "fromupdate", "keepapps", "remove", "purge", "check", "allusers", "source", "help", "h", "?", "version",
    ].contains(&f.as_str())).collect();
    if !unknown.is_empty() { ui::error(&format!("unknown option: {}\n", unknown.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "))); println!("{HELP}"); std::process::exit(2); }

    let code = match cmd.as_deref() {
        _ if has("help") || has("h") || has("?") => { println!("{HELP}"); 0 }
        Some("version") => { println!("macstyle {}", env!("CARGO_PKG_VERSION")); 0 }
        _ if has("version") => { println!("macstyle {}", env!("CARGO_PKG_VERSION")); 0 }
        None if !double_clicked => { println!("{HELP}"); 0 }
        None | Some("install") => install::run(install::Opts {
            yes: has("yes"), no_apps: has("noapps"), no_terminal: has("noterminal"), no_icons: has("noicons"),
            no_admin: has("noadmin"), no_keyboard: has("nokeyboard"), window_buttons: has("windowbuttons"),
            no_auto_update: has("noautoupdate"), managed: has("managed"), from_update: has("fromupdate"),
        }),
        Some("uninstall") => uninstall::run(uninstall::Opts { yes: has("yes"), keep_apps: has("keepapps") }),
        Some("all-users" | "allusers") => allusers::run(allusers::Opts { remove: has("remove"), purge: has("purge"), no_auto_update: has("noautoupdate"), from_update: has("fromupdate") }),
        Some("update") => if has("allusers") { update::run_all_users() } else { update::run_user(has("check")) },
        // the background parts
        Some("darkswitch") => darkswitch::run(),
        Some("buttons") => buttons::run(),
        Some("logon") => allusers::logon(),
        Some("machine-icons") => machine_icons(has("remove")),
        Some(other) => { ui::error(&format!("unknown command: {other}\n")); println!("{HELP}"); 2 }
    };
    if double_clicked {
        print!("\nPress Enter to close this window.");
        use std::io::Write;
        let _ = std::io::stdout().flush();
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    std::process::exit(code);
}

/// The administrator step, started (elevated) by install and uninstall
fn machine_icons(remove: bool) -> i32 {
    let log = sys::programdata().join(r"macstyle\machine-icons.log");
    ui::open_log(&log);
    let r = if remove { icons::machine_remove() } else { icons::machine_apply().map(|n| ui::plain(&format!("folders, C: drive and {n} shared shortcuts"))) };
    ui::close_log();
    if let Err(e) = &r {
        // (after a removal its folder may be gone: the error goes next to it)
        let at = if log.parent().map(|p| p.exists()).unwrap_or(false) { log.clone() } else { sys::programdata().join("macstyle-machine-icons.log") };
        ui::open_log(&at);
        ui::plain(&format!("Error: {e}"));
        ui::close_log();
    }
    if r.is_ok() { 0 } else { 1 }
}

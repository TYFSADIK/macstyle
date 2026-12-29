// macstyle for Linux: a macOS-like GNOME or KDE Plasma desktop, in one program.
// (c) Taki Sadik, GPL-3.0. The Windows edition lives in ../windows.
mod appfollow;
mod archive;
mod assets;
mod commands;
mod completions;
mod config;
mod darkswitch;
mod dconf;
mod distro;
mod downloads;
mod extensions;
mod features;
mod files;
mod frost;
mod gnome;
mod install;
mod kde;
mod kdedark;
mod net;
mod palette;
mod paths;
mod shared;
mod softtheme;
mod sun;
mod sys;
mod top;
mod ui;
mod uninstall;
mod update;
mod vscode;
mod zshrc;

const HELP: &str = "\
macstyle: a macOS-like desktop for GNOME and KDE Plasma (Fedora, Ubuntu, Debian, Arch, openSUSE).

  macstyle install [options]   set it up (macstyle install --help lists the options)
  macstyle uninstall [--yes]   put the desktop back as it was
  macstyle config [NAME VALUE] see or change the extras, wallpaper, icons, accent colour, dock
  macstyle dark [on|off|toggle|auto|manual]
                               dark mode now, or Auto Dark (dark at sunset, light at sunrise)
  macstyle wallpaper [NAME|next]
  macstyle shortcuts           the Mac keyboard shortcuts
  macstyle top                 Activity Monitor in the terminal (activity-monitor opens the app)
  macstyle doctor [--fix]      check that everything works, and repair it
  macstyle update [--check]    look for a new macstyle now (it also does every 5 days)
  macstyle version

Run it as your normal user from a terminal inside your desktop. Then log out and back in.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, rest) = match args.split_first() {
        Some((c, r)) => (c.as_str(), r.to_vec()),
        None => ("help", vec![]),
    };
    let result: sys::R<()> = match cmd {
        "install" => install::run(&rest),
        "uninstall" | "remove" => uninstall::run(&rest),
        "config" | "settings" => commands::config(&rest),
        "dark" => commands::dark(&rest),
        "wallpaper" => commands::wallpaper(&rest),
        "shortcuts" => commands::shortcuts(),
        "top" => top::run(&rest),
        "activity-monitor" => commands::activity_monitor(),
        "doctor" | "status" => commands::doctor(&rest),
        "update" => update::run(&rest),
        "completions" => completions::run(&rest),
        "version" | "--version" | "-V" => {
            println!("macstyle {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "help" | "--help" | "-h" => {
            println!("{HELP}");
            Ok(())
        }
        // the parts the background services and launchers run
        "darkswitch" => {
            if rest.first().map(String::as_str) == Some("--once") {
                darkswitch::apply();
            } else {
                darkswitch::run();
            }
            Ok(())
        }
        "kde-darkswitch" => {
            kdedark::switch();
            Ok(())
        }
        "kde-autodark" => {
            kdedark::auto_loop();
            Ok(())
        }
        "appfollow" => appfollow::run(&rest),
        "downloads" => std::process::exit(downloads::run(&rest)),
        "frostify" => frost::cli(&rest),
        "gterm-colors" => match rest.as_slice() {
            [palette, profile, ..] => palette::gterm_apply(std::path::Path::new(palette), profile, None),
            _ => Err("usage: macstyle gterm-colors PALETTE PROFILE_PATH".into()),
        },
        other => Err(format!("unknown command {other} (macstyle help lists them)")),
    };
    assets::cleanup();
    if let Err(e) = result {
        let installing = cmd == "install";
        ui::error(&if installing
            && !e.contains("macstyle install again")
            && !e.contains("Use --force")
            && !e.contains("unknown option")
            && !e.contains("is installed for this account")
            && !e.contains("without sudo")
            && !e.contains("run it from a terminal")
        {
            format!("{e}\nmacstyle stopped. Your desktop may be half set up: run macstyle install again, or macstyle uninstall to go back.")
        } else {
            e
        });
        std::process::exit(1);
    }
}

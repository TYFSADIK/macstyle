//! macstyle for Windows: a macOS-like Windows 10 or 11, in one command. Installs free, open-source
//! tools with winget (a dock and a top bar, Quick Look, Spotlight-like search, automatic dark mode),
//! the macOS cursor, the Inter and JetBrains Mono fonts, day-and-night wallpapers that follow dark
//! mode, and a terminal with the macstyle prompt. What it changes is saved first: uninstall puts it
//! all back.
use crate::store::Store;
use crate::sys::{self, Res};
use crate::{apps, deploy, desktop, icons, powertoys, seelen, shell, terminal, ui};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

#[derive(Default, Clone)]
pub struct Opts {
    pub yes: bool, pub no_apps: bool, pub no_terminal: bool, pub no_icons: bool, pub no_admin: bool,
    pub no_keyboard: bool, pub window_buttons: bool, pub no_auto_update: bool,
    /// set up by the all-users sign-in task: updates come from the computer-wide task
    pub managed: bool,
    pub from_update: bool,
}

struct Run { st: Store, o: Opts, winget: bool }

pub fn run(o: Opts) -> i32 {
    let st = Store::user();
    let _ = std::fs::create_dir_all(&st.state);
    let log = st.path(&format!("install-{}.log", sys::now().stamp()));
    ui::open_log(&log);
    ui::title(&format!("macstyle {}: a macOS-like Windows{}", env!("CARGO_PKG_VERSION"), if o.from_update { " (automatic update)" } else { "" }));
    let mut r = Run { st, o, winget: false };
    let res = r.all();
    let code = match res {
        Ok(()) => { finish(&log); 0 }
        Err(e) => {
            ui::plain("");
            ui::error(&format!("Error: {e}"));
            ui::plain("Your desktop is half set up: run macstyle.exe install again, or macstyle.exe uninstall to go back.");
            1
        }
    };
    ui::close_log();
    code
}

impl Run {
    fn all(&mut self) -> Res {
        self.preflight()?;
        self.st.begin()?;
        self.itself()?;
        self.apps()?;
        let start_apps = shell::start_apps().unwrap_or_default();
        self.at_sign_in(&start_apps);
        self.icons(&start_apps)?;
        self.machine_icons();
        self.top_bar_and_dock(&start_apps)?;
        ui::step("Fonts: Inter (like SF Pro) and JetBrains Mono with icons");
        desktop::fonts(&self.st)?;
        ui::step("The macOS cursor");
        desktop::cursor(&self.st)?;
        ui::step("Wallpapers that follow dark mode");
        desktop::wallpapers(&self.st)?;
        self.window_buttons()?;
        ui::step("Desktop settings");
        desktop::desktop(&self.st)?;
        ui::step("File Explorer like Finder");
        desktop::finder(&self.st)?;
        ui::step("Sounds: quiet, like a Mac");
        desktop::quiet_sounds(&self.st)?;
        ui::step("Lock screen: the same picture as the desktop");
        desktop::lock_screen(&self.st);
        self.keyboard()?;
        if self.o.no_keyboard && !self.o.no_apps { powertoys::only_search(&self.st)?; }
        ui::step("Terminal: the macstyle prompt, colours, font and a see-through window");
        if self.o.no_terminal { ui::warn("skipped (--no-terminal)"); } else { terminal::install(&self.st, &terminal::Opts { winget: self.winget })?; }
        Ok(())
    }

    fn preflight(&mut self) -> Res {
        ui::step("Checking this computer");
        let build = sys::os_build();
        if build < 17763 { return Err(format!("Windows 10 1809 or newer is needed (this is build {build}).")); }
        if sys::self_elevated() && std::env::var_os("MACSTYLE_ALLOW_ADMIN").is_none() {
            return Err("run it as your normal user, not \"Run as administrator\": the settings would go to the wrong account.".into());
        }
        self.winget = apps::winget().is_some();
        let edition = if build >= 22000 { "Windows 11" } else { "Windows 10" };
        ui::ok(&format!("{edition} (build {build})"));
        if !self.winget { ui::warn("winget is missing (install \"App Installer\" from the Microsoft Store): apps and terminal tools are skipped"); }
        Ok(())
    }

    fn itself(&self) -> Res {
        ui::step("macstyle itself: its program, Settings > Apps, automatic updates");
        deploy::deploy(&self.st)?;
        deploy::apps_entry(&self.st)?;
        ui::ok(&format!("{} (uninstall it from Settings > Apps too)", deploy::bin_dir(&self.st).display()));
        if self.o.managed { ui::ok("automatic updates: by the computer-wide task (set up for every account)"); }
        else if let Err(e) = deploy::auto_update(&self.st, !self.o.no_auto_update) { ui::warn(&format!("automatic updates are not set up: {e}")); }
        Ok(())
    }

    fn apps(&self) -> Res {
        ui::step("Apps: dock and top bar, Quick Look, search, dark mode");
        if self.o.no_apps { ui::warn("skipped (--no-apps)"); return Ok(()); }
        if !self.winget { ui::warn("skipped: no winget"); return Ok(()); }
        apps::install(&self.st);
        Ok(())
    }

    fn at_sign_in(&self, start_apps: &[shell::StartApp]) {
        ui::step("Apps: running now and at every sign-in");
        if self.o.no_apps { ui::warn("skipped (--no-apps)"); return; }
        if start_apps.is_empty() { ui::warn("the Start menu list is not available, so the apps were not set to start"); return; }
        apps::start_at_sign_in(&self.st, start_apps);
    }

    fn icons(&self, start_apps: &[shell::StartApp]) -> Res {
        ui::step("macOS icons: desktop, your folders, shortcuts and the dock");
        if self.o.no_icons { ui::warn("skipped (--no-icons)"); return Ok(()); }
        icons::install(&self.st, start_apps, &icons::Opts { with_dock: !self.o.no_apps })
    }

    fn machine_icons(&self) {
        ui::step("macOS icons for every folder, the C: drive and shared shortcuts (administrator, once)");
        if self.o.no_icons || self.o.no_admin { ui::warn("skipped"); return; }
        if !self.o.yes && !ui::ask("Windows allows these only for the whole computer and will ask for administrator. Go ahead? [Y/n]", true) {
            ui::warn("skipped");
            return;
        }
        // Recorded before it runs: if it stops halfway, the uninstall still undoes what it changed
        let marker = self.st.path("machine-icons.txt");
        let had = marker.exists();
        let _ = crate::text::write(&marker, &sys::now().iso());
        let agent = deploy::bin_path(&self.st, "macstyle-agent.exe");
        match sys::shell_run(&agent, "machine-icons", SW_HIDE, Some("runas"), true) {
            Err(_) => {
                if !had { let _ = std::fs::remove_file(&marker); }   // nothing ran
                ui::warn("skipped: administrator was not approved (run the install again to try once more)");
            }
            Ok(Some(0)) | Ok(None) => { sys::icons_changed(); ui::ok("every folder, the C: drive and the Start menu shortcuts shared by all users"); }
            Ok(Some(c)) => ui::warn(&format!("did not finish (exit code {c}); see {}", sys::programdata().join(r"macstyle\machine-icons.log").display())),
        }
    }

    fn top_bar_and_dock(&self, start_apps: &[shell::StartApp]) -> Res {
        ui::step("Top bar and dock like macOS (Seelen UI)");
        if self.o.no_apps { ui::warn("skipped (--no-apps)"); return Ok(()); }
        if !seelen::present(start_apps) { ui::warn("Seelen UI is not installed: skipped"); return Ok(()); }
        let mut n = 0;
        seelen::while_stopped(|| { n = seelen::set_look(&self.st)?; Ok(()) })?;
        seelen::start(start_apps);
        ui::ok("top bar: system menu, the app name in bold, status icons, Control Centre and the clock on the right");
        ui::ok(&format!("dock: Finder, Launchpad and {} more, the Trash after a divider; magnified under the pointer", n.saturating_sub(2)));
        ui::ok("a dock on every screen: the main one with your apps, the others with the windows open on them");
        Ok(())
    }

    fn window_buttons(&self) -> Res {
        ui::step("Window buttons: close, minimize and zoom at the top left, like macOS");
        let lnk = sys::startup().join("macstyle window buttons.lnk");
        if !self.o.window_buttons {
            // off unless asked for (--window-buttons); a copy started by an earlier install is stopped
            sys::kill("macstyle-buttons");
            let _ = std::fs::remove_file(&lnk);
            ui::ok("Windows' own window buttons (add --window-buttons for the Mac ones)");
            return Ok(());
        }
        let exe = deploy::bin_path(&self.st, "macstyle-buttons.exe");
        shell::create_shortcut(&lnk, &shell::Shortcut { target: &exe, args: "buttons", description: "macstyle: close, minimize and zoom buttons at the top left of app windows", minimized: false })?;
        self.st.add_installed_path(&lnk);
        sys::start(&exe, "buttons")?;
        ui::ok("red, yellow and green buttons at the top left of every app window (they start at every sign-in)");
        Ok(())
    }

    fn keyboard(&self) -> Res {
        ui::step("Keyboard: Mac shortcuts with the key where Cmd is (Alt)");
        if self.o.no_keyboard || self.o.no_apps { ui::warn("skipped"); return Ok(()); }
        powertoys::mac_keyboard(&self.st).map(|_| ())
    }
}

fn finish(log: &std::path::Path) {
    ui::step("Done");
    ui::plain(&format!(r#"    Sign out and back in once, so every app picks up the fonts and the cursor.

    After that:
      - The dock and top bar run from Seelen UI (its settings: right-click the top bar).
        Click the Windows logo at the top left to sleep, restart, shut down or lock.
        It, QuickLook, PowerToys and Auto Dark Mode start by themselves at every sign-in.
      - Icons: some apps and taskbar pins show the new icon only after signing in again.
      - Press Space on a file in File Explorer to preview it; Alt+Space to search.
      - Dark mode (Settings > Personalization > Colors, or Auto Dark Mode's tray icon)
        switches the wallpaper too.
      - Alt works like Cmd on a Mac: Alt+C copy, Alt+V paste, Alt+Z undo, Alt+S save,
        Alt+W close, Alt+Q quit (Ctrl works as before). Alt+Space searches.
      - The dock magnifies the icon under the pointer, like macOS.
      - Open Windows Terminal for the macstyle prompt.
      - Every 5 days macstyle looks for a new version and updates the apps it installed.

    Undo everything:  macstyle.exe uninstall   (or Settings > Apps > macstyle > Uninstall)
    Log of this run:  notepad "{}""#, log.display()));
}

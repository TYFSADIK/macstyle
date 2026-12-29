# macstyle

**A macOS-like desktop for Fedora, Ubuntu, Debian, Arch and openSUSE (GNOME or KDE Plasma) and Windows, in one command.**

[![test](https://github.com/TYFSADIK/macstyle/actions/workflows/test.yml/badge.svg)](https://github.com/TYFSADIK/macstyle/actions/workflows/test.yml)
![GNOME 43 to 51](https://img.shields.io/badge/GNOME-43%20to%2051-4a86cf)
![KDE Plasma 6](https://img.shields.io/badge/KDE%20Plasma-6-1d99f3)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20and%2011-0078d4)
[![licence: GPL-3.0](https://img.shields.io/badge/licence-GPL--3.0-blue)](LICENSE)

Maintained by **Taki Sadik**.

![The same desktop in light and dark: Files, the top bar with the app's menus, and the dock](docs/screenshots/desktop.jpg)

macstyle gives your desktop the macOS features that make daily work easier: a dock, the app's menus in the top bar, window buttons on the left, Quick Look, Mac keyboard shortcuts, an Activity Monitor, and a Dark Style that switches everything at once, wallpaper included, by itself at sunset if you like. It keeps itself up to date. Everything it changes is saved first, and one command puts it all back.

## Install

### Linux: Fedora, Ubuntu, Debian, Arch, openSUSE

macstyle for Linux is one program, written in Rust, with everything it puts on your desktop inside it (extensions, themes, wallpapers, widgets, the terminal setup). Open a terminal inside your GNOME or KDE Plasma desktop and run:

```bash
curl -LO https://github.com/TYFSADIK/macstyle/releases/latest/download/macstyle-linux-x86_64
chmod +x macstyle-linux-x86_64
./macstyle-linux-x86_64 install
```

(On an ARM computer: `macstyle-linux-aarch64`.) Or from a clone of the repository:

```bash
git clone https://github.com/TYFSADIK/macstyle
cd macstyle
./install.sh
```

`./install.sh` uses the program built in `linux/` if there is one, builds it if Rust is installed, or downloads the release for your processor and checks it against its SHA-256.

Then **log out and log back in**: GNOME starts new extensions only at login. Inside KDE Plasma, the same command sets up the [KDE edition](#kde-plasma). From then on the program is `macstyle` (in `~/.local/bin`).

- Type it without `sudo`. It asks for your password itself, once, for a few small packages and a Firefox setting.
- It takes a minute or two. It downloads the MacTahoe icon theme, a terminal font, the Inter font and Powerlevel10k, and on older GNOME versions the extensions and theme made for that version.
- It needs nothing else: no Python, no git, no curl. The program is static, so the same file runs on every distribution below.
- To build it yourself: install [Rust](https://rustup.rs), then in the `linux` folder `cargo build --release`; the program is `linux/target/release/macstyle`.
- If `git` is missing: `sudo dnf install git` (Fedora), `sudo apt install git` (Ubuntu, Debian), `sudo pacman -S git` (Arch) or `sudo zypper install git` (openSUSE).
- Distributions made from these (Linux Mint, Pop!_OS, Zorin, Manjaro, EndeavourOS, CachyOS, Nobara...) are treated like the one they come from, as long as the desktop is GNOME 43 or newer, or Plasma 6. They are not tested one by one.
- On Arch, update first (`sudo pacman -Syu`). On openSUSE, `sudo` asks for the root password.
- Image-based systems (Fedora Silverblue and Kinoite, Bazzite, openSUSE Aeon, SteamOS) do not let an installer add packages: macstyle sets up the rest and prints the command for the packages. This path is checked only in part, not on a real one.

| Distribution | GNOME | Notes |
|---|---|---|
| Fedora 44, 45 | 50, 51 | everything, with the bundled, tested extensions |
| Fedora 42, 43 | 48, 49 | extensions from extensions.gnome.org for that version |
| Ubuntu 26.04 LTS, 26.10 | 50, 51 | everything; Ubuntu Dock is switched off |
| Ubuntu 24.04 LTS | 46 | the theme is built for GNOME 46 |
| Debian 13 | 48 | Ptyxis is installed as the terminal (Console cannot be styled) |
| Debian 12 | 43 | the system menu, but no top-bar app menus (AppMenu needs GNOME 45); the theme is built for GNOME 43 |
| Arch Linux | 51 | everything, with the bundled extensions |
| openSUSE Tumbleweed | 51 | everything; the two zsh plugins are downloaded, openSUSE has no packages of them |

Any GNOME from 43 up works: for each extension, the install uses the bundled copy if it declares your GNOME version, otherwise downloads the release made for it, and skips it with a message if there is none. Nothing made for another version is ever switched on.

### KDE Plasma

The same `./install.sh`, run inside a Plasma 6 desktop (Fedora KDE 40 and newer, Kubuntu 25.04 and newer, Debian 13 with KDE, Arch, openSUSE Tumbleweed). Plasma 5 (Kubuntu 24.04, Debian 12) is not supported.

| Distribution | Plasma | Tested in CI |
|---|---|---|
| Fedora 43, 44 (KDE) | 6.5 to 6.8 | yes |
| Ubuntu 26.04 (Kubuntu) | 6.x | yes |
| Debian 13 (KDE) | 6.3 | yes |
| Arch Linux (KDE) | 6.8 | yes |
| openSUSE Tumbleweed (KDE) | 6.8 | yes |

### Windows 10 and 11

Download **macstyle.exe** from the [latest release](https://github.com/TYFSADIK/macstyle/releases/latest) and double-click it, or run it in a terminal (not as administrator):

```powershell
.\macstyle.exe install
```

Then sign out and back in once.

- It is one program, written in Rust, with everything it needs inside it (icons, wallpapers, the dock theme, the terminal settings). Nothing else to download first, no PowerShell scripts, no execution policy to change.
- Windows may say it protects your PC the first time (SmartScreen: the program is not signed): **More info > Run anyway**.
- It lists itself in **Settings > Apps**, so you can uninstall it from there too.
- **Automatic updates every 5 days**: a task in Task Scheduler (as you, no administrator) looks for a new macstyle release, checks the download against its SHA-256 checksum and sets it up quietly, and updates the apps macstyle installed with winget. If the computer was off at that time, it runs as soon as it can afterwards; it does not run at every start. The log is `%LOCALAPPDATA%\macstyle\update.log`. `macstyle.exe update` checks now; `--no-auto-update` turns it off.

To build it yourself: install [Rust](https://rustup.rs), then in the `windows` folder `cargo build --release`; the program is `windows\target\release\macstyle.exe`.

#### For every account on the computer

To give everyone who uses the computer the same look, including people who sign in for the first time later, run this once in a terminal **as administrator**:

```powershell
.\macstyle.exe all-users
```

It copies macstyle to `C:\Program Files\macstyle`, sets the folder and drive icons for the whole computer, and adds two scheduled tasks. `\macstyle\macstyle` runs at every sign-in, as the person signing in, and sets macstyle up for them in the background (once per version; the first time it also installs the apps for them, and every 5 days it updates those apps). `\macstyle\macstyle-update` looks for a new version every 5 days and copies it to Program Files, so everyone gets it at their next sign-in. Someone who uninstalls macstyle for themselves is not set up again. Each person's log is `%LOCALAPPDATA%\macstyle-allusers.log`.

`macstyle.exe all-users --remove` puts each person back at their next sign-in; once everyone has signed in, `macstyle.exe all-users --remove --purge` deletes the tasks and the copy in Program Files.

## What you get

### Linux

#### Menus and window buttons in the top bar

![VS Code maximized: its window buttons, its menus and an open File menu in the top bar](docs/screenshots/menus.png)

- The top bar shows the menus of the app you are using (File, Edit, View...), for VS Code, Chrome, Firefox, LibreOffice and other apps that publish their menus (GNOME 45 and newer).
- Maximize a window and its close, minimize and maximize buttons move into the top bar.
- Window buttons sit on the left, as on a Mac.
- Click the logo at the top left for a system menu like the Apple menu: About This System, System Settings, Software, Force Quit, Sleep, Restart, Shut Down, Lock Screen and Log Out. It is part of AppMenu; on GNOME 43 and 44, where AppMenu does not run, macstyle's own small System Menu extension has it.
- Apps you install later follow too: a small background service sets up every Chromium or Electron app (Chrome, Brave, VS Code, Discord...) when it is installed or updated.

#### A dock that magnifies

![The dock, with the Files icon magnified under the pointer](docs/screenshots/dock.png)

Icons grow gently under the pointer, on a translucent dock that steps aside when a window needs the space: Dash2Dock Motion on GNOME 50 and 51, Dash2Dock Lite on GNOME 43 to 49. If neither exists for your GNOME version, Dash to Dock is set up the same way, without magnification.

#### Downloads fan

![The Downloads fan: the newest files fanned out above the dock, with thumbnails](docs/screenshots/downloads-fan.jpg)

Click **Downloads** in the dock and your newest files fan out, with thumbnails (GNOME 50 and 51; on older versions the icon opens the folder). Right-click it for *Open Downloads Folder*, *Open Most Recent Download* and *Show Most Recent in Files*.

#### Dark Style switches everything

| Light | Dark |
|---|---|
| ![The desktop with Dark Style off](docs/screenshots/light.jpg) | ![The desktop with Dark Style on](docs/screenshots/dark.jpg) |

With `macstyle install --frosted-icons` (or later `macstyle config icons frosted`), the icons are frosted glass, in light and dark; `macstyle config icons normal` goes back to the normal ones.

Turn on **Dark Style** in Quick Settings and apps, top bar, dock, icons, window shadows, the terminal and the wallpaper all follow (each wallpaper has a day and a night picture).

#### A terminal that looks the part

![The terminal in light and dark: the distribution logo with system info, round pills in the prompt, ls with icons](docs/screenshots/terminal.jpg)

- Each new terminal opens with your distribution's logo and a short system summary.
- The prompt is a row of round pills: the folder, the git branch (green when clean, amber with changes), and on the right the time, an error pill when a command fails, and how long a slow command took.
- Grey suggestions from your history as you type, green and red commands, Ctrl+R history search, `z name` to jump to a folder, `ls` with icons.
- Ptyxis (Fedora, Ubuntu 25.10+, Debian 13) and GNOME Terminal (Ubuntu 24.04) both get the colours, the font and a see-through window, in light and dark.

#### And also

Quick Look (press Space on a file in Files), a blurred translucent top bar and dock, rounded corners on every window, a matching second top bar on a second monitor, Alt+Tab as a cover flow, a "magic lamp" minimize, desktop icons, clipboard history, Caffeine, and six day-and-night wallpaper pairs from KDE in Settings > Appearance.

### KDE Plasma

- **A top bar** with a system menu like the Apple menu (About This Computer, System Settings, Force Quit, Sleep, Restart, Shut Down, Lock Screen, Log Out), the menus of the app in front (KDE and Qt apps: Dolphin, Kate, Konsole, Okular and more), the tray and the clock.
- **Window buttons in the top bar**: maximize a window and its title bar goes away; close, minimize and maximize move into the top bar.
- **An app launcher** like Launchpad, first in the dock (or Alt+F1): all your apps in a grid, with search.
- **A dock**: centred, floating, as wide as its icons, and it steps aside when a window needs the space. Plasma's dock does not magnify icons under the pointer.
- **Window buttons on the left**, in macOS order (close, minimize, maximize).
- **MacTahoe** for everything: the global theme in light and dark, the Plasma style, colours, window decorations, Kvantum for Qt and KDE apps, the icons and the cursor.
- **Dark mode**: MacTahoe Dark at sunset and MacTahoe Light at sunrise, by itself ([Auto Dark](#extras-on-linux-new-in-21)), or by hand with `macstyle dark` or in System Settings > Colors & Themes > Global Theme. Apps, panels, icons, the wallpaper and Konsole follow.
- **Frosted-glass icons**, if you want them: `macstyle config icons frosted` makes light and dark frosted versions of the MacTahoe icons, and they switch with the theme. The normal MacTahoe icons stay as they are.
- **The same terminal**: Konsole with the macstyle colours (light and dark), see-through with blur, and zsh with the round-pill prompt.
- **Spotlight**: Alt+Space searches apps, files and more (KRunner, part of Plasma).

There is no Space-bar Quick Look in Dolphin; its Information panel (F11) shows a preview of the selected file.

### Extras on Linux (new in 2.1)

These come with the install, on GNOME and on KDE Plasma. Each one is a setting: `macstyle config NAME on` or `off` switches it at any time, and switching one off puts back exactly what you had before, not GNOME's or KDE's default.

| Setting | What it does | GNOME | KDE | At install |
|---|---|:-:|:-:|:-:|
| `shortcuts` | Mac keyboard shortcuts, with Super where Cmd is ([the list](#mac-keyboard-shortcuts)). | yes | yes | on |
| `auto-dark` | Dark mode at sunset, light at sunrise, like the Auto appearance on a Mac. The times are worked out from your time zone, so no location service is asked. A switch you make by hand stays until the next sunrise or sunset. | yes | yes | on |
| `touchpad` | Tap to click, natural scrolling, two-finger right click, a slightly quicker pointer. | yes | yes | on |
| `inter-font` | Inter, the free font closest to Apple's SF Pro, for the whole interface (if SF Pro is installed, it is used instead). | yes | yes | on |
| `quiet-sounds` | No click and event sounds; alerts keep theirs. | yes | | on |
| `center-windows` | New windows open in the middle of the screen. | yes | yes | on |
| `clock-weekday` | The day of the week in the top bar's clock. | yes | | on |
| `hot-corner` | The top-left corner opens the overview; `off` makes it a plain corner. | yes | | on |
| `night-shift` | Warmer screen colours from sunset to sunrise, at the same times as Auto Dark. | yes | yes | off |
| `dynamic-wallpaper` | The wallpaper fades slowly from its day picture to its night one at sunset, and back at sunrise. | yes | | off |
| `auto-update` | Looks for a new macstyle every 5 days (not at every start), checks the download against its SHA-256 and sets itself up again with your choices. If the computer was off, it looks at the next start. The log is `~/.local/state/macstyle/update.log`. | yes | yes | on |

`macstyle config` with nothing after it shows them all with their state, and also:

| Setting | Values |
|---|---|
| `icons` | `normal` or `frosted` (frosted glass, light and dark) |
| `wallpaper` | `mountain`, `sub-arctic`, `coast`, `waterfall`, `orionids` or `nuvole` |
| `accent` | `blue`, `teal`, `green`, `yellow`, `orange`, `red`, `pink`, `purple`, `slate` or `default` (GNOME 47 and newer) |
| `dock-size` | the dock's icon size in pixels, or `default` (GNOME) |
| `dock-position` | `bottom`, `left`, `right` or `default` (GNOME) |

```bash
macstyle config night-shift on
macstyle config dynamic-wallpaper on
macstyle config dock-position left
macstyle config icons frosted
```

#### Mac keyboard shortcuts

| Keys | GNOME | KDE Plasma |
|---|---|---|
| Super+Space | search (the overview) | search (KRunner) |
| Super+Q, Super+W | close the window | close the window |
| Super+H | hide (minimize) | hide (minimize) |
| Ctrl+Super+F | full screen | full screen |
| Ctrl+Super+Q | lock the screen | lock the screen |
| Shift+Super+3 | screenshot of the whole screen | screenshot of the whole screen |
| Shift+Super+4 | screenshot of an area | screenshot of an area |
| Shift+Super+5 | the screenshot tool | the screenshot tool |
| Super+, | Settings | System Settings |
| Super+V | notifications | |
| Ctrl+Shift+Esc | Activity Monitor | System Monitor |
| Super+Alt+Esc | Force Quit (Activity Monitor) | System Monitor |
| Ctrl+Super+Space | next keyboard layout (it was Super+Space) | |

GNOME and KDE's own shortcuts for the same things keep working (Alt+F4, Super+L, Print...). `macstyle shortcuts` prints the list; `macstyle config shortcuts off` gives the keys back to GNOME or KDE.

#### Activity Monitor

Ctrl+Shift+Esc, or **Activity Monitor** in the app grid, opens the best system monitor this computer has: Mission Center or Resources if you installed one, otherwise GNOME System Monitor or KDE's System Monitor. With none of them, it opens `macstyle top` in a terminal.

`macstyle top` is an Activity Monitor for the terminal, built into macstyle: CPU with a minute of history, memory, swap, disk and network at the top; every process below with its CPU, memory and user. Keys: `c` `m` `p` `n` sort by CPU, memory, PID or name; `/` searches; `a` shows all users or only you; `q` quits the chosen process and `f` force quits it (both ask first); Space pauses; Esc leaves. `macstyle top --once` prints one plain page, for scripts.

#### The macstyle command

```text
macstyle config [NAME VALUE]     show or change the settings above
macstyle dark [on|off|toggle]    switch dark mode now
macstyle dark auto|manual        follow the sun, or stop following it
macstyle dark status             what it is now, and today's sunrise and sunset
macstyle wallpaper [NAME|next]   change the wallpaper (its day and night pictures)
macstyle shortcuts               the Mac keyboard shortcuts
macstyle top [--once]            Activity Monitor in the terminal
macstyle activity-monitor        open the Activity Monitor app
macstyle doctor [--fix]          check that everything is in place and running, and repair it
macstyle update [--check]        look for a new version now
macstyle install [OPTIONS]       set it up again (your choices are kept)
macstyle uninstall               put everything back
macstyle completions zsh|bash    tab completion (the macstyle terminal has it already)
macstyle version
```

`macstyle doctor` looks at the parts that can break: the extensions (on disk, switched on and running in GNOME Shell), the themes and icons, the window buttons, the background services, the update timer, the program itself and the terminal setup (on KDE: the global theme, the widgets and the Konsole profiles). `--fix` sets macstyle up again with your choices.

### Windows

- **A top bar like the macOS menu bar**, from Seelen UI (open source): the Windows logo where the Apple menu is (click it to sleep, restart, shut down, lock or sign out), the name of the app in front in bold ("Finder" on the desktop and in File Explorer), and on the right the status icons, Control Centre, notifications and the date and time ("Fri 27 Nov 2:53 AM").
- **A dock like the macOS dock**: Finder first, then Launchpad (all your apps), the apps you had pinned, and the Trash at the end after a divider. The icons sit on the glass without tiles and **magnify under the pointer**: the icon you point at grows, its neighbours a little less, and they make room for each other (a small Seelen UI theme, [windows/seelen-theme](windows/seelen-theme)). Every screen has a dock: the main one with your apps, the others with the windows open on that screen. Seelen UI's own wallpaper is switched off so the macstyle wallpaper shows.
- **Mac window buttons, if you want them** (`--window-buttons`, off by default): red, yellow and green buttons drawn at the top left of app windows ([windows/src/buttons.rs](windows/src/buttons.rs)). Off by default because most Windows apps (Edge, Chrome, Teams, Terminal, File Explorer) draw their own title bar: Windows offers no way to remove their buttons, so the Mac ones would sit beside them and over the app's tabs.
- **Quick Look**: press Space on a file in File Explorer to preview it (QuickLook).
- **Spotlight**: Alt+Space searches apps, files and more (PowerToys). Only the PowerToys parts macstyle uses run: search and Keyboard Manager; nine modules that would otherwise run in the background (about 400 MB) are switched off.
- **Dark mode on a schedule** with a tray switch (Auto Dark Mode), and **wallpapers that follow it**: the day picture in light mode, the night one in dark mode.
- **macOS icons everywhere Windows allows**: blue folders in File Explorer and on the desktop (Windows 11 draws a folder with files in it from its contents, so the folders on your desktop and directly in your folders each get the blue folder of their own; folders you make later show it in lists and the sidebar), Desktop, Documents, Downloads and the other folders with their macOS icons, This PC, Recycle Bin and Network on the desktop, the hard drive, app shortcuts in the Start menu, on the desktop and the taskbar, and the apps in the dock (MacTahoe icons).
- **The macOS cursor**, the **Inter** font (close to SF Pro) and **JetBrains Mono** with icons.
- **The same terminal**: Windows Terminal with the macstyle colours (light and dark), see-through, and PowerShell with the round-pill prompt (Starship), grey suggestions, `z` jumps, `ls` with icons and fastfetch.
- **One bar, like macOS**: Seelen UI hides the Windows taskbar while its dock runs (it comes back if Seelen UI is closed).
- **Mac shortcuts with the key where Cmd is**: Alt+C copy, Alt+V paste, Alt+X cut, Alt+Z undo, Alt+Shift+Z redo, Alt+A select all, Alt+S save, Alt+F find, Alt+T new tab, Alt+Shift+T reopen tab, Alt+W close, Alt+N new, Alt+P print, Alt+R reload, Alt+L address bar, Alt+Q quit (PowerToys Keyboard Manager). Ctrl works as before. Apps lose their Alt+letter menu keys; `--no-keyboard` leaves the keyboard alone.
- **Quiet, like a Mac**: no sounds for clicks, folders, devices and the like; notifications and alerts keep theirs.
- **The lock screen** shows the same picture as the desktop (Windows Spotlight off; the uninstall switches it back on, or puts your own picture back).
- **File Explorer like Finder**: file names without extensions, no status bar or tick boxes, no OneDrive banners, Gallery out of the sidebar (Home, with your recent files, stays: it is Finder's Recents).
- Taskbar icons centred, the macOS blue as accent colour. Touchpads already scroll the Mac way ("natural") on Windows by default.

Windows cannot move an app's own window buttons or put its menus in the top bar: the Mac buttons are drawn over each window, beside Windows' own, and apps keep their menus in their windows. Icons that apps draw themselves (inside their windows, and Store apps in the taskbar) keep their own look. Shortcuts keep their small arrow (macOS aliases have one too): hiding it draws black squares on current Windows 11.

## What the install changes

**Linux.** Everything goes into your home folder, except the packages and one Firefox setting: GNOME extensions in `~/.local/share/gnome-shell/extensions`; WhiteSur themes in `~/.themes`; MacTahoe icons and cursor (and the frosted icons, if you ask for them) in `~/.local/share/icons`; wallpapers; the `macstyle` program in `~/.local/bin`; small background services, all the same program (systemd user units: `macstyle-darkswitch` follows Dark Style and does Auto Dark, `macstyle-appfollow` sets up Chromium and Electron apps, `macstyle-update.timer` looks for a new version every 5 days); the Inter font in `~/.local/share/fonts`; an Activity Monitor launcher; for the extras, GNOME's own settings (shortcuts, touchpad, sounds, Night Light), each put back by the uninstall; launcher copies so Chromium, Electron apps and Firefox run as X11 apps whose menus reach the top bar; a Firefox default in `/etc/firefox/policies/policies.json` (Debian's Firefox ESR: `/usr/lib/firefox-esr/distribution/policies.json`); for the terminal, two marked blocks in `~/.zshrc` and configs in `~/.config`. Your login shell does not change: the terminal app runs zsh.

Packages: the top-bar menu libraries (libdbusmenu), the Apps Menu extension, Sushi (Quick Look), and for the terminal zsh, zsh-autosuggestions, zsh-syntax-highlighting, fzf, zoxide, fastfetch and lsd (downloaded from their projects where the distribution does not package them). GNOME 47 and older also get `sassc` to build the theme.

**Windows.** Apps with winget, started right away and at every sign-in (a shortcut in your Startup folder for Seelen UI and QuickLook; PowerToys and Auto Dark Mode set that up themselves); fonts for your account only (no administrator); the cursor, wallpaper, accent and taskbar settings in your part of the registry; icons: desktop icons in your part of the registry, a hidden desktop.ini in your own folders, the icon of matching app shortcuts, and an icon pack, the top bar and dock layout and a few settings in Seelen UI (`%APPDATA%\com.seelen.seelen-ui`, each saved first); with administrator (asked once, `--no-admin` skips it) the icon of every folder and the C: drive and of the shortcuts shared by all users, from `%ProgramData%\macstyle`; macstyle itself in `%LOCALAPPDATA%\macstyle\bin` (`macstyle.exe`, and the same program without a console window under the names its background parts run as: `macstyle-darkswitch.exe`, the dark-mode watcher, which sleeps until the theme changes and is started from your Startup folder; with `--window-buttons`, `macstyle-buttons.exe`; and `macstyle-update.exe`, started every 5 days by the task `macstyle update` in Task Scheduler) and its entry in Settings > Apps; the macstyle dock theme in `%APPDATA%\com.seelen.seelen-ui\themes\macstyle-dock`; PowerToys' unused modules switched off in its settings (saved first); a marked block in your PowerShell profiles; a Windows Terminal profile.

**KDE Plasma.** Everything goes into your home folder, except two packages (Kvantum and gdbus) and, for the terminal, the same packages as above: MacTahoe KDE (global theme, Plasma style, colours, window decorations, Kvantum theme) in `~/.local/share` and `~/.config/Kvantum`; MacTahoe icons and cursor (and the frosted icons, if you ask for them); three Plasma widgets in `~/.local/share/plasma/plasmoids`; six day-and-night wallpaper packages in `~/.local/share/wallpapers`; two Konsole profiles; small services, all the `macstyle` program in `~/.local/bin` (`macstyle-kde-darkswitch` switches Konsole and the top bar's window buttons with the theme, `macstyle-autodark` switches the theme at sunset and sunrise, `macstyle-update.timer` looks for a new version every 5 days); for the extras, the shortcuts (`kglobalshortcutsrc`), the touchpad (`kcminputrc`), the font and Night Color. The KDE settings files it changes (`kdeglobals`, `kwinrc`, the panels and others) are each saved whole before the first change and put back whole by the uninstall.

Before changing anything, the first run saves your settings and every file it replaces (Linux: `~/.local/state/macstyle/original/`, Windows: `%LOCALAPPDATA%\macstyle\original\`). Running the install again is safe: it keeps that first copy.

### Options

| Linux | Windows | What it does |
|---|---|---|
| `-y`, `--yes` | `--yes` | Answer every question with its default (no prompts). |
| `--no-packages` | | Skip everything that needs `sudo`. |
| `--no-apps` | `--no-apps` | Linux: leave VS Code, Chrome and Firefox alone. Windows: no dock, top bar, Quick Look, search or dark-mode apps. |
| `--no-terminal` | `--no-terminal` | Leave the terminal and the shell alone. |
| | `--no-icons` | Leave all icons alone. |
| | `--no-keyboard` | No Mac shortcuts with Alt. |
| | `--window-buttons` | Also draw Mac window buttons at the top left of app windows (see above). |
| | `--no-admin` | Skip the step that needs administrator (every folder, the C: drive, shared shortcuts). |
| `--frosted-icons` | | Frosted-glass icons, light and dark, on GNOME and KDE Plasma (`--normal-icons` goes back). |
| `--wallpaper NAME` | | The wallpaper to start with: mountain, sub-arctic, coast, waterfall, orionids or nuvole. |
| `--no-shortcuts` | | No Mac keyboard shortcuts. |
| `--no-auto-dark`, `--night-shift`, `--dynamic-wallpaper` | | Auto Dark off; Night Shift on; the dynamic wallpaper on. |
| `--no-touchpad`, `--no-inter`, `--no-quiet` | | Leave the touchpad, the font or the sounds alone. |
| `--no-auto-update` | `--no-auto-update` | No automatic update every 5 days. |
| `--force` | | Run on a distribution macstyle does not know (without packages). |

On Linux your choices are kept (`~/.local/state/macstyle/config.json`) for the next run and for the automatic updates; `macstyle config` changes them later. On Windows the options of the PowerShell version (`-Yes`, `-NoApps`, `-WindowButtons`...) still work.

## Uninstall

```bash
macstyle uninstall        # Linux (or ./uninstall.sh in the repository)
.\macstyle.exe uninstall  # Windows (or Settings > Apps > macstyle > Uninstall)
```

It brings back the settings and files saved by the first install, removes what the install added and stops the background services. Then log out and back in. On Linux the packages stay installed (they are harmless); on Windows it offers to uninstall the apps it installed (`--keep-apps` keeps them) and removes the automatic update. It also undoes an install made by the shell version of macstyle (Linux) or the PowerShell version (Windows).

## Tested

Every push installs macstyle on Fedora 43, 44 and 45, Ubuntu 24.04 and 26.04, Debian 12 and 13, Arch and openSUSE Tumbleweed (GNOME), Fedora 43 and 44, Ubuntu 26.04, Debian 13, Arch and openSUSE Tumbleweed (KDE Plasma), and Windows Server 2025, in CI ([tests/](tests/)). On Linux it first builds the macstyle program (static, Rust) with its unit tests and Clippy, then in each distribution's container installs it, checks the extras (shortcuts, touchpad, sounds, the Activity Monitor, Auto Dark's times, `macstyle doctor`), opens zsh and checks that the prompt, the suggestions, the history search and the coloured commands load without an error, starts GNOME Shell (headless) and checks that every switched-on extension is running, takes a screenshot, uninstalls, and checks that the settings are back exactly as they were. On Windows it builds macstyle.exe and runs its unit tests, checks the fonts, cursor, wallpaper, dark-mode watcher, the top bar and dock layout, folder icons, PowerShell profiles, prompt, Windows Terminal profile, the Settings > Apps entry and the update task (every 5 days, not at start-up), uninstalls and checks the registry, the folders and Seelen UI's settings are back, then sets it up for every account and removes that again. The same program is also cross-built on Linux and tested in Wine ([tests/wine-windows.sh](tests/wine-windows.sh)), down to every registry value and file being back after the uninstall. The Windows edition is also tried on a real Windows 11 laptop (build 26300) before a release.

![The macstyle desktop on Fedora 45, 44 and 43, Ubuntu 26.04 and 24.04, Arch Linux, Debian 13 and 12, and openSUSE Tumbleweed, each with the top bar and the dock, as captured by the install test](docs/screenshots/tested.jpg)

| | GNOME | Extensions running | Dock |
|---|---|---|---|
| Fedora 45 | 51 | 19 of 19 | Dash2Dock Motion |
| Fedora 44 | 50 | 19 of 19 | Dash2Dock Motion |
| Fedora 43 | 49 | 18 of 18 | Dash2Dock Lite |
| Ubuntu 26.04 | 50 | 18 of 18 | Dash2Dock Motion |
| Ubuntu 24.04 | 46 | 17 of 17 | Dash2Dock Lite |
| Debian 13 | 48 | 17 of 17 | Dash2Dock Lite |
| Debian 12 | 43 | 12 of 12 | Dash2Dock Lite |
| Arch Linux | 51 | 18 of 18 | Dash2Dock Motion |
| openSUSE Tumbleweed | 51 | 18 of 18 | Dash2Dock Motion |

Each one uninstalls back to the same settings it started with. The screenshots come from a headless GNOME Shell in a container; they show the top bar and the dock, not a live login with apps open.

**KDE Plasma.** The test starts KWin and Plasma without a screen, installs macstyle, and asks Plasma itself for the result: the global theme, colours, icons, cursor, Kvantum, window decoration and buttons, the two panels and their widgets, the wallpaper, the Konsole profiles. Then it switches to MacTahoe Dark and checks that Kvantum and Konsole follow, uninstalls, and checks that every file under `~/.config` and `~/.local/share` is exactly as before and that Plasma comes back with its own panel. (No screenshots: KWin's screenshot path needs a graphics card, which the test machines do not have.)

## Good to know

- Extensions start only after you log out and back in. An app that is open during the install changes the next time you start it.
- On GNOME 43 to 49, the dock (Dash2Dock Lite) builds itself again when you switch Dark Style: for about 5 to 8 seconds it can show only the app grid, then the other icons come back by themselves.
- Some apps run as X11 apps (through XWayland) so that their menus can reach the top bar. With X11 apps open, logging out takes about 5 seconds longer (a GNOME issue).
- AppMenu, Multi Monitors Bar, Rounded Window Corners Reborn, Unite and Dash2Dock Motion are bundled with fixes of our own ([patches/](patches/)); extensions.gnome.org does not update them; macstyle's own updates (every 5 days, or `macstyle update`) bring new versions of them.
- The SF Pro font is not included because of Apple's licence; if you have it, macstyle uses it on Linux.

## Credits and licence

macstyle is built on the work of many people: the authors of the GNOME extensions, the WhiteSur GTK theme and MacTahoe icons by vinceliuice, the KDE wallpaper artists, and on Windows Seelen UI, QuickLook, PowerToys, Auto Dark Mode, Starship and the apple_cursor project. [CREDITS.md](CREDITS.md) lists each one, its licence and what we changed.

macstyle's own code is under the [GNU General Public License 3.0](LICENSE). The bundled parts keep their own licences.

# Credits

macstyle brings together the work of many people. Thank you to all of them.

Every part keeps its own licence. The licence texts are in this repository:

- GPL-3.0: [LICENSE](LICENSE)
- GPL-2.0: [extensions-50/user-theme@gnome-shell-extensions.gcampax.github.com/COPYING](extensions-50/user-theme@gnome-shell-extensions.gcampax.github.com/COPYING)
- AGPL-3.0: [extensions/live-lockscreen@nick-redwill/LICENSE.txt](extensions/live-lockscreen@nick-redwill/LICENSE.txt)
- MIT: [themes/COPYING.WhiteSur](themes/COPYING.WhiteSur) and [extensions/clipboard-indicator@tudmotu.com/LICENSE.rst](extensions/clipboard-indicator@tudmotu.com/LICENSE.rst)
- CC-BY-SA-4.0 (wallpapers): <https://creativecommons.org/licenses/by-sa/4.0/>

## GNOME Shell extensions

These are copied from the projects below. [extensions/](extensions/) holds copies that work on GNOME 45 to 51; [extensions-50/](extensions-50/) and [extensions-51/](extensions-51/) hold the ones that need a different copy for each version. On a GNOME version a copy does not declare (Ubuntu 24.04, Debian 12 and 13, older Fedora), the install downloads the same extension from extensions.gnome.org or its project's GitHub releases instead, checked for that version; those downloads are not part of this repository. Five of them carry our own changes; each change is also kept as a patch in [patches/](patches/).

| Extension | Project | Version | Licence |
|---|---|---|---|
| AppMenu | <https://github.com/ChathurangaBW/AppMenu> | 15, changed | GPL-3.0 |
| Blur my Shell | <https://github.com/aunetx/blur-my-shell> | 78 | GPL-3.0 |
| Caffeine | <https://github.com/eonpatapon/gnome-shell-extension-caffeine> | 61 | GPL-2.0 |
| Clipboard Indicator | <https://github.com/Tudmotu/gnome-shell-extension-clipboard-indicator> | 74 | MIT |
| Compiz alike magic lamp effect | <https://github.com/hermes83/compiz-alike-magic-lamp-effect> | 25 | GPL-3.0 |
| Coverflow Alt-Tab | <https://github.com/dsheeler/CoverflowAltTab> | 88 (GNOME 50), 91 (GNOME 51) | GPL-3.0 |
| Dash2Dock Motion | <https://github.com/Unmade760/dash2dock-motion> | commit `ada4c34` (with Dash to Dock 110), changed | GPL-2.0 |
| Desktop Icons NG (DING) | <https://gitlab.com/rastersoft/desktop-icons-ng> | 105 | GPL-3.0 |
| Just Perfection | <https://gitlab.gnome.org/jrahmatzadeh/just-perfection> | 37 | GPL-3.0 |
| Live Lock Screen | <https://github.com/nick-redwill/LiveLockScreen> | 4.0.2 | AGPL-3.0 |
| Multi Monitors Bar | <https://github.com/FrederykAbryan/multi-monitors-bar_fapv2> | 62, changed | GPL-2.0 |
| Rounded Window Corners Reborn | <https://github.com/flexagoon/rounded-window-corners> | 25 (GNOME 50), 26 (GNOME 51), changed | GPL-3.0 |
| Status Area Horizontal Spacing | <https://gitlab.com/p91paul/status-area-horizontal-spacing-gnome-shell-extension> | 33 | GPL-2.0-or-later |
| Top Bar Organizer Plus | <https://github.com/ShibasishPaul/top-bar-organizer-plus> | 17.3 | GPL-3.0 |
| Unite | <https://github.com/hardpixel/unite-shell> | 85, changed | GPL-3.0 |
| User Themes | <https://gitlab.gnome.org/GNOME/gnome-shell-extensions> | 50.4 (GNOME 50), 51.0 (GNOME 51) | GPL-2.0-or-later |
| Downloads Fan | this repository (our own) | 0.3 | GPL-2.0-or-later |
| System Menu (GNOME 43 and 44) | this repository (our own; the logos in `icons/` are from AppMenu, GPL-3.0) | 0.1 | GPL-3.0-or-later |

Two more extensions come from Fedora packages and are not in this repository: Apps Menu (`gnome-shell-extension-apps-menu`) and Background Logo (`gnome-shell-extension-background-logo`).

### Our changes

- **AppMenu** ([patches/appmenu-v15-real-menus.patch](patches/appmenu-v15-real-menus.patch)): shows an app's real menus in the top bar. That covers apps that publish them over DBusMenu (VS Code, Chrome, Firefox) and GTK apps that publish their menu bar (LibreOffice and others). Entries are built only when a menu opens, so the bar stays fast. A second patch ([patches/appmenu-v15-gnome51.patch](patches/appmenu-v15-gnome51.patch)) makes it run on GNOME 51 as well as 50. A third ([patches/appmenu-v15-system-menu.patch](patches/appmenu-v15-system-menu.patch)) is for its system menu: About This System opens the right page of Settings on GNOME 46 and newer, and Software and Force Quit try other apps too, with a message if none is installed.
- **Dash2Dock Motion** ([patches/dash2dock-motion-local.diff](patches/dash2dock-motion-local.diff)): a guard for logout, a lighter dock shadow in light mode, and the icon theme's full-colour Launchpad icon on the Show Applications button. (Dash to Dock's own fix for a crash at logout, which we used to add, is now part of the project.)
- **Multi Monitors Bar** ([patches/multi-monitors-bar-v62.patch](patches/multi-monitors-bar-v62.patch)): the second monitor's bar copies the main bar. It shows the same items in the same order, Unite's window buttons work on it, and it gets the same blur. The overview on the second monitor is laid out like the one on the main monitor. At login it waits for GNOME's startup animation to end before it reads the overview's dash.
- **Rounded Window Corners Reborn** ([patches/rwc-v25-local.diff](patches/rwc-v25-local.diff) for GNOME 50, [patches/rwc-v26-local.diff](patches/rwc-v26-local.diff) for GNOME 51): a window minimized while the overview was open gets its rounded corners back when it returns.
- **Unite** ([patches/unite-v85-local.diff](patches/unite-v85-local.diff)): runs on GNOME 51 too, and swaps its window-button style only after GNOME has finished restyling the top bar. Swapping it during that step crashed GNOME Shell when a window was maximized together with Blur my Shell 78.

These five copies have no version number in `metadata.json`, so extensions.gnome.org never replaces them with the unchanged versions.

## Themes, icons and cursor

- **WhiteSur GTK theme** by vinceliuice: <https://github.com/vinceliuice/WhiteSur-gtk-theme>, commit `d578265`, MIT ([themes/COPYING.WhiteSur](themes/COPYING.WhiteSur)). `WhiteSur-Light` and `WhiteSur-Dark` were built with the theme's own installer. Our change: the highlight of top-bar menus in the shell theme ([patches/whitesur-menu-highlight.diff](patches/whitesur-menu-highlight.diff)). On Windows, the window buttons ([windows/src/buttons.rs](windows/src/buttons.rs)) are drawn in code with the colours and shapes of the theme's `labwc` button images. The install also makes `WhiteSur-Light-soft`, a copy of `WhiteSur-Light` with softer backgrounds ([linux/src/softtheme.rs](linux/src/softtheme.rs), [lib/map-softer.json](lib/map-softer.json)).
- **MacTahoe KDE** by vinceliuice: <https://github.com/vinceliuice/MacTahoe-kde>, LGPL-3.0 (its global themes say GPL-3.0). Not in this repository: the KDE edition downloads commit `cbf6a1f` and installs its global themes, Plasma styles, colour schemes, window decorations (assembled as its own installer does) and Kvantum theme. Our change: in both global themes, the window buttons are in macOS order, `ButtonsOnLeft=XIA` instead of `XAI`, so they stay that way when Plasma switches between light and dark.
- **MacTahoe icon theme and cursor** by vinceliuice: <https://github.com/vinceliuice/MacTahoe-icon-theme>, GPL-3.0. Not in this repository: the install downloads commit `839848b9` and runs the theme's own installer. For Windows, `windows/icons/` holds copies of some of its icons from that commit, as SVG (the dock) and rendered to `.ico` (File Explorer, the desktop and shortcuts); the list is in `windows/icons/map.txt`.

## KDE Plasma widgets and frosted icons

The choice of widgets and the frosted icon generator come from **macOS Tahoe Dotfiles for KDE Plasma 6** (the `tahoe-dotfiles` project), whose author no longer works on it and gave its code to macstyle. The author's own code is now part of macstyle, under the GNU General Public License 3.0 ([LICENSE](LICENSE)). That does not cover other people's work, which keeps its own licence. The widgets in [kde/plasmoids/](kde/plasmoids/) are other people's work, copied from it. macstyle sets their options ([kde/layout.js](kde/layout.js)) and changes one line of the launcher ([patches/tahoe-launcher-favorites.patch](patches/tahoe-launcher-favorites.patch)): it no longer passes a setting it does not have to Plasma, an error at every start on Plasma 6.3 and 6.6. The other two are unchanged:

| Widget | Project | Version | Licence |
|---|---|---|---|
| kMenu (the system menu) | <https://github.com/51n7/kMenu> | 1.0 | GPL-2.0-or-later |
| Application Title Bar (a maximized window's buttons) by Anton Kharuzhy | <https://github.com/antroids/application-title-bar> | 0.10.0 | GPL-3.0-or-later |
| Launcher (MacTahoe Liquid KDE) by Lester Cordero Murillo, based on TahoeLauncher by EliverLara | <https://github.com/lestercorderomurillo/macos-tahoe-liquid-kde>, <https://github.com/EliverLara/TahoeLauncher> | not given | GPL-3.0 (see below) |

- **The launcher's licence**: its `metadata.json` and the project it comes from say GPL-3.0, and TahoeLauncher's README says GPLv3, while TahoeLauncher's licence file, kept with the launcher, is [GPL-2.0](kde/plasmoids/org.kde.mac-tahoe-liquid-kde.launcher/LICENSE-TahoeLauncher). The ten launcher files whose TahoeLauncher originals have a licence notice are GPL-2.0-or-later, which allows GPL-3.0; the others have none. Those ten notices, missing from the copy macstyle got, are back as they are in TahoeLauncher. They name Weng Xuetian, Eike Hein, Aurélien Gâteau, Ivan Cukic, Prateek SU and Friedrich Schriewer. Lester Cordero Murillo's own changes: Copyright (C) 2026 Lester Cordero Murillo.
- **Frosted icon generator** ([linux/src/frost/](linux/src/frost/)): a translation into Rust of the `convert` package and `frostify.py` from `tahoe-dotfiles` (until version 2.0 macstyle shipped them unchanged, in Python). The Rust version gives the same files: on the whole MacTahoe theme, in each of its modes, its output was compared with the Python one byte for byte. Its Finder icons are drawn from the MacTahoe icon theme (GPL-3.0). With `--frosted-icons`, the install runs it on the MacTahoe icons, which are GPL-3.0, so the icons it makes are too. macstyle makes the dark set from `MacTahoe-dark` and never writes over the MacTahoe themes.

## Wallpapers

From KDE Plasma (<https://invent.kde.org/plasma/plasma-workspace-wallpapers>), licence CC-BY-SA-4.0:

- "Mountain" by Andy Betts
- "Sub-Arctic", "Coast", "Waterfall", "Orionids" and "Nuvole" by Krystian Zajdel

The day and night pictures were scaled and cropped from 5120×2880 PNG to 3840×2160 JPEG. These changed pictures are shared under the same licence. Details: [wallpapers/CREDITS.txt](wallpapers/CREDITS.txt).

## Terminal

- **Powerlevel10k** by Roman Perepelitsa: <https://github.com/romkatv/powerlevel10k>, MIT. Not in this repository: the install downloads commit `d05a1b0`, unless your own zsh setup loads Powerlevel10k already, and runs its gitstatus installer, which fetches the `gitstatusd` program. [terminal/p10k-base.zsh](terminal/p10k-base.zsh) is a settings file made with Powerlevel10k's configuration wizard (rainbow style), used when you have no `~/.p10k.zsh`. [terminal/p10k-macstyle.zsh](terminal/p10k-macstyle.zsh) turns the segments into round pills.
- **JetBrains Mono** by JetBrains, with icons added by **Nerd Fonts** (<https://github.com/ryanoasis/nerd-fonts>), SIL Open Font License 1.1. Not in this repository: the install downloads `JetBrainsMono.tar.xz` of Nerd Fonts v3.5.1, checks its SHA-256, and keeps four styles and `OFL.txt`.
- From Fedora's own repositories, installed with dnf and not bundled: zsh-autosuggestions (MIT), zsh-syntax-highlighting (BSD-3-Clause), fastfetch (MIT), lsd (Apache-2.0), fzf (MIT) and zoxide (MIT). These are the projects' own licences; Fedora's packages also list those of the libraries built into them.

## macstyle's own code

`install.sh`, `uninstall.sh`, [linux/](linux/) (except `src/frost`, see above), [lib/](lib/), [settings/](settings/), [terminal/](terminal/) (except `p10k-base.zsh`, see above), [windows/](windows/), [tests/](tests/) and the Downloads Fan and System Menu extensions are macstyle's own, under the GNU General Public License 3.0 ([LICENSE](LICENSE)). The Downloads Fan files are marked GPL-2.0-or-later, which allows GPL-3.0.

The Linux edition is a Rust program too ([linux/src/](linux/src/)), one static file. Built into it, each under its own licence (all allow GPL-3.0): **ureq**, **rustls** with **ring** and **webpki-roots** (MIT or Apache-2.0, ISC; webpki-roots carries Mozilla's root certificates, MPL-2.0), **serde** and **serde_json**, **regex**, **fancy-regex**, **sha2**, **flate2**, **tar**, **lzma-rs**, **zip**, **crossterm** and **libc** (MIT or Apache-2.0, or MIT), with the crates they use (listed in [linux/Cargo.lock](linux/Cargo.lock)). It also carries the files the install puts in place (the extensions, themes, wallpapers, Plasma widgets and terminal settings, credited above). Auto Dark's sunrise and sunset come from NOAA's published solar formulas and the coordinates of the time zone database.

The Windows edition is a Rust program ([windows/src/](windows/src/)). Built into `macstyle.exe` with it, each under its own licence (all allow GPL-3.0): **windows-rs** by Microsoft (<https://github.com/microsoft/windows-rs>, MIT or Apache-2.0), **serde_json**, **regex** and **sha2** (MIT or Apache-2.0), **winreg** (MIT) and **zip** (MIT), with the crates they use (listed in [windows/Cargo.lock](windows/Cargo.lock)). `macstyle.exe` also carries the macstyle files the install puts in place: the MacTahoe icons, the wallpapers, the dock theme and the terminal settings, credited above.

## Not included

The SF Pro font belongs to Apple and is not shared here. macstyle uses it only if it is already installed on the computer.

## Downloaded by the install, not in this repository

Linux:

- Extensions for GNOME versions the bundled copies do not cover, from <https://extensions.gnome.org> (each under its own licence, listed on its page) and Unite from <https://github.com/hardpixel/unite-shell/releases> (GPL-3.0).
- **WhiteSur GTK theme** for GNOME 47 and older, built by its own installer: <https://github.com/vinceliuice/WhiteSur-gtk-theme>, commit `d578265`, MIT.
- **fastfetch** (<https://github.com/fastfetch-cli/fastfetch>, MIT) and **lsd** (<https://github.com/lsd-rs/lsd>, Apache-2.0), only on distributions that do not package them.

Windows (installed with winget from their publishers):

- **Seelen UI**, the dock and top bar: <https://github.com/eythaann/Seelen-UI>, AGPL-3.0.
- **QuickLook**: <https://github.com/QL-Win/QuickLook>, GPL-3.0.
- **PowerToys**: <https://github.com/microsoft/PowerToys>, MIT.
- **Auto Dark Mode** (Microsoft Store): <https://github.com/AutoDarkMode/Windows-Auto-Night-Mode>, GPL-3.0.
- **Starship** (ISC), **fastfetch** (MIT), **zoxide** (MIT), **fzf** (MIT), **lsd** (Apache-2.0).
- **PSReadLine** 2.3.6 (<https://github.com/PowerShell/PSReadLine>, BSD-2-Clause): from the PowerShell Gallery (not winget) into your own PowerShell modules folder when Windows PowerShell has only 2.0, for the grey suggestions.
- **macOS cursors** by ful1e5: <https://github.com/ful1e5/apple_cursor>, release v2.0.1, GPL-3.0.
- **Inter** by Rasmus Andersson: <https://github.com/rsms/inter>, v4.1, SIL Open Font License 1.1.
- **JetBrains Mono Nerd Font**: <https://github.com/ryanoasis/nerd-fonts>, v3.5.1, SIL Open Font License 1.1.

// Which Linux this is, and how to install packages on it. Fedora uses dnf; Debian, Ubuntu and their
// relatives apt; Arch and its relatives pacman; openSUSE zypper. Package names differ, so every
// list exists once per family.
use crate::sys::{self, R};
use crate::ui;
use std::cell::Cell;

pub const SUPPORTED: &str = "Fedora, Ubuntu, Debian, Arch and openSUSE (and distributions made from them)";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Family {
    Fedora,
    Debian,
    Arch,
    Suse,
}

pub struct Distro {
    pub id: String,
    pub name: String,
    pub logo: String,
    pub family: Option<Family>,
    /// the system comes as an image (Silverblue, Bazzite, SteamOS, Aeon...)
    pub readonly: bool,
    apt_updated: Cell<bool>,
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    let v = v.strip_prefix('"').and_then(|s| s.strip_suffix('"')).or_else(|| v.strip_prefix('\'').and_then(|s| s.strip_suffix('\''))).unwrap_or(v);
    v.replace("\\\"", "\"").replace("\\$", "$").replace("\\\\", "\\")
}

pub fn os_release() -> std::collections::HashMap<String, String> {
    let text = std::fs::read_to_string("/etc/os-release").or_else(|_| std::fs::read_to_string("/usr/lib/os-release")).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once('=')).filter(|(k, _)| !k.trim_start().starts_with('#')).map(|(k, v)| (k.trim().to_string(), unquote(v))).collect()
}

pub fn detect() -> Distro {
    let osr = os_release();
    let id = osr.get("ID").cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| "unknown".into());
    let like = osr.get("ID_LIKE").cloned().unwrap_or_default();
    let name = osr.get("PRETTY_NAME").cloned().filter(|s| !s.is_empty()).unwrap_or_else(|| id.clone());
    let all = format!(" {id} {like} ");
    let family = if all.contains(" fedora ") {
        Some(Family::Fedora)
    } else if all.contains(" debian ") || all.contains(" ubuntu ") {
        Some(Family::Debian)
    } else if all.contains(" arch ") {
        Some(Family::Arch)
    } else if all.contains(" suse ") || all.contains(" opensuse ") || all.contains(" opensuse-") {
        Some(Family::Suse)
    } else {
        None
    };
    let opts = sys::out("findmnt", &["-n", "-o", "OPTIONS", "--target", "/usr"]);
    let readonly = std::path::Path::new("/run/ostree-booted").exists() || id == "steamos" || format!(",{opts},").contains(",ro,");
    Distro { logo: osr.get("LOGO").cloned().unwrap_or_default(), id, name, family, readonly, apt_updated: Cell::new(false) }
}

impl Distro {
    /// The icon name of this distribution's logo, if one of the folders has it.
    pub fn logo_icon(&self, dirs: &[&std::path::Path]) -> Option<String> {
        let mut names = vec![format!("distributor-logo-{}", self.id)];
        if !self.logo.is_empty() {
            names.push(self.logo.clone());
        }
        for name in names {
            for d in dirs {
                if find_named(d, &name, 0) {
                    return Some(name);
                }
            }
        }
        None
    }

    /// On an image-based system: say how to add the packages, which macstyle cannot do.
    pub fn readonly_hint(&self, pkgs: &[String]) {
        ui::warn(&format!("{} is an image-based system: its packages cannot be installed from here.", self.name));
        ui::info("The rest is set up without them. For the missing parts, add the packages yourself, restart,");
        ui::info("and run macstyle install again:");
        let list = pkgs.join(" ");
        if self.id == "steamos" {
            ui::info("  (SteamOS has no lasting way to add packages; a system update removes them)");
        } else if sys::have("rpm-ostree") {
            ui::info(&format!("  rpm-ostree install {list}"));
        } else if sys::have("transactional-update") {
            ui::info(&format!("  sudo transactional-update pkg install {list}"));
        } else {
            ui::info(&format!("  {list}"));
        }
    }

    /// Top-bar menus (libdbusmenu), the Apps Menu extension, Quick Look (sushi) and, on Debian and
    /// Ubuntu, librsvg2-common (without it GNOME there cannot draw the SVG icons).
    pub fn desktop_packages(&self) -> Vec<&'static str> {
        match self.family {
            Some(Family::Fedora) => {
                vec!["libdbusmenu", "libdbusmenu-gtk3", "gnome-shell-extension-apps-menu", "gnome-shell-extension-background-logo", "sushi"]
            }
            Some(Family::Debian) => {
                vec!["libdbusmenu-glib4", "libdbusmenu-gtk3-4", "gnome-shell-extensions", "gnome-menus", "gnome-sushi", "dconf-cli", "librsvg2-common"]
            }
            Some(Family::Arch) => vec!["libdbusmenu-glib", "libdbusmenu-gtk3", "gnome-shell-extensions", "gnome-menus", "sushi", "dconf", "librsvg"],
            Some(Family::Suse) => vec![
                "libdbusmenu-glib4",
                "libdbusmenu-gtk3-4",
                "typelib-1_0-Dbusmenu-0_4",
                "gnome-shell-classic",
                "gnome-menus",
                "typelib-1_0-GMenu-3_0",
                "sushi",
                "dconf",
                "gsettings-backend-dconf",
                "distribution-logos-openSUSE-icons",
            ],
            None => vec![],
        }
    }

    /// KDE Plasma edition: Kvantum (the MacTahoe style for Qt and KDE apps) and gdbus.
    pub fn kde_packages(&self) -> Vec<&'static str> {
        match self.family {
            Some(Family::Fedora) | Some(Family::Arch) => vec!["kvantum", "glib2"],
            Some(Family::Debian) => vec!["qt6-style-kvantum", "libglib2.0-bin"],
            Some(Family::Suse) => vec!["kvantum-qt6", "kvantum-manager", "glib2-tools", "distribution-logos-openSUSE-icons"],
            None => vec![],
        }
    }

    /// To build the WhiteSur shell theme for GNOME versions it does not ship prebuilt for.
    pub fn theme_build_packages(&self) -> Vec<&'static str> {
        match self.family {
            Some(Family::Fedora) | Some(Family::Arch) => vec!["sassc", "glib2-devel", "libxml2"],
            Some(Family::Debian) => vec!["sassc", "libglib2.0-dev-bin", "libxml2-utils"],
            Some(Family::Suse) => vec!["sassc", "glib2-devel", "libxml2-tools"],
            None => vec![],
        }
    }

    /// For the terminal. Some releases lack a few of these; the install downloads them instead.
    pub fn terminal_packages(&self) -> Vec<&'static str> {
        vec!["zsh", "zsh-autosuggestions", "zsh-syntax-highlighting", "fzf", "zoxide", "fastfetch", "lsd"]
    }

    /// Extensions that come from distribution packages, by UUID.
    pub fn package_extensions(&self) -> Vec<&'static str> {
        match self.family {
            Some(Family::Fedora) => vec!["apps-menu@gnome-shell-extensions.gcampax.github.com", "background-logo@fedorahosted.org"],
            Some(_) => vec!["apps-menu@gnome-shell-extensions.gcampax.github.com"],
            None => vec![],
        }
    }

    pub fn installed(&self, pkg: &str) -> bool {
        match self.family {
            Some(Family::Fedora) | Some(Family::Suse) => sys::quiet("rpm", &["-q", pkg]),
            Some(Family::Arch) => sys::quiet("pacman", &["-Q", pkg]),
            Some(Family::Debian) => sys::out("dpkg-query", &["-W", "-f=${Status}", pkg]) == "install ok installed",
            None => false,
        }
    }

    fn apt_update(&self, quiet: bool) {
        if !self.apt_updated.get() {
            if quiet {
                sys::quiet("sudo", &["apt-get", "update", "-qq"]);
            } else {
                sys::shown("sudo", &["apt-get", "update", "-qq"]);
            }
            self.apt_updated.set(true);
        }
    }

    pub fn available(&self, pkg: &str) -> bool {
        match self.family {
            Some(Family::Fedora) => sys::quiet("dnf", &["-q", "list", "--available", pkg]) || sys::quiet("rpm", &["-q", pkg]),
            Some(Family::Arch) => sys::quiet("pacman", &["-Si", pkg]),
            Some(Family::Suse) => sys::quiet("zypper", &["-n", "-q", "search", "--match-exact", "--type", "package", pkg]),
            Some(Family::Debian) => {
                self.apt_update(true);
                let policy = sys::capture("apt-cache", &["policy", pkg]).1;
                policy.lines().any(|l| l.trim_start().strip_prefix("Candidate: ").map(|c| c.starts_with(|ch: char| ch.is_ascii_digit())).unwrap_or(false))
            }
            None => false,
        }
    }

    pub fn install(&self, pkgs: &[String]) -> R<()> {
        let mut args: Vec<String> = Vec::new();
        let ok = match self.family {
            Some(Family::Fedora) => {
                args.extend(["dnf", "install", "-y"].map(String::from));
                args.extend(pkgs.iter().cloned());
                sys::shown("sudo", &args)
            }
            Some(Family::Arch) => {
                // (no -Sy: a refresh without a full upgrade can break an Arch system)
                args.extend(["pacman", "-S", "--needed", "--noconfirm"].map(String::from));
                args.extend(pkgs.iter().cloned());
                if !sys::shown("sudo", &args) {
                    return Err("pacman could not install the packages. If it says a file was not found (404), your package list is old: run  sudo pacman -Syu  and then macstyle install again.".into());
                }
                true
            }
            Some(Family::Suse) => {
                args.extend(["zypper", "--non-interactive", "install", "--no-recommends"].map(String::from));
                args.extend(pkgs.iter().cloned());
                sys::shown("sudo", &args)
            }
            Some(Family::Debian) => {
                self.apt_update(false);
                args.extend(["DEBIAN_FRONTEND=noninteractive", "apt-get", "install", "-y", "--no-install-recommends"].map(String::from));
                args.extend(pkgs.iter().cloned());
                sys::shown("sudo", &args)
            }
            None => false,
        };
        if ok { Ok(()) } else { Err(format!("the package manager could not install: {}", pkgs.join(" "))) }
    }
}

fn find_named(dir: &std::path::Path, stem: &str, depth: usize) -> bool {
    if depth > 8 {
        return false;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with(&format!("{stem}.")) {
            return true;
        }
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) && find_named(&e.path(), stem, depth + 1) {
            return true;
        }
    }
    false
}

/// Ask for the sudo password now (once), so the steps after it need no questions.
pub fn sudo_ready() -> bool {
    sys::shown("sudo", &["-v"])
}

# shellcheck shell=bash disable=SC2034
# Which Linux this is, and how to install packages on it. Sourced by install.sh and uninstall.sh.
#
# Fedora uses dnf; Debian, Ubuntu and their relatives use apt; Arch and its relatives pacman;
# openSUSE zypper. Package names differ, so every list below exists once per family.

DISTRO_ID="" DISTRO_NAME="" DISTRO_FAMILY="" DISTRO_VERSION="" DISTRO_LOGO=""
DISTRO_READONLY=0   # 1: the system comes as an image (Silverblue, Bazzite, SteamOS, Aeon...)
SUPPORTED_DISTROS="Fedora, Ubuntu, Debian, Arch and openSUSE (and distributions made from them)"

detect_distro() {
    # In a subshell: the file sets NAME, VERSION and more, and NAME is macstyle's own (common.sh)
    local osr=()
    # shellcheck source=/dev/null
    mapfile -t osr < <(. /etc/os-release 2>/dev/null
        printf '%s\n' "${ID:-unknown}" "${ID_LIKE:-}" "${PRETTY_NAME:-${ID:-unknown}}" "${VERSION_ID:-}" "${LOGO:-}")
    DISTRO_ID="${osr[0]:-unknown}"
    DISTRO_NAME="${osr[2]:-$DISTRO_ID}"
    DISTRO_VERSION="${osr[3]:-}"
    DISTRO_LOGO="${osr[4]:-}"
    case " $DISTRO_ID ${osr[1]:-} " in
        *" fedora "*) DISTRO_FAMILY=fedora ;;
        *" debian "* | *" ubuntu "*) DISTRO_FAMILY=debian ;;
        *" arch "*) DISTRO_FAMILY=arch ;;
        *" suse "* | *" opensuse "* | *" opensuse-"*) DISTRO_FAMILY=suse ;;
        *) DISTRO_FAMILY="" ;;
    esac
    # Image-based systems: /usr is read-only, and packages are added in another way
    DISTRO_READONLY=0
    if [[ -e /run/ostree-booted || "$DISTRO_ID" = steamos ]] ||
        [[ ",$(findmnt -n -o OPTIONS --target /usr 2>/dev/null || true)," == *,ro,* ]]; then
        DISTRO_READONLY=1
    fi
}

# The icon name of this distribution's logo, if one of the FOLDERs has it: the usual name, or the one
# os-release gives (openSUSE: distributor-logo-Tumbleweed). Prints nothing if there is none.
distro_logo() {
    local name
    for name in "distributor-logo-$DISTRO_ID" ${DISTRO_LOGO:+"$DISTRO_LOGO"}; do
        if [[ -n "$(find "$@" -name "$name.*" -print -quit 2>/dev/null)" ]]; then
            echo "$name"
            return 0
        fi
    done
}

# On an image-based system: say how to add the packages (the arguments), which install.sh cannot do.
readonly_hint() {
    warn "$DISTRO_NAME is an image-based system: its packages cannot be installed from here."
    info "The rest is set up without them. For the missing parts, add the packages yourself, restart,"
    info "and run ./install.sh again:"
    if [[ "$DISTRO_ID" = steamos ]]; then
        info "  (SteamOS has no lasting way to add packages; a system update removes them)"
    elif command -v rpm-ostree >/dev/null; then
        info "  rpm-ostree install $*"
    elif command -v transactional-update >/dev/null; then
        info "  sudo transactional-update pkg install $*"
    else
        info "  $*"
    fi
}

# Packages for the desktop: top-bar menus (libdbusmenu), the Apps Menu extension, and Quick Look
# (sushi: press Space on a file in Files). librsvg2-common: without it GNOME on Debian and Ubuntu
# cannot draw SVG icons, and the MacTahoe icons are SVG (Fedora always has what it needs).
desktop_packages() {
    case "$DISTRO_FAMILY" in
        fedora) echo libdbusmenu libdbusmenu-gtk3 gnome-shell-extension-apps-menu gnome-shell-extension-background-logo sushi ;;
        debian) echo libdbusmenu-glib4 libdbusmenu-gtk3-4 gnome-shell-extensions gnome-menus gnome-sushi dconf-cli librsvg2-common ;;
        arch) echo libdbusmenu-glib libdbusmenu-gtk3 gnome-shell-extensions gnome-menus sushi dconf librsvg ;;
        suse) echo libdbusmenu-glib4 libdbusmenu-gtk3-4 typelib-1_0-Dbusmenu-0_4 gnome-shell-classic gnome-menus typelib-1_0-GMenu-3_0 sushi dconf gsettings-backend-dconf distribution-logos-openSUSE-icons ;;
    esac
}

# KDE Plasma edition: Kvantum (the MacTahoe style for Qt and KDE apps) and gdbus (to talk to Plasma).
kde_packages() {
    case "$DISTRO_FAMILY" in
        fedora) echo kvantum glib2 ;;
        debian) echo qt6-style-kvantum libglib2.0-bin ;;
        arch) echo kvantum glib2 ;;
        suse) echo kvantum-qt6 kvantum-manager glib2-tools distribution-logos-openSUSE-icons ;;
    esac
}

# To build the WhiteSur shell theme for GNOME versions it does not ship prebuilt for.
theme_build_packages() {
    case "$DISTRO_FAMILY" in
        fedora) echo sassc glib2-devel libxml2 ;;
        debian) echo sassc libglib2.0-dev-bin libxml2-utils ;;
        arch) echo sassc glib2-devel libxml2 ;;
        suse) echo sassc glib2-devel libxml2-tools ;;
    esac
}

# For the terminal. Some releases lack a few of these (fastfetch and lsd on Debian 12 and Ubuntu
# 24.04, the zsh plugins on openSUSE); install.sh then downloads them from their projects instead.
terminal_packages() {
    echo zsh zsh-autosuggestions zsh-syntax-highlighting fzf zoxide fastfetch lsd
}

# Extensions that come from distribution packages, by UUID.
package_extensions() {
    case "$DISTRO_FAMILY" in
        fedora) echo apps-menu@gnome-shell-extensions.gcampax.github.com background-logo@fedorahosted.org ;;
        debian | arch | suse) echo apps-menu@gnome-shell-extensions.gcampax.github.com ;;
    esac
}

pkg_installed() {
    case "$DISTRO_FAMILY" in
        fedora | suse) rpm -q "$1" >/dev/null 2>&1 ;;
        arch) pacman -Q "$1" >/dev/null 2>&1 ;;
        debian) [[ "$(dpkg-query -W -f='${Status}' "$1" 2>/dev/null)" == "install ok installed" ]] ;;
    esac
}

APT_UPDATED=0
pkg_available() {
    case "$DISTRO_FAMILY" in
        fedora) dnf -q list --available "$1" >/dev/null 2>&1 || rpm -q "$1" >/dev/null 2>&1 ;;
        arch) pacman -Si "$1" >/dev/null 2>&1 ;;
        suse) zypper -n -q search --match-exact --type package "$1" >/dev/null 2>&1 ;;
        debian)
            if [[ $APT_UPDATED = 0 ]]; then
                sudo apt-get update -qq >/dev/null 2>&1 || true
                APT_UPDATED=1
            fi
            # (capture first: with pipefail, grep -q closing the pipe early would fail the check)
            local policy; policy="$(apt-cache policy "$1" 2>/dev/null || true)"
            [[ "$policy" =~ Candidate:\ [0-9] ]]
            ;;
    esac
}

pkg_install() {
    case "$DISTRO_FAMILY" in
        fedora) sudo dnf install -y "$@" ;;
        arch)
            # (no -Sy: a refresh without a full upgrade can break an Arch system)
            sudo pacman -S --needed --noconfirm "$@" ||
                die "pacman could not install the packages. If it says a file was not found (404), your package list is old: run  sudo pacman -Syu  and then ./install.sh again."
            ;;
        suse) sudo zypper --non-interactive install --no-recommends "$@" ;;
        debian)
            if [[ $APT_UPDATED = 0 ]]; then
                sudo apt-get update -qq
                APT_UPDATED=1
            fi
            sudo DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends "$@"
            ;;
    esac
}

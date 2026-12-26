#!/usr/bin/env bash
# CI, KDE Plasma edition: in a Fedora, Ubuntu, Debian, Arch or openSUSE container, install Plasma, start KWin
# (headless) and Plasma, then run tests/kde-session.sh as a normal user: install macstyle, check
# the theme, the panels and Konsole, switch to dark, uninstall, check every file is as before.
#
#   tests/ci-kde.sh            (in the container, from the repository root)
set -Eeuo pipefail
REPO="$(cd -- "$(dirname -- "$0")/.." && pwd)"
OUT="$REPO/tests/out"
mkdir -p "$OUT"
# shellcheck source=/dev/null
. /etc/os-release
echo "== $PRETTY_NAME (KDE Plasma)"

case " $ID ${ID_LIKE:-} " in
    *" fedora "*)
        dnf install -y -q plasma-workspace plasma-desktop kwin konsole dbus-daemon glib2 python3 curl tar git sudo \
            mesa-dri-drivers xorg-x11-server-Xwayland libcap which findutils procps-ng >/dev/null
        ;;
    *" debian "* | *" ubuntu "*)
        export DEBIAN_FRONTEND=noninteractive
        pkgs=(plasma-workspace plasma-desktop kwin-wayland konsole dbus dbus-user-session libglib2.0-bin python3 curl
              tar git sudo ca-certificates libgl1-mesa-dri libegl-mesa0 xwayland libcap2-bin procps passwd xz-utils)
        apt-get update -qq
        apt-get install -y -qq --no-install-recommends "${pkgs[@]}" >/dev/null ||
            { apt-get update -qq && apt-get install -y -qq --no-install-recommends --fix-missing "${pkgs[@]}" >/dev/null; }
        ;;
    *" arch "*)
        pacman -Syu --noconfirm --needed plasma-workspace plasma-desktop kwin konsole dbus glib2 python curl tar git sudo mesa \
            xorg-xwayland libcap which findutils gawk procps-ng xz >/dev/null
        ;;
    *" suse "*)
        zypper -n -q install --force-resolution --no-recommends plasma6-workspace plasma6-desktop kwin6 konsole dbus-1 dbus-1-daemon glib2-tools \
            python3 curl tar gzip git-core sudo Mesa-dri xwayland libcap-progs which findutils gawk procps xz shadow \
            util-linux ca-certificates-mozilla >/dev/null
        ;;
esac
# KWin asks for real-time priority through a file capability, which a container may not grant
kwin="$(command -v kwin_wayland)"
if [[ "$(getcap "$kwin" 2>/dev/null || true)" == *cap_* ]]; then setcap -r "$kwin"; fi
dpkg-query -W -f='plasma-workspace ${Version}\n' plasma-workspace 2>/dev/null ||
    rpm -q plasma-workspace 2>/dev/null || rpm -q plasma6-workspace 2>/dev/null || pacman -Q plasma-workspace

id tester >/dev/null 2>&1 || useradd -m -U -s /bin/bash tester
mkdir -p /tmp/.X11-unix && chmod 1777 /tmp/.X11-unix
# the user's runtime folder, by its own number (Ubuntu's image already has a user 1000)
uid="$(id -u tester)"
mkdir -p "/run/user/$uid" && chown tester:tester "/run/user/$uid" && chmod 700 "/run/user/$uid"
dbus-uuidgen --ensure
mkdir -p /run/dbus
[ -S /run/dbus/system_bus_socket ] || dbus-daemon --system --fork
# (verifypw: openSUSE also has a rule for everybody that asks for root's password, which sudo -v would follow)
printf 'tester ALL=(ALL) NOPASSWD: ALL\nDefaults:tester verifypw=any\n' > /etc/sudoers.d/tester
cp -a "$REPO" /home/tester/macstyle
chown -R tester:tester /home/tester/macstyle

status=0
su - tester -c 'dbus-run-session -- bash ~/macstyle/tests/kde-session.sh' || status=$?
cp /tmp/kwin.log /tmp/plasma.log "$OUT/" 2>/dev/null || true
cp -R /home/tester/.local/state/macstyle-uninstalled-*/install-*.log "$OUT/" 2>/dev/null || true
exit $status

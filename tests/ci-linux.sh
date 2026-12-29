#!/usr/bin/env bash
# CI: install macstyle in a Fedora, Ubuntu, Debian, Arch or openSUSE container, check every result, start GNOME
# Shell headless to see that each extension loads, take a screenshot, then uninstall and check that
# the settings are back. Runs as root in the container; the install itself runs as a normal user.
#
#   tests/ci-linux.sh            (in the container, from the repository root)
set -Eeuo pipefail
REPO="$(cd -- "$(dirname -- "$0")/.." && pwd)"
OUT="$REPO/tests/out"
mkdir -p "$OUT"
# shellcheck source=/dev/null
. /etc/os-release
echo "== $PRETTY_NAME"

# 1. GNOME Shell, a session bus, software rendering, and a normal user with sudo
case " $ID ${ID_LIKE:-} " in
    *" fedora "*)
        dnf install -y -q gnome-shell dconf dbus-daemon python3 curl tar git sudo \
            mesa-dri-drivers ptyxis firefox glib2 which findutils procps-ng xorg-x11-server-Xwayland python3-dbusmock >/dev/null
        ;;
    *" debian "* | *" ubuntu "*)
        export DEBIAN_FRONTEND=noninteractive
        pkgs=(gnome-shell dconf-cli dbus dbus-user-session python3 curl tar git sudo ca-certificates libgl1-mesa-dri
              libglib2.0-bin xz-utils gnome-terminal procps passwd xwayland python3-dbusmock)
        # a mirror can replace a package between update and install: refresh and try once more
        apt-get update -qq
        apt-get install -y -qq --no-install-recommends "${pkgs[@]}" >/dev/null ||
            { apt-get update -qq && apt-get install -y -qq --no-install-recommends --fix-missing "${pkgs[@]}" >/dev/null; }
        ;;
    *" arch "*)
        pacman -Syu --noconfirm --needed gnome-shell dconf dbus python curl tar git sudo mesa ptyxis firefox glib2 which \
            findutils gawk procps-ng xorg-xwayland python-dbusmock xz >/dev/null
        ;;
    *" suse "*)
        zypper -n -q install --force-resolution --no-recommends gnome-shell dconf gsettings-backend-dconf dbus-1 dbus-1-daemon python3 curl tar gzip git-core sudo Mesa-dri \
            ptyxis MozillaFirefox glib2-tools which findutils gawk procps xwayland python3-python-dbusmock xz shadow \
            util-linux ca-certificates-mozilla >/dev/null
        ;;
esac
id tester >/dev/null 2>&1 || useradd -m -U -s /bin/bash tester
# what a real login provides: X11's socket folder (for XWayland) and the user's runtime folder
mkdir -p /tmp/.X11-unix && chmod 1777 /tmp/.X11-unix
mkdir -p /run/user/1000 && chown tester:tester /run/user/1000 && chmod 700 /run/user/1000
# ...and the system message bus, which GNOME Shell asks about the login session at start
dbus-uuidgen --ensure
mkdir -p /run/dbus
[ -S /run/dbus/system_bus_socket ] || dbus-daemon --system --fork
# ...and the login manager on it. A container does not boot systemd, so a stand-in answers GNOME
# Shell's questions, as in GNOME's own tests (python-dbusmock's logind template).
# (Debian's and Ubuntu 24.04's python-dbusmock has a bug in this template: use the current release)
dbusmock_py=python3
if [ -f /etc/debian_version ]; then
    apt-get install -y -qq --no-install-recommends python3-venv python3-dbus >/dev/null
    python3 -m venv --system-site-packages /opt/dbusmock && /opt/dbusmock/bin/pip install -q python-dbusmock && dbusmock_py=/opt/dbusmock/bin/python
fi
$dbusmock_py -m dbusmock --system --template logind >/tmp/logind-mock.log 2>&1 &
for _ in $(seq 1 20); do
    gdbus introspect --system --dest org.freedesktop.login1 --object-path /org/freedesktop/login1 >/dev/null 2>&1 && break
    sleep 0.5
done
# the test user and its session, as logind would know them
mock() { gdbus call --system --dest org.freedesktop.login1 --object-path /org/freedesktop/login1 --method "org.freedesktop.DBus.Mock.$1" "${@:2}" >/dev/null; }
mock AddSeat seat0 || true
mock AddUser 1000 tester true || true
mock AddSession c1 seat0 1000 tester true || true
# (verifypw: openSUSE also has a rule for everybody that asks for root's password, which sudo -v would follow)
printf 'tester ALL=(ALL) NOPASSWD: ALL\nDefaults:tester verifypw=any\n' > /etc/sudoers.d/tester
cp -a "$REPO" /home/tester/macstyle
chown -R tester:tester /home/tester/macstyle
gnome-shell --version

# 2. as the user, in one session bus: install, verify, headless shell, uninstall, verify
cat > /home/tester/run.sh <<'EOF'
set -Eeuo pipefail
cd ~/macstyle
export XDG_CURRENT_DESKTOP=GNOME XDG_SESSION_TYPE=wayland XDG_MENU_PREFIX=gnome-   # as gnome-session sets them
gsettings set org.gnome.desktop.interface color-scheme default
gsettings set org.gnome.shell welcome-dialog-last-shown-version '999'   # no welcome tour in the screenshots
dconf dump / > /tmp/before.ini
./install.sh --yes
python3 tests/verify.py installed /tmp/before.ini
ext_status=0   # go on after a failed check: the uninstall must be checked too
# The extras switch off and on: off puts back exactly what was there
"$HOME/.local/bin/macstyle" config shortcuts off >/dev/null
python3 tests/verify.py shortcuts-off /tmp/before.ini || ext_status=$?
"$HOME/.local/bin/macstyle" config shortcuts on >/dev/null
"$HOME/.local/bin/macstyle" config night-shift on >/dev/null
"$HOME/.local/bin/macstyle" config dynamic-wallpaper on >/dev/null
python3 tests/verify.py dynamic || ext_status=$?
"$HOME/.local/bin/macstyle" config dynamic-wallpaper off >/dev/null
python3 tests/zsh-check.py || ext_status=$?
# Downloads unpinned; the terminal, which is installed on every image, so that the dock has an icon
app=org.gnome.Terminal.desktop
[ -f /usr/share/applications/org.gnome.Ptyxis.desktop ] && app=org.gnome.Ptyxis.desktop
[ -f "/usr/share/applications/$app" ] || { echo "FAIL  no terminal to pin"; ext_status=1; }
gsettings set org.gnome.shell favorite-apps "['$app']"
./install.sh --yes --frosted-icons   # a second run, now with the frosted icons
python3 tests/verify.py frosted light
pins="$(gsettings get org.gnome.shell favorite-apps)"
if [ "$pins" = "['$app']" ]; then echo "PASS  a second run keeps the pinned apps"
else echo "FAIL  a second run changed the pinned apps: $pins"; ext_status=1; fi

# GNOME Shell, headless, with every enabled extension: each must load (state ACTIVE)
gnome-shell --headless --unsafe-mode --virtual-monitor 1440x900 > /tmp/shell.log 2>&1 &
shell=$!
for _ in $(seq 1 60); do gdbus introspect --session --dest org.gnome.Shell --object-path /org/gnome/Shell >/dev/null 2>&1 && break; sleep 1; done
sleep 15
python3 tests/verify.py extensions || ext_status=$?
# the desktop as after a login: overview closed, banners gone; then light and dark
shell_eval() { gdbus call --session --dest org.gnome.Shell --object-path /org/gnome/Shell --method org.gnome.Shell.Eval "$1" >/dev/null 2>&1 || true; }
shell_eval 'Main.overview.hide(); Main.messageTray._notificationQueue?.slice().forEach(n => n.destroy()); Main.messageTray._bannerBin?.hide();'
sleep 3
python3 tests/verify.py shell light || ext_status=$?
gdbus call --session --dest org.gnome.Shell.Screenshot --object-path /org/gnome/Shell/Screenshot \
    --method org.gnome.Shell.Screenshot.Screenshot false false /tmp/desktop-light.png >/dev/null || true
gsettings set org.gnome.desktop.interface color-scheme prefer-dark
# what macstyle-darkswitch does at a real login (no systemd user session in the container)
"$HOME/.local/bin/macstyle" darkswitch >/dev/null 2>&1 &
switch=$!
sleep 10   # Dash2Dock Lite can take some seconds to show its icons again
python3 tests/verify.py frosted dark || ext_status=$?
python3 tests/verify.py shell dark || ext_status=$?
kill "$switch" 2>/dev/null || true
gdbus call --session --dest org.gnome.Shell.Screenshot --object-path /org/gnome/Shell/Screenshot \
    --method org.gnome.Shell.Screenshot.Screenshot false false /tmp/desktop-dark.png >/dev/null || true
python3 tests/verify.py screenshots /tmp/desktop-light.png /tmp/desktop-dark.png || ext_status=$?
gsettings set org.gnome.desktop.interface color-scheme default
kill "$shell" 2>/dev/null || true
wait "$shell" 2>/dev/null || true

./uninstall.sh --yes
python3 tests/verify.py uninstalled /tmp/before.ini
exit "$ext_status"
EOF
chown tester:tester /home/tester/run.sh
status=0
# The runtime folder comes before the session bus, as at a real login: the bus starts dconf-service,
# which tells running programs through a file in it that a setting changed. With another folder,
# GNOME Shell would go on with the old values (and the dark screenshot would be a light one).
# shellcheck disable=SC2016  # the user's shell fills these in, not this one
su - tester -c 'export XDG_RUNTIME_DIR="/run/user/$(id -u)"
    [ -w "$XDG_RUNTIME_DIR" ] || { export XDG_RUNTIME_DIR=/tmp/rt-tester; mkdir -p -m 700 "$XDG_RUNTIME_DIR"; }
    exec dbus-run-session -- bash ~/run.sh' || status=$?
cp /tmp/shell.log /tmp/desktop-*.png "$OUT/" 2>/dev/null || true
cp -R /home/tester/.local/state/macstyle-uninstalled-*/install-*.log "$OUT/" 2>/dev/null || true
exit $status

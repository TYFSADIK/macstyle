"""CI checks for tests/ci-linux.sh. Each prints PASS or FAIL lines; the exit code is the number of
failures.

    verify.py installed BEFORE.INI     after install.sh: extensions, settings, files
    verify.py frosted light|dark       after install.sh --frosted-icons: the icons of that mode
    verify.py extensions               with GNOME Shell running: every enabled extension loaded
    verify.py shell light|dark         with GNOME Shell running: it uses the icons of that mode,
                                       and the dock shows them
    verify.py screenshots LIGHT DARK   the two pictures are not the same
    verify.py uninstalled BEFORE.INI   after uninstall.sh: the settings are back as they were
"""
import ast
import configparser
import json
import os
import subprocess
import sys

HOME = os.path.expanduser("~")
STATE = os.path.join(HOME, ".local/state/macstyle")
EXT = os.path.join(HOME, ".local/share/gnome-shell/extensions")
failures = 0


def check(name, ok, detail=""):
    global failures
    print(f"{'PASS' if ok else 'FAIL'}  {name}" + (f": {detail}" if detail else ""))
    failures += 0 if ok else 1


def run(*cmd):
    return subprocess.run(cmd, capture_output=True, text=True).stdout.strip()


def gget(schema, key):
    return run("gsettings", "get", schema, key)


def gnome_major():
    return run("gnome-shell", "--version").split()[-1].split(".")[0]


def installed():
    major = gnome_major()
    uuids = [u for u in open(os.path.join(STATE, "extensions.list")).read().split() if u]
    check("extensions chosen", len(uuids) >= 8, f"{len(uuids)} for GNOME {major}: {' '.join(uuids)}")
    wrong = []
    for u in uuids:
        meta = json.load(open(os.path.join(EXT, u, "metadata.json")))
        if major not in [str(v).split(".")[0] for v in meta.get("shell-version", [])]:
            wrong.append(u)
    check("every extension declares this GNOME version", not wrong, ", ".join(wrong) or f"GNOME {major}")
    ding = os.path.join(EXT, "ding@rastersoft.com", "app", "ding.js")
    if "ding@rastersoft.com" in uuids:
        check("desktop icons can start (ding.js executable)", os.access(ding, os.X_OK))
    docks = [u for u in uuids if u.startswith(("dash2dock", "dash-to-dock"))]
    check("one dock", len(docks) == 1, " ".join(docks))
    enabled = gget("org.gnome.shell", "enabled-extensions")
    missing = [u for u in uuids if u not in enabled]
    check("extensions switched on", not missing, ", ".join(missing) or "all")
    check("Ubuntu Dock switched off", "ubuntu-dock@ubuntu.com" not in enabled or "ubuntu-dock" in gget("org.gnome.shell", "disabled-extensions"))
    check("GTK theme", gget("org.gnome.desktop.interface", "gtk-theme") == "'WhiteSur-Light-soft'", gget("org.gnome.desktop.interface", "gtk-theme"))
    for t in ("WhiteSur-Light", "WhiteSur-Dark", "WhiteSur-Light-soft"):
        check(f"theme {t}", os.path.isfile(os.path.join(HOME, ".themes", t, "index.theme")))
    shell_css = os.path.join(HOME, ".themes", "WhiteSur-Light", "gnome-shell", "gnome-shell.css")
    check("top-bar theme", os.path.isfile(shell_css))
    icons = gget("org.gnome.desktop.interface", "icon-theme")
    check("icon theme (not frosted unless asked for)", icons == "'MacTahoe-light'", icons)
    check("icons", os.path.isfile(os.path.join(HOME, ".local/share/icons/MacTahoe-light/index.theme")))
    check("window buttons on the left", gget("org.gnome.desktop.wm.preferences", "button-layout").startswith("'close,minimize,maximize:"))
    uri = gget("org.gnome.desktop.background", "picture-uri")
    dark = gget("org.gnome.desktop.background", "picture-uri-dark")
    check("day and night wallpaper", uri.endswith("-l.jpg'") and dark.endswith("-d.jpg'"), f"{uri} / {dark}")
    zshrc = open(os.path.join(HOME, ".zshrc")).read() if os.path.exists(os.path.join(HOME, ".zshrc")) else ""
    check("zsh prompt block", "# >>> macstyle terminal" in zshrc)
    for tool in ("zsh", "fastfetch", "lsd", "fzf", "zoxide"):
        found = run("bash", "-lc", f"command -v {tool} || ls ~/.local/bin/{tool} 2>/dev/null")
        check(f"terminal tool {tool}", bool(found), found)
    ptyxis = gget("org.gnome.Ptyxis", "default-profile-uuid") if run("bash", "-c", "command -v ptyxis") else ""
    gterm = os.path.exists(os.path.join(STATE, "gnome-terminal-profile"))
    check("terminal app styled", bool(ptyxis.strip("'")) or gterm, "Ptyxis" if ptyxis.strip("'") else "GNOME Terminal" if gterm else "none")
    if gterm:
        uuid = open(os.path.join(STATE, "gnome-terminal-profile")).read().strip()
        pal = run("dconf", "read", f"/org/gnome/terminal/legacy/profiles:/:{uuid}/palette")
        check("GNOME Terminal palette", pal.count("#") == 16, pal[:60])
    extras()


def extras():
    """What macstyle 2.1 adds: the program itself, the Mac shortcuts, the touchpad, the other extras."""
    prog = os.path.join(HOME, ".local/bin/macstyle")
    version = run(prog, "version")
    check("the macstyle program in ~/.local/bin", version.startswith("macstyle "), version)
    close = gget("org.gnome.desktop.wm.keybindings", "close")
    check("Mac shortcut: Super+Q closes", "<Super>q" in close, close)
    overview = gget("org.gnome.shell.keybindings", "toggle-overview")
    check("Mac shortcut: Super+Space searches", "<Super>space" in overview, overview)
    custom = run("dconf", "read", "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings")
    check("Activity Monitor shortcut", "macstyle-activity-monitor" in custom, custom[:80])
    check("touchpad: tap to click", gget("org.gnome.desktop.peripherals.touchpad", "tap-to-click") == "true")
    check("quiet: no event sounds", gget("org.gnome.desktop.sound", "event-sounds") == "false")
    check("new windows in the middle", gget("org.gnome.mutter", "center-new-windows") == "true")
    check("Activity Monitor launcher", os.path.isfile(os.path.join(HOME, ".local/share/applications/macstyle-activity-monitor.desktop")))
    snap = run(prog, "top", "--once")
    check("Activity Monitor (macstyle top) reads the system", snap.startswith("CPU ") and "PID" in snap, snap.splitlines()[0] if snap else "")
    dark = run(prog, "dark")
    check("macstyle dark knows the sun's times", "sunrise" in dark and "sunset" in dark, dark)
    cfg = json.load(open(os.path.join(STATE, "config.json")))
    check("choices kept in config.json", cfg.get("shortcuts") is True and cfg.get("auto-update") is True, str(cfg)[:80])
    doc = subprocess.run([prog, "doctor"], capture_output=True, text=True)
    check("macstyle doctor finds nothing wrong", doc.returncode == 0 and "Everything is in order" in doc.stdout, (doc.stdout + doc.stderr)[-300:].replace("\n", " | "))


def shortcuts_off(before_path):
    """After macstyle config shortcuts off: GNOME's own shortcuts as they were before the install."""
    before = flat(before_path)
    keys = ("/org/gnome/desktop/wm/keybindings/close", "/org/gnome/shell/keybindings/toggle-overview",
            "/org/gnome/desktop/wm/keybindings/switch-input-source",
            "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings")
    wrong = []
    for k in keys:
        now = run("dconf", "read", k)
        if now != before.get(k, ""):
            wrong.append(f"{k}: {before.get(k)} -> {now}")
    check("shortcuts off: GNOME's own back", not wrong, "; ".join(wrong) or "as before")


def dynamic():
    uri = gget("org.gnome.desktop.background", "picture-uri")
    path = uri.strip("'").replace("file://", "")
    ok = uri.endswith("macstyle-dynamic.xml'") and os.path.isfile(path) and "<transition" in open(path).read()
    check("dynamic wallpaper: a slideshow of the day", ok, uri)
    night = gget("org.gnome.settings-daemon.plugins.color", "night-light-enabled")
    check("Night Shift on", night == "true", night)


def frosted(mode):
    want = {"light": "MacTahoe-Frosted-Light", "dark": "MacTahoe-Frosted-Dark"}[mode]
    icons = gget("org.gnome.desktop.interface", "icon-theme")
    check(f"frosted icons, {mode}", icons == f"'{want}'", icons)
    theme = os.path.join(HOME, ".local/share/icons", want)
    apps = os.path.join(theme, "apps", "scalable")
    count = len(os.listdir(apps)) if os.path.isdir(apps) else 0
    check(f"icon theme {want}", os.path.isfile(os.path.join(theme, "index.theme")) and count > 500, f"{count} app icons")


def shell_state(uuid):
    """One extension's state, straight from GNOME Shell over D-Bus (the gnome-extensions tool is a
    separate package on Debian and Ubuntu). One extension per call, so the reply has one state and
    nothing in a description can confuse the parsing. 1 active, 2 inactive, 3 error, 4 out of date,
    6 initialized (loaded, not enabled in this session mode); None: GNOME Shell does not know it."""
    import re
    # GNOME Shell has served this on its own name since 3.x (org.gnome.Shell.Extensions as a bus
    # name exists only from GNOME 49)
    out = run("gdbus", "call", "--session", "--dest", "org.gnome.Shell", "--object-path",
              "/org/gnome/Shell", "--method", "org.gnome.Shell.Extensions.GetExtensionInfo", uuid)
    m = re.search(r"'state': <([0-9.]+)>", out)
    return int(float(m.group(1))) if m else None


NAMES = {1: "ACTIVE", 2: "INACTIVE", 3: "ERROR", 4: "OUT OF DATE", 6: "INITIALIZED"}


def extensions():
    enabled = [u for u in gget("org.gnome.shell", "enabled-extensions").strip("[]").replace("'", "").split(", ") if u]
    states = {u: shell_state(u) for u in enabled}
    running = [u for u in enabled if states[u] is not None]
    check("GNOME Shell sees the extensions", len(running) >= 8, f"{len(running)} of {len(enabled)} enabled")
    check("the Apps menu is there", states.get("apps-menu@gnome-shell-extensions.gcampax.github.com") == 1)
    bad = []
    for u in enabled:
        state = states.get(u)
        if state == 1:
            continue
        # an extension made only for the lock screen waits, loaded, until the screen locks
        meta_path = os.path.join(EXT, u, "metadata.json")
        modes = json.load(open(meta_path)).get("session-modes", ["user"]) if os.path.exists(meta_path) else ["user"]
        if "user" not in modes and state == 6:
            continue
        if state is None and not os.path.exists(meta_path) and not os.path.exists(f"/usr/share/gnome-shell/extensions/{u}"):
            continue   # enabled in settings but not installed (switched on by the system, not by macstyle)
        bad.append(f"{u} ({NAMES.get(state, state)})")
    check("every extension loaded", running and not bad, ", ".join(bad) or f"all {len(running)} ACTIVE")
    system_menu()


def shell_eval(js):
    """Run JavaScript in GNOME Shell (started with --unsafe-mode); its JSON result, or None."""
    out = run("gdbus", "call", "--session", "--dest", "org.gnome.Shell", "--object-path",
              "/org/gnome/Shell", "--method", "org.gnome.Shell.Eval", js)
    if not out.startswith("(true, "):
        print("      Eval:", out[:300])
        return None
    # ('true', 'TEXT') as GVariant text, TEXT being the JSON that Eval makes of the result
    return json.loads(ast.literal_eval(out[len("(true, "):-1]))


MENU = ("About This System", "System Settings", "Software", "Force Quit", "Sleep", "Restart", "Shut Down",
        "Lock Screen", "Log Out")


def system_menu():
    """One system menu in the top bar: AppMenu's from GNOME 45 on, macstyle's own before that."""
    roles = ("macstyle-system-menu", "appmenu@ChathurangaBW.github.io-0")
    want = roles[0] if int(gnome_major()) < 45 else roles[1]
    found = shell_eval("""(() => {
        const texts = (actor, out) => {
            if (typeof actor.text === 'string' && actor.text) out.push(actor.text);
            actor.get_children().forEach(c => texts(c, out));
            return out;
        };
        const found = {};
        for (const role of %s) {
            const button = Main.panel.statusArea[role];
            if (!button) continue;
            button.menu.open(false);   // AppMenu makes the entries of a menu when it opens
            found[role] = [...new Set(texts(button.menu.actor, []))];
            button.menu.close(false);
        }
        return found;
    })()""" % json.dumps(roles)) or {}
    check("one system menu", list(found) == [want], ", ".join(found) or "none")
    labels = found.get(want, [])
    missing = [m for m in MENU if not any(text.startswith(m) for text in labels)]
    check("system menu entries", not missing, f"missing: {', '.join(missing)}" if missing else ", ".join(labels))


def shell(mode):
    """What the running GNOME Shell uses, not what the settings say."""
    want = {"light": "MacTahoe-Frosted-Light", "dark": "MacTahoe-Frosted-Dark"}[mode]
    theme = shell_eval("imports.gi.St.Settings.get().gtk_icon_theme")
    check(f"GNOME Shell shows the {mode} icons", theme == want, str(theme))
    # (GNOME 50 and newer draw icons with glycin, which brings its own SVG support)
    svg = shell_eval("imports.gi.GdkPixbuf.Pixbuf.get_formats().some(f => f.get_name() === 'svg')")
    check("SVG icons can be drawn", svg is True or int(gnome_major()) >= 50, f"gdk-pixbuf: {svg}")
    dock_icons()


def dock_icons():
    """Dash2Dock Lite draws its icons itself: how many of them are to be seen? For some
    seconds after a change of icon theme it can have only the app grid; then the rest comes back."""
    if not os.path.isdir(os.path.join(EXT, "dash2dock-lite@icedman.github.com")):
        return
    count = shell_eval("""(() => {
        // named in version 92 (GNOME 46 and newer), only a style class in version 83 (GNOME 43)
        const isIcon = a => a.name === 'd2daIcon' || a.style_class === 'renderer_icon';
        const count = actor => (isIcon(actor) && actor.visible ? 1 : 0) +
            actor.get_children().reduce((sum, c) => sum + count(c), 0);
        return count(global.stage);
    })()""")
    check("the dock shows its icons", (count or 0) > 1, f"{count} (1 is only the app grid)")


def pixels(path):
    """The compressed picture data of a PNG, without its text and time stamps."""
    data, pos, out = open(path, "rb").read(), 8, b""
    while pos < len(data):
        size, kind = int.from_bytes(data[pos:pos + 4], "big"), data[pos + 4:pos + 8]
        if kind == b"IDAT":
            out += data[pos + 8:pos + 8 + size]
        pos += size + 12
    return out


def screenshots(light, dark):
    both = os.path.isfile(light) and os.path.isfile(dark)
    check("light and dark screenshots differ", both and pixels(light) != pixels(dark), "" if both else "missing")


def flat(path):
    cp = configparser.RawConfigParser(strict=False)
    cp.optionxform = str
    cp.read_string(open(path).read())
    return {f"/{s}/{k}": v for s in cp.sections() for k, v in cp.items(s)}


def uninstalled(before_path):
    after_path = "/tmp/after.ini"
    with open(after_path, "w") as f:
        f.write(run("dconf", "dump", "/") + "\n")
    before, after = flat(before_path), flat(after_path)
    watched = ("/org/gnome/shell/", "/org/gnome/desktop/interface/", "/org/gnome/desktop/background/",
               "/org/gnome/desktop/wm/", "/org/gnome/Ptyxis/", "/org/gnome/terminal/",
               "/org/gnome/desktop/peripherals/", "/org/gnome/desktop/sound/", "/org/gnome/mutter/",
               "/org/gnome/settings-daemon/")
    # keys GNOME Shell writes by itself when it runs (the test started it), not macstyle's
    shell_own = ("/org/gnome/desktop/interface/enable-animations", "/org/gnome/shell/welcome-dialog-last-shown-version")
    diff = []
    for k in sorted(set(before) | set(after)):
        if k in shell_own:
            continue
        if not k.startswith(watched) or "/extensions/" in k and k not in before:
            continue   # extension settings with nothing set before are reset, not deleted
        if before.get(k) != after.get(k):
            diff.append(f"{k}: {before.get(k)} -> {after.get(k)}")
    check("settings back as before", not diff, "; ".join(diff[:6]) or "identical")
    leftovers = [p for p in (os.path.join(HOME, ".themes/WhiteSur-Light-soft"), os.path.join(EXT, "unite@hardpixel.eu"),
                             os.path.join(HOME, ".local/share/icons/MacTahoe-Frosted-Light"),
                             os.path.join(HOME, ".local/share/icons/MacTahoe-Frosted-Dark"),
                             os.path.join(HOME, ".local/share/backgrounds/macstyle")) if os.path.exists(p)]
    check("files removed", not leftovers, ", ".join(leftovers) or "none left")
    zshrc = os.path.join(HOME, ".zshrc")
    check("zsh block removed", not os.path.exists(zshrc) or "# >>> macstyle" not in open(zshrc).read())


if __name__ == "__main__":
    mode = sys.argv[1]
    {"installed": installed, "extensions": extensions, "shortcuts-off": lambda: shortcuts_off(sys.argv[2]), "dynamic": dynamic, "frosted": lambda: frosted(sys.argv[2]),
     "shell": lambda: shell(sys.argv[2]), "screenshots": lambda: screenshots(*sys.argv[2:4]), "uninstalled": lambda: uninstalled(sys.argv[2])}[mode]()
    sys.exit(failures)

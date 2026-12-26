// macstyle (KDE Plasma 6): a top bar and a dock, run in Plasma by kde/install.sh
// (org.kde.PlasmaShell.evaluateScript). The panels you had are saved first and come back with
// ./uninstall.sh. @LOGO@, @DECORATION@, @LAUNCHERS@ and @WALLPAPER@ are
// filled in by the install.

// A run after an update keeps the apps pinned in the macstyle dock, also when there are none
var pinned = "@LAUNCHERS@";
panels().forEach(function (p) {
    if (p.widgets("org.kde.mac-tahoe-liquid-kde.launcher").length === 0) return;
    p.widgets("org.kde.plasma.icontasks").forEach(function (w) {
        w.currentConfigGroup = ["General"];
        pinned = String(w.readConfig("launchers", pinned));
    });
});

panels().forEach(function (p) { p.remove(); });

// Top bar: the menu of the computer, a maximized window's buttons, the menus of the app in front,
// the tray and the clock
var bar = new Panel("org.kde.panel");
bar.location = "top";
bar.height = 2 * Math.ceil(gridUnit * 0.8);
bar.floating = false;
bar.hiding = "none";

// The menu's commands use gdbus, which the install makes sure of (qdbus has another name on
// each distribution, or is missing)
function logoutPrompt(method) {
    return "gdbus call --session --dest org.kde.LogoutPrompt --object-path /LogoutPrompt " +
        "--method org.kde.LogoutPrompt." + method;
}
var menu = bar.addWidget("org.51n7.kMenu");
menu.currentConfigGroup = ["General"];
menu.writeConfig("icon", "@LOGO@");
menu.writeConfig("menuJson", JSON.stringify([
    { name: "About This Computer", icon: "help-about", command: "kinfocenter" },
    { separator: true },
    { name: "System Settings...", icon: "systemsettings", command: "systemsettings" },
    { name: "App Store...", icon: "plasmadiscover", command: "plasma-discover" },
    { separator: true },
    { name: "Force Quit...", icon: "process-stop",
      command: "gdbus call --session --dest org.kde.KWin --object-path /KWin --method org.kde.KWin.killWindow" },
    { separator: true },
    { name: "Sleep", icon: "system-suspend", command: "systemctl suspend" },
    { name: "Restart...", icon: "system-reboot", command: logoutPrompt("promptReboot") },
    { name: "Shut Down...", icon: "system-shutdown", command: logoutPrompt("promptShutDown") },
    { separator: true },
    { name: "Lock Screen", icon: "system-lock-screen", command: "loginctl lock-session" },
    { name: "Log Out...", icon: "system-log-out", command: logoutPrompt("promptLogout") }
]));

// Close, minimize and maximize, only while the window in front is maximized (KWin hides its
// title bar then: BorderlessMaximizedWindows, set by the install)
var buttons = bar.addWidget("com.github.antroids.application-title-bar");
buttons.currentConfigGroup = ["Appearance"];
buttons.writeConfig("widgetElements", "windowCloseButton,windowMinimizeButton,windowMaximizeButton");
buttons.writeConfig("widgetButtonsIconsTheme", "Aurorae");
buttons.writeConfig("widgetButtonsAuroraeTheme", "@DECORATION@");
buttons.writeConfig("widgetElementsDisabledMode", "Hide");
buttons.writeConfig("widgetMargins", 6);
buttons.writeConfig("widgetSpacing", 6);
buttons.currentConfigGroup = ["Behavior"];
buttons.writeConfig("widgetActiveTaskFilterNotMaximized", true);

bar.addWidget("org.kde.plasma.appmenu");
bar.addWidget("org.kde.plasma.panelspacer");
bar.addWidget("org.kde.plasma.systemtray");

var clock = bar.addWidget("org.kde.plasma.digitalclock");
clock.currentConfigGroup = ["Appearance"];
clock.writeConfig("showDate", true);
clock.writeConfig("dateDisplayFormat", "BesideTime");
clock.writeConfig("dateFormat", "custom");
clock.writeConfig("customDateFormat", "ddd d MMM");

// Dock: centred, as wide as its icons, floating, steps aside when a window needs the space
var dock = new Panel("org.kde.panel");
dock.location = "bottom";
dock.height = 2 * Math.ceil(gridUnit * 1.6);
dock.alignment = "center";
dock.lengthMode = "fit";
dock.floating = true;
dock.hiding = "dodgewindows";

// All apps, as macOS's Launchpad
var launcher = dock.addWidget("org.kde.mac-tahoe-liquid-kde.launcher");
launcher.currentConfigGroup = ["Shortcuts"];
launcher.writeConfig("global", "Alt+F1");

var tasks = dock.addWidget("org.kde.plasma.icontasks");
tasks.currentConfigGroup = ["General"];
tasks.writeConfig("launchers", pinned);
tasks.writeConfig("showOnlyCurrentDesktop", false);
tasks.writeConfig("showOnlyCurrentActivity", false);
tasks.writeConfig("indicateAudioStreams", true);
tasks.writeConfig("iconSpacing", 1);

dock.addWidget("org.kde.plasma.marginsseparator");
var trash = dock.addWidget("org.kde.plasma.trash");

// The wallpaper: a day and a night picture, switched with the global theme by Plasma itself
desktops().forEach(function (d) {
    d.wallpaperPlugin = "org.kde.image";
    d.currentConfigGroup = ["Wallpaper", "org.kde.image", "General"];
    d.writeConfig("Image", "@WALLPAPER@");
});

print("macstyle layout: " + panels().length + " panels");

// SPDX-License-Identifier: GPL-3.0-or-later
//
// System Menu: the Apple-style menu at the top left, for GNOME 43 and 44 (the extension format
// used before GNOME 45). On GNOME 45 and newer AppMenu has this menu.

/* exported init */

const {Clutter, Gio, GLib, St} = imports.gi;

const Main = imports.ui.main;
const PanelMenu = imports.ui.panelMenu;
const PopupMenu = imports.ui.popupMenu;
const SystemActions = imports.misc.systemActions;

const Me = imports.misc.extensionUtils.getCurrentExtension();

const ROLE = 'macstyle-system-menu';

// The distribution's logo in white, as AppMenu shows it (icons/ is from AppMenu). Not the icon
// theme's: that one can be a dark or coloured tile, hard to see on the top bar.
function logo() {
    const file = Me.dir.get_child('icons').get_child(`distributor-logo-${GLib.get_os_info('ID')}.svg`);
    return file.query_exists(null) ? new Gio.FileIcon({file}) : new Gio.ThemedIcon({name: 'start-here-symbolic'});
}

// Start the first of these commands that is installed; say so if none is.
function launchFirst(name, ...commands) {
    const argv = commands.find(c => GLib.find_program_in_path(c[0]));
    if (!argv) {
        Main.notify(name, `Not installed: ${commands.map(c => c[0]).join(', ')}`);
        return;
    }
    try {
        Gio.Subprocess.new(argv, Gio.SubprocessFlags.NONE);
    } catch (e) {
        Main.notifyError(name, e.message);
    }
}

class SystemMenuExtension {
    enable() {
        const actions = SystemActions.getDefault();
        const items = [
            ['About This System', () => launchFirst('About This System', ['gnome-control-center', 'info-overview'])],
            null,
            ['System Settings', () => launchFirst('System Settings', ['gnome-control-center'])],
            ['Software', () => launchFirst('Software', ['gnome-software'], ['snap-store'])],
            null,
            ['Force Quit...', () => launchFirst('Force Quit', ['gnome-system-monitor'], ['resources'], ['missioncenter'])],
            null,
            // GNOME's own actions: Restart, Shut Down and Log Out ask first
            ['Sleep', () => actions.activateSuspend()],
            ['Restart...', () => actions.activateRestart()],
            ['Shut Down...', () => actions.activatePowerOff()],
            null,
            ['Lock Screen', () => actions.activateLockScreen()],
            ['Log Out...', () => actions.activateLogout()],
        ];

        this._button = new PanelMenu.Button(0.0, 'System Menu');
        this._button.add_child(new St.Icon({
            gicon: logo(),
            style_class: 'system-status-icon',
            y_align: Clutter.ActorAlign.CENTER,
        }));
        for (const item of items) {
            if (item)
                this._button.menu.addAction(item[0], item[1]);
            else
                this._button.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());
        }
        Main.panel.addToStatusArea(ROLE, this._button, 0, 'left');
    }

    disable() {
        this._button?.destroy();
        this._button = null;
    }
}

function init() {
    return new SystemMenuExtension();
}

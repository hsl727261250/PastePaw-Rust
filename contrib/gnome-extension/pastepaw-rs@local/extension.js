import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const APP_ID = 'pastepaw-rs';
// Matches `src/ui/layout.rs`: PANEL_HEIGHT (266) + WINDOW_MARGIN * 2 (16).
const WINDOW_HEIGHT = 282;

function isPastePawWindow(metaWindow) {
    if (!metaWindow || metaWindow.get_window_type() !== Meta.WindowType.NORMAL)
        return false;

    const wmClass = (metaWindow.get_wm_class() ?? '').toLowerCase();
    const wmInstance = (metaWindow.get_wm_class_instance() ?? '').toLowerCase();
    return wmClass === APP_ID || wmInstance === APP_ID;
}

export default class PastePawBottomDockExtension extends Extension {
    enable() {
        this._windowSignals = new Map();
        this._idleIds = new Set();

        this._createdId = global.display.connect(
            'window-created',
            (_display, metaWindow) => this._trackWindow(metaWindow),
        );

        this._mapId = global.window_manager.connect(
            'map',
            (_wm, actor) => {
                const metaWindow = actor?.meta_window;
                this._trackWindow(metaWindow);
                if (isPastePawWindow(metaWindow))
                    this._schedulePosition(metaWindow);
            },
        );

        this._monitorsChangedId = Main.layoutManager.connect(
            'monitors-changed',
            () => this._repositionAll(),
        );

        for (const actor of global.get_window_actors())
            this._trackWindow(actor.meta_window);
    }

    disable() {
        if (this._createdId) {
            global.display.disconnect(this._createdId);
            this._createdId = null;
        }
        if (this._mapId) {
            global.window_manager.disconnect(this._mapId);
            this._mapId = null;
        }
        if (this._monitorsChangedId) {
            Main.layoutManager.disconnect(this._monitorsChangedId);
            this._monitorsChangedId = null;
        }

        for (const idleId of this._idleIds)
            GLib.source_remove(idleId);
        this._idleIds.clear();

        for (const [metaWindow, ids] of this._windowSignals.entries()) {
            for (const id of ids)
                metaWindow.disconnect(id);
        }
        this._windowSignals.clear();
    }

    _trackWindow(metaWindow) {
        if (!metaWindow || this._windowSignals.has(metaWindow))
            return;

        const ids = [
            metaWindow.connect('notify::wm-class', () => {
                if (isPastePawWindow(metaWindow))
                    this._schedulePosition(metaWindow);
            }),
            metaWindow.connect('unmanaged', () => {
                this._untrackWindow(metaWindow);
            }),
        ];
        this._windowSignals.set(metaWindow, ids);

        if (isPastePawWindow(metaWindow))
            this._schedulePosition(metaWindow);
    }

    _untrackWindow(metaWindow) {
        const ids = this._windowSignals.get(metaWindow);
        if (!ids)
            return;

        for (const id of ids)
            metaWindow.disconnect(id);
        this._windowSignals.delete(metaWindow);
    }

    _schedulePosition(metaWindow) {
        const idleId = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._idleIds.delete(idleId);
            this._positionWindow(metaWindow);
            return GLib.SOURCE_REMOVE;
        });
        this._idleIds.add(idleId);
    }

    _repositionAll() {
        for (const actor of global.get_window_actors()) {
            const metaWindow = actor.meta_window;
            if (isPastePawWindow(metaWindow))
                this._positionWindow(metaWindow);
        }
    }

    _positionWindow(metaWindow) {
        if (!isPastePawWindow(metaWindow))
            return;

        const monitorIndex = global.display.get_current_monitor();
        const geometry = Main.layoutManager.getWorkAreaForMonitor(monitorIndex);

        if (metaWindow.maximized_horizontally || metaWindow.maximized_vertically)
            metaWindow.unmaximize();

        if (metaWindow.get_monitor() !== monitorIndex)
            metaWindow.move_to_monitor(monitorIndex);

        const targetX = geometry.x;
        const targetY = geometry.y + geometry.height - WINDOW_HEIGHT;
        metaWindow.move_resize_frame(false, targetX, targetY, geometry.width, WINDOW_HEIGHT);

        if (!metaWindow.is_above())
            metaWindow.make_above();
    }
}

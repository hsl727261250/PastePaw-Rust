import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const APP_ID = 'pastepaw-rust';
// Matches `src/ui/shared/layout.rs`: PANEL_HEIGHT (282).
const WINDOW_HEIGHT = 282;

const HOTKEY_ACCELERATOR = '<Super>v';
const SHELL_KEYBINDINGS_SCHEMA = 'org.gnome.shell.keybindings';
const MESSAGE_TRAY_KEY = 'toggle-message-tray';

const DBUS_BUS_NAME = 'org.pastepaw.ShellHelper';
const DBUS_OBJECT_PATH = '/org/pastepaw/ShellHelper';
const DBUS_INTERFACE_XML = `
<node>
  <interface name="org.pastepaw.ShellHelper">
    <method name="PrepareOpen">
      <arg type="u" direction="in" name="pid"/>
      <arg type="i" direction="out" name="x"/>
      <arg type="i" direction="out" name="y"/>
      <arg type="i" direction="out" name="width"/>
      <arg type="i" direction="out" name="height"/>
    </method>
    <method name="RestoreFocus"/>
    <method name="SendPaste"/>
    <method name="AcquireHotkey"/>
    <method name="ReleaseHotkey"/>
    <signal name="HotkeyActivated"/>
  </interface>
</node>
`;

const PENDING_OPEN_TIMEOUT_MS = 2000;
const RESTORE_TIMEOUT_MS = 150;
const REVEAL_TIMEOUT_MS = 200;
const PASTE_DELAY_MS = 40;
const HOTKEY_GRAB_RETRY_MS = 25;
const HOTKEY_GRAB_MAX_RETRIES = 12;
const RECT_TOLERANCE_PX = 2;

function isPastePawWindow(metaWindow) {
    if (!metaWindow || metaWindow.get_window_type() !== Meta.WindowType.NORMAL)
        return false;

    const wmClass = (metaWindow.get_wm_class() ?? '').toLowerCase();
    const wmInstance = (metaWindow.get_wm_class_instance() ?? '').toLowerCase();
    return wmClass === APP_ID || wmInstance === APP_ID;
}

const TERMINAL_WM_CLASSES = new Set([
    'org.gnome.terminal',
    'gnome-terminal',
    'gnome-terminal-server',
    'org.gnome.ptyxis',
    'ptyxis',
    'org.gnome.console',
    'kgx',
    'kitty',
    'alacritty',
    'org.wezfurlong.wezterm',
    'wezterm',
    'wezterm-gui',
    'foot',
    'footclient',
    'org.kde.konsole',
    'konsole',
    'xfce4-terminal',
    'com.gexperts.tilix',
    'tilix',
    'terminator',
    'com.mitchellh.ghostty',
    'ghostty',
    'xterm',
    'uxterm',
    'urxvt',
    'rxvt-unicode',
    'mate-terminal',
    'io.elementary.terminal',
    'deepin-terminal',
    'dev.warp.warp',
]);

function isTerminalWindow(metaWindow) {
    if (!metaWindow)
        return false;

    const wmClass = (metaWindow.get_wm_class() ?? '').toLowerCase();
    const wmInstance = (metaWindow.get_wm_class_instance() ?? '').toLowerCase();
    const appId = (metaWindow.get_gtk_application_id?.() ?? '').toLowerCase();
    return (
        TERMINAL_WM_CLASSES.has(wmClass) ||
        TERMINAL_WM_CLASSES.has(wmInstance) ||
        TERMINAL_WM_CLASSES.has(appId)
    );
}

function hasAnyWmClass(metaWindow) {
    return Boolean(metaWindow.get_wm_class() || metaWindow.get_wm_class_instance());
}

function rectsRoughlyEqual(a, b) {
    return (
        Math.abs(a.x - b.x) <= RECT_TOLERANCE_PX &&
        Math.abs(a.y - b.y) <= RECT_TOLERANCE_PX &&
        Math.abs(a.width - b.width) <= RECT_TOLERANCE_PX &&
        Math.abs(a.height - b.height) <= RECT_TOLERANCE_PX
    );
}

function hasNonZeroBuffer(metaWindow) {
    const rect = metaWindow.get_buffer_rect();
    return Boolean(rect && rect.width > 0 && rect.height > 0);
}

function windowMatchesTarget(metaWindow, targetRect) {
    return (
        rectsRoughlyEqual(metaWindow.get_frame_rect(), targetRect) &&
        rectsRoughlyEqual(metaWindow.get_buffer_rect(), targetRect)
    );
}

function getTargetPlacement() {
    const monitorIndex = global.display.get_current_monitor();
    const workArea = Main.layoutManager.getWorkAreaForMonitor(monitorIndex);
    const targetRect = {
        x: workArea.x,
        y: workArea.y + workArea.height - WINDOW_HEIGHT,
        width: workArea.width,
        height: WINDOW_HEIGHT,
    };
    return {monitorIndex, workArea, targetRect};
}

class ShellHelperService {
    constructor(extension) {
        this._extension = extension;
    }

    PrepareOpen(pid) {
        const workArea = this._extension._prepareOpen(Number(pid));
        return [workArea.x, workArea.y, workArea.width, workArea.height];
    }

    RestoreFocus() {
        this._extension._requestRestoreFocus();
    }

    SendPaste() {
        this._extension._schedulePaste();
    }

    AcquireHotkeyAsync(_params, invocation) {
        this._extension._acquireHotkey(invocation.get_sender(), invocation);
    }

    ReleaseHotkeyAsync(_params, invocation) {
        this._extension._releaseHotkey(invocation.get_sender());
        invocation.return_value(null);
    }
}

export default class PastePawBottomDockExtension extends Extension {
    enable() {
        this._windowSignals = new Map();
        this._actorFirstFrameIds = new Map();
        this._hasFirstFrame = new Set();
        this._pendingLaterIds = new Map();
        this._revealStates = new Map();
        this._opacityLocks = new Map();
        this._pidMatchedWindows = new Set();

        this._pendingOpen = null;
        this._pendingRestore = null;
        this._pendingPasteAfterRestore = false;
        this._previousFocusWindow = null;
        this._previousFocusUnmanagedId = 0;

        this._hotkeyOwner = null;
        this._hotkeyOwnerWatchId = 0;
        this._hotkeyActionId = 0;
        this._hotkeyBindingName = null;
        this._hotkeySignalId = 0;
        this._hotkeyGrabRetryId = 0;
        this._pendingHotkeyInvocation = null;
        this._savedMessageTrayBindings = null;
        this._shellKeybindingsSettings = null;
        this._virtualKeyboard = null;
        this._pasteTimeoutId = 0;

        this._createdId = global.display.connect(
            'window-created',
            (_display, metaWindow) => this._trackWindow(metaWindow),
        );

        this._mapId = global.window_manager.connect(
            'map',
            (_wm, actor) => {
                const metaWindow = actor?.meta_window;
                this._trackWindow(metaWindow);
                if (this._isCandidateHistoryWindow(metaWindow))
                    this._onHistoryWindowMatched(metaWindow, actor, /* fromMap */ true);
            },
        );

        this._monitorsChangedId = Main.layoutManager.connect(
            'monitors-changed',
            () => this._repositionAll(),
        );

        for (const actor of global.get_window_actors())
            this._trackWindow(actor.meta_window);

        this._exportDbus();
    }

    disable() {
        this._cancelPendingPaste();
        this._cancelPendingRestore();
        this._virtualKeyboard = null;
        this._releaseHotkey();
        this._unexportDbus();
        this._clearPendingOpen();
        this._clearPreviousFocus();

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

        for (const metaWindow of [...this._windowSignals.keys()])
            this._untrackWindow(metaWindow, /* restoreVisibility */ true);

        this._pidMatchedWindows.clear();
    }

    _exportDbus() {
        this._dbusService = new ShellHelperService(this);
        this._dbusExported = Gio.DBusExportedObject.wrapJSObject(
            DBUS_INTERFACE_XML,
            this._dbusService,
        );
        this._dbusExported.export(Gio.DBus.session, DBUS_OBJECT_PATH);

        this._busOwnerId = Gio.bus_own_name(
            Gio.BusType.SESSION,
            DBUS_BUS_NAME,
            Gio.BusNameOwnerFlags.REPLACE,
            null,
            null,
            name => {
                console.warn(`pastepaw-rust@local: lost D-Bus name ${name}`);
            },
        );
    }

    _unexportDbus() {
        if (this._busOwnerId) {
            Gio.bus_unown_name(this._busOwnerId);
            this._busOwnerId = null;
        }
        if (this._dbusExported) {
            this._dbusExported.unexport();
            this._dbusExported = null;
        }
        this._dbusService = null;
    }

    _acquireHotkey(sender, invocation = null) {
        if (!sender) {
            invocation?.return_value(null);
            return;
        }

        this._cancelPendingHotkeyGrab();
        this._ungrabHotkeyOnly();
        this._clearHotkeyOwnerWatch();

        if (!this._shellKeybindingsSettings)
            this._shellKeybindingsSettings = new Gio.Settings({schema_id: SHELL_KEYBINDINGS_SCHEMA});

        const currentBindings = this._shellKeybindingsSettings.get_strv(MESSAGE_TRAY_KEY);
        if (this._savedMessageTrayBindings === null)
            this._savedMessageTrayBindings = [...currentBindings];

        const filtered = currentBindings.filter(
            binding => binding.toLowerCase() !== HOTKEY_ACCELERATOR.toLowerCase(),
        );
        const removedBinding = filtered.length !== currentBindings.length;
        if (removedBinding)
            this._shellKeybindingsSettings.set_strv(MESSAGE_TRAY_KEY, filtered);

        this._watchHotkeyOwner(sender);

        if (this._tryGrabHotkey()) {
            invocation?.return_value(null);
            return;
        }

        const mayWaitForShellReload =
            removedBinding ||
            this._savedMessageTrayBindings.some(
                binding => binding.toLowerCase() === HOTKEY_ACCELERATOR.toLowerCase(),
            );
        if (!mayWaitForShellReload) {
            this._failHotkeyAcquire(invocation);
            return;
        }

        // Mutter queues META_PREF_KEYBINDINGS reloads at G_PRIORITY_DEFAULT_IDLE + 10 (210),
        // so try first at GLib.PRIORITY_LOW (300) right after the reload idle runs.
        this._pendingHotkeyInvocation = invocation;
        this._scheduleHotkeyGrabRetry(0, /* useIdle */ true);
    }

    _watchHotkeyOwner(sender) {
        this._hotkeyOwner = sender;
        this._hotkeyOwnerWatchId = Gio.DBus.session.signal_subscribe(
            'org.freedesktop.DBus',
            'org.freedesktop.DBus',
            'NameOwnerChanged',
            '/org/freedesktop/DBus',
            sender,
            Gio.DBusSignalFlags.NONE,
            (_conn, _busSender, _objPath, _iface, _signalName, params) => {
                const [name, _oldOwner, newOwner] = params.deepUnpack();
                if (name === sender && !newOwner)
                    this._releaseHotkey(sender);
            },
        );
    }

    _tryGrabHotkey() {
        const actionId = global.display.grab_accelerator(
            HOTKEY_ACCELERATOR,
            Meta.KeyBindingFlags.IGNORE_AUTOREPEAT,
        );
        if (actionId === Meta.KeyBindingAction.NONE)
            return false;

        this._hotkeyActionId = actionId;
        this._hotkeyBindingName = Meta.external_binding_name_for_action(actionId);
        Main.wm.allowKeybinding(this._hotkeyBindingName, Shell.ActionMode.NORMAL);

        this._hotkeySignalId = global.display.connect(
            'accelerator-activated',
            (_display, action) => {
                if (action === this._hotkeyActionId)
                    this._emitHotkeyActivated();
            },
        );
        return true;
    }

    _scheduleHotkeyGrabRetry(attempt, useIdle) {
        const onRetry = () => {
            this._hotkeyGrabRetryId = 0;
            if (!this._hotkeyOwner) {
                this._resolvePendingHotkeyInvocation();
                return GLib.SOURCE_REMOVE;
            }
            if (this._tryGrabHotkey()) {
                this._resolvePendingHotkeyInvocation();
                return GLib.SOURCE_REMOVE;
            }
            if (attempt >= HOTKEY_GRAB_MAX_RETRIES) {
                const invocation = this._pendingHotkeyInvocation;
                this._pendingHotkeyInvocation = null;
                this._failHotkeyAcquire(invocation);
                return GLib.SOURCE_REMOVE;
            }
            this._scheduleHotkeyGrabRetry(attempt + 1, /* useIdle */ false);
            return GLib.SOURCE_REMOVE;
        };

        this._hotkeyGrabRetryId = useIdle
            ? GLib.idle_add(GLib.PRIORITY_LOW, onRetry)
            : GLib.timeout_add(GLib.PRIORITY_DEFAULT, HOTKEY_GRAB_RETRY_MS, onRetry);
    }

    _failHotkeyAcquire(invocation) {
        console.warn(`pastepaw-rust@local: failed to grab ${HOTKEY_ACCELERATOR}`);
        this._clearHotkeyOwnerWatch();
        this._restoreMessageTrayBindings();
        invocation?.return_value(null);
    }

    _resolvePendingHotkeyInvocation() {
        if (!this._pendingHotkeyInvocation)
            return;
        const invocation = this._pendingHotkeyInvocation;
        this._pendingHotkeyInvocation = null;
        invocation.return_value(null);
    }

    _cancelPendingHotkeyGrab() {
        if (this._hotkeyGrabRetryId) {
            GLib.source_remove(this._hotkeyGrabRetryId);
            this._hotkeyGrabRetryId = 0;
        }
        this._resolvePendingHotkeyInvocation();
    }

    _releaseHotkey(expectedSender = null) {
        if (expectedSender && this._hotkeyOwner && expectedSender !== this._hotkeyOwner)
            return;

        this._cancelPendingHotkeyGrab();
        this._clearHotkeyOwnerWatch();
        this._ungrabHotkeyOnly();
        this._restoreMessageTrayBindings();
    }

    _ungrabHotkeyOnly() {
        if (this._hotkeySignalId) {
            global.display.disconnect(this._hotkeySignalId);
            this._hotkeySignalId = 0;
        }
        if (this._hotkeyBindingName) {
            Main.wm.allowKeybinding(this._hotkeyBindingName, Shell.ActionMode.NONE);
            this._hotkeyBindingName = null;
        }
        if (this._hotkeyActionId) {
            global.display.ungrab_accelerator(this._hotkeyActionId);
            this._hotkeyActionId = 0;
        }
    }

    _clearHotkeyOwnerWatch() {
        if (this._hotkeyOwnerWatchId) {
            Gio.DBus.session.signal_unsubscribe(this._hotkeyOwnerWatchId);
            this._hotkeyOwnerWatchId = 0;
        }
        this._hotkeyOwner = null;
    }

    _restoreMessageTrayBindings() {
        if (this._savedMessageTrayBindings === null || !this._shellKeybindingsSettings)
            return;

        const saved = this._savedMessageTrayBindings;
        this._savedMessageTrayBindings = null;
        this._shellKeybindingsSettings.set_strv(MESSAGE_TRAY_KEY, saved);
    }

    _emitHotkeyActivated() {
        if (!this._dbusExported)
            return;

        this._dbusExported.emit_signal('HotkeyActivated', null);
    }

    _prepareOpen(pid) {
        this._cancelPendingRestore();
        this._capturePreviousFocus();
        this._clearPendingOpen();

        if (pid > 0) {
            const timeoutId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, PENDING_OPEN_TIMEOUT_MS, () => {
                this._pendingOpen = null;
                return GLib.SOURCE_REMOVE;
            });
            this._pendingOpen = {pid, timeoutId};
        }

        const {workArea} = getTargetPlacement();
        return workArea;
    }

    _clearPendingOpen() {
        if (!this._pendingOpen)
            return;
        if (this._pendingOpen.timeoutId)
            GLib.source_remove(this._pendingOpen.timeoutId);
        this._pendingOpen = null;
    }

    _capturePreviousFocus() {
        const focused = global.display.focus_window;
        if (!focused || isPastePawWindow(focused))
            return;

        if (this._previousFocusWindow === focused)
            return;

        this._clearPreviousFocus();
        this._previousFocusWindow = focused;
        this._previousFocusUnmanagedId = focused.connect('unmanaged', () => {
            this._previousFocusWindow = null;
            this._previousFocusUnmanagedId = 0;
        });
    }

    _clearPreviousFocus() {
        if (this._previousFocusWindow && this._previousFocusUnmanagedId)
            this._previousFocusWindow.disconnect(this._previousFocusUnmanagedId);
        this._previousFocusWindow = null;
        this._previousFocusUnmanagedId = 0;
    }

    _findOpenHistoryWindow() {
        for (const actor of global.get_window_actors()) {
            const metaWindow = actor?.meta_window;
            if (isPastePawWindow(metaWindow))
                return metaWindow;
        }
        return null;
    }

    _cancelPendingRestore() {
        this._pendingPasteAfterRestore = false;
        const pending = this._pendingRestore;
        if (!pending)
            return;
        this._pendingRestore = null;
        if (pending.unmanagedId)
            pending.window.disconnect(pending.unmanagedId);
        if (pending.timeoutId)
            GLib.source_remove(pending.timeoutId);
    }

    // Defer activating the previous window until the panel's xdg_toplevel is
    // unmanaged so Mutter processes wl_data_device.set_selection before focus
    // leaves pastepaw-rust over the same Wayland socket.
    _requestRestoreFocus() {
        this._cancelPendingRestore();

        const openPanel = this._findOpenHistoryWindow();
        if (!openPanel) {
            this._restorePreviousFocus();
            return;
        }

        const pending = {
            window: openPanel,
            unmanagedId: 0,
            timeoutId: 0,
        };
        const finish = () => {
            if (this._pendingRestore !== pending)
                return;
            const pasteAfter = this._pendingPasteAfterRestore;
            this._cancelPendingRestore();
            this._restorePreviousFocus();
            if (pasteAfter)
                this._startPasteTimer();
        };

        pending.unmanagedId = openPanel.connect('unmanaged', finish);
        pending.timeoutId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, RESTORE_TIMEOUT_MS, () => {
            pending.timeoutId = 0;
            finish();
            return GLib.SOURCE_REMOVE;
        });
        this._pendingRestore = pending;
    }

    _restorePreviousFocus() {
        const currentFocus = global.display.focus_window;
        const prev = this._previousFocusWindow;
        this._clearPreviousFocus();

        if (!prev)
            return;
        if (currentFocus && !isPastePawWindow(currentFocus))
            return;

        Main.activateWindow(prev, global.get_current_time());
    }

    _cancelPendingPaste() {
        this._pendingPasteAfterRestore = false;
        if (this._pasteTimeoutId) {
            GLib.source_remove(this._pasteTimeoutId);
            this._pasteTimeoutId = 0;
        }
    }

    _schedulePaste() {
        this._cancelPendingPaste();
        if (this._pendingRestore) {
            this._pendingPasteAfterRestore = true;
            return;
        }
        this._startPasteTimer();
    }

    _startPasteTimer() {
        if (this._pasteTimeoutId) {
            GLib.source_remove(this._pasteTimeoutId);
            this._pasteTimeoutId = 0;
        }
        this._pasteTimeoutId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, PASTE_DELAY_MS, () => {
            this._pasteTimeoutId = 0;
            this._injectPaste();
            return GLib.SOURCE_REMOVE;
        });
    }

    _injectPaste() {
        if (!this._virtualKeyboard) {
            const seat = Clutter.get_default_backend().get_default_seat();
            this._virtualKeyboard = seat.create_virtual_device(
                Clutter.InputDeviceType.KEYBOARD_DEVICE,
            );
        }
        const nowUs = GLib.get_monotonic_time();
        // Terminals like GNOME Terminal and Ptyxis bind Shift+Insert to PRIMARY selection;
        // send Ctrl+Shift+V so they paste CLIPBOARD.
        if (isTerminalWindow(global.display.focus_window)) {
            this._virtualKeyboard.notify_keyval(nowUs, Clutter.KEY_Control_L, Clutter.KeyState.PRESSED);
            this._virtualKeyboard.notify_keyval(nowUs + 1, Clutter.KEY_Shift_L, Clutter.KeyState.PRESSED);
            this._virtualKeyboard.notify_keyval(nowUs + 2, Clutter.KEY_V, Clutter.KeyState.PRESSED);
            this._virtualKeyboard.notify_keyval(nowUs + 3, Clutter.KEY_V, Clutter.KeyState.RELEASED);
            this._virtualKeyboard.notify_keyval(nowUs + 4, Clutter.KEY_Shift_L, Clutter.KeyState.RELEASED);
            this._virtualKeyboard.notify_keyval(nowUs + 5, Clutter.KEY_Control_L, Clutter.KeyState.RELEASED);
            return;
        }
        this._virtualKeyboard.notify_keyval(nowUs, Clutter.KEY_Shift_L, Clutter.KeyState.PRESSED);
        this._virtualKeyboard.notify_keyval(nowUs + 1, Clutter.KEY_Insert, Clutter.KeyState.PRESSED);
        this._virtualKeyboard.notify_keyval(nowUs + 2, Clutter.KEY_Insert, Clutter.KeyState.RELEASED);
        this._virtualKeyboard.notify_keyval(nowUs + 3, Clutter.KEY_Shift_L, Clutter.KeyState.RELEASED);
    }

    _isCandidateHistoryWindow(metaWindow) {
        if (!metaWindow || metaWindow.get_window_type() !== Meta.WindowType.NORMAL)
            return false;

        if (isPastePawWindow(metaWindow))
            return true;

        if (this._pidMatchedWindows.has(metaWindow) && !hasAnyWmClass(metaWindow))
            return true;

        return Boolean(
            this._pendingOpen &&
            !hasAnyWmClass(metaWindow) &&
            metaWindow.get_pid() === this._pendingOpen.pid,
        );
    }

    _trackWindow(metaWindow) {
        if (!metaWindow || this._windowSignals.has(metaWindow))
            return;

        const ids = [
            metaWindow.connect('notify::wm-class', () => {
                if (isPastePawWindow(metaWindow)) {
                    this._pidMatchedWindows.delete(metaWindow);
                    this._clearPendingOpen();
                    this._onHistoryWindowMatched(
                        metaWindow,
                        metaWindow.get_compositor_private(),
                        false,
                    );
                } else if (this._pidMatchedWindows.delete(metaWindow) && hasAnyWmClass(metaWindow)) {
                    // Window turned out not to be the history panel (e.g. `pastepaw-rust-settings`).
                    this._releaseNonHistoryWindow(metaWindow);
                }
            }),
            metaWindow.connect('unmanaged', () => {
                this._untrackWindow(metaWindow, /* restoreVisibility */ false);
            }),
        ];
        this._windowSignals.set(metaWindow, ids);

        const actor = metaWindow.get_compositor_private();
        this._ensureFirstFrameListener(metaWindow, actor);

        if (this._isCandidateHistoryWindow(metaWindow))
            this._onHistoryWindowMatched(metaWindow, actor, false);
    }

    _releaseNonHistoryWindow(metaWindow) {
        this._cancelReveal(metaWindow);
        this._cancelPendingLater(metaWindow);
        this._unlockOpacity(metaWindow);

        const actor = metaWindow.get_compositor_private();
        if (actor)
            actor.opacity = 255;
    }

    _ensureFirstFrameListener(metaWindow, actor) {
        if (!actor || this._actorFirstFrameIds.has(metaWindow) || this._hasFirstFrame.has(metaWindow))
            return;

        const firstFrameId = actor.connect('first-frame', () => {
            actor.disconnect(firstFrameId);
            this._actorFirstFrameIds.delete(metaWindow);
            this._hasFirstFrame.add(metaWindow);

            if (isPastePawWindow(metaWindow))
                this._schedulePosition(metaWindow);
        });
        this._actorFirstFrameIds.set(metaWindow, firstFrameId);
    }

    _onHistoryWindowMatched(metaWindow, actor, fromMap) {
        this._ensureFirstFrameListener(metaWindow, actor);

        if (isPastePawWindow(metaWindow)) {
            this._pidMatchedWindows.delete(metaWindow);
            this._clearPendingOpen();
            this._capturePreviousFocus();
        } else {
            this._pidMatchedWindows.add(metaWindow);
        }

        // Lock opacity to 0 and suppress Shell's map effect before `_mapWindow` runs.
        if (actor && !this._hasFirstFrame.has(metaWindow)) {
            this._lockOpacityZero(metaWindow, actor);
            Main.wm.skipNextEffect(actor);
        } else if (actor && fromMap) {
            Main.wm.skipNextEffect(actor);
        }

        if (isPastePawWindow(metaWindow) && this._hasFirstFrame.has(metaWindow))
            this._schedulePosition(metaWindow);
    }

    _lockOpacityZero(metaWindow, actor) {
        if (!actor)
            return;

        const existing = this._opacityLocks.get(metaWindow);
        if (existing) {
            if (existing.actor === actor) {
                if (actor.opacity !== 0)
                    actor.opacity = 0;
                return;
            }
            this._unlockOpacity(metaWindow);
        }

        const id = actor.connect('notify::opacity', () => {
            if (this._opacityLocks.has(metaWindow) && actor.opacity !== 0)
                actor.opacity = 0;
        });
        this._opacityLocks.set(metaWindow, {actor, id});
        actor.opacity = 0;
    }

    _unlockOpacity(metaWindow) {
        const lock = this._opacityLocks.get(metaWindow);
        if (!lock)
            return;

        this._opacityLocks.delete(metaWindow);
        lock.actor.disconnect(lock.id);
    }

    _untrackWindow(metaWindow, restoreVisibility) {
        this._cancelReveal(metaWindow);
        this._cancelPendingLater(metaWindow);
        this._unlockOpacity(metaWindow);
        this._pidMatchedWindows.delete(metaWindow);

        const actor = metaWindow.get_compositor_private();
        const firstFrameId = this._actorFirstFrameIds.get(metaWindow);
        if (firstFrameId) {
            actor?.disconnect(firstFrameId);
            this._actorFirstFrameIds.delete(metaWindow);
        }
        this._hasFirstFrame.delete(metaWindow);

        if (restoreVisibility && actor && isPastePawWindow(metaWindow))
            actor.opacity = 255;

        const ids = this._windowSignals.get(metaWindow);
        if (ids) {
            for (const id of ids)
                metaWindow.disconnect(id);
            this._windowSignals.delete(metaWindow);
        }
    }

    _cancelPendingLater(metaWindow) {
        const laterId = this._pendingLaterIds.get(metaWindow);
        if (laterId) {
            global.compositor.get_laters().remove(laterId);
            this._pendingLaterIds.delete(metaWindow);
        }
    }

    _schedulePosition(metaWindow) {
        if (this._pendingLaterIds.has(metaWindow))
            return;

        // Run atomically right before Clutter redraws the next frame.
        const laterId = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
            this._pendingLaterIds.delete(metaWindow);
            if (!isPastePawWindow(metaWindow))
                return GLib.SOURCE_REMOVE;
            if (!hasNonZeroBuffer(metaWindow)) {
                this._finishReveal(metaWindow, true);
                return GLib.SOURCE_REMOVE;
            }

            const {monitorIndex, targetRect} = getTargetPlacement();
            this._positionWindowAndReveal(metaWindow, monitorIndex, targetRect, /* activate */ true);
            return GLib.SOURCE_REMOVE;
        });
        this._pendingLaterIds.set(metaWindow, laterId);
    }

    _repositionAll() {
        for (const actor of global.get_window_actors()) {
            const metaWindow = actor.meta_window;
            if (isPastePawWindow(metaWindow) && hasNonZeroBuffer(metaWindow)) {
                const {monitorIndex, targetRect} = getTargetPlacement();
                this._positionWindowAndReveal(metaWindow, monitorIndex, targetRect, false);
            }
        }
    }

    _positionWindowAndReveal(metaWindow, monitorIndex, targetRect, activate) {
        if (!isPastePawWindow(metaWindow))
            return;

        const actor = metaWindow.get_compositor_private();
        if (metaWindow.maximized_horizontally || metaWindow.maximized_vertically)
            metaWindow.unmaximize();

        if (metaWindow.get_monitor() !== monitorIndex)
            metaWindow.move_to_monitor(monitorIndex);

        if (!metaWindow.is_above())
            metaWindow.make_above();

        if (windowMatchesTarget(metaWindow, targetRect)) {
            this._finishReveal(metaWindow, activate);
            return;
        }

        if (actor)
            this._lockOpacityZero(metaWindow, actor);

        this._cancelReveal(metaWindow);

        const state = {
            sizeId: 0,
            posId: 0,
            timeoutId: 0,
        };

        const checkAndReveal = () => {
            if (windowMatchesTarget(metaWindow, targetRect))
                this._finishReveal(metaWindow, activate);
        };

        state.sizeId = metaWindow.connect('size-changed', checkAndReveal);
        state.posId = metaWindow.connect('position-changed', checkAndReveal);
        state.timeoutId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, REVEAL_TIMEOUT_MS, () => {
            state.timeoutId = 0;
            this._finishReveal(metaWindow, activate);
            return GLib.SOURCE_REMOVE;
        });

        this._revealStates.set(metaWindow, state);

        metaWindow.move_resize_frame(
            false,
            targetRect.x,
            targetRect.y,
            targetRect.width,
            targetRect.height,
        );
    }

    _finishReveal(metaWindow, activate) {
        this._cancelReveal(metaWindow);
        this._unlockOpacity(metaWindow);

        const actor = metaWindow.get_compositor_private();
        if (actor)
            actor.opacity = 255;

        if (activate)
            Main.activateWindow(metaWindow, global.get_current_time());
    }

    _cancelReveal(metaWindow) {
        const state = this._revealStates.get(metaWindow);
        if (!state)
            return;

        if (state.sizeId)
            metaWindow.disconnect(state.sizeId);
        if (state.posId)
            metaWindow.disconnect(state.posId);
        if (state.timeoutId)
            GLib.source_remove(state.timeoutId);

        this._revealStates.delete(metaWindow);
    }
}

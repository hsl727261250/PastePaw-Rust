import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const PROTOCOL_VERSION = 1;

const DBUS_BUS_NAME = 'org.pastepaw.ShellHelper';
const DBUS_OBJECT_PATH = '/org/pastepaw/ShellHelper';
const DBUS_ERROR_PREFIX = 'org.pastepaw.ShellHelper.Error';

const ROOT_INTERFACE_XML = `
<node>
  <interface name="org.pastepaw.ShellHelper">
    <property name="ProtocolVersion" type="u" access="read"/>
  </interface>
</node>
`;

const CLIPBOARD_INTERFACE_XML = `
<node>
  <interface name="org.pastepaw.ShellHelper.Clipboard">
    <method name="GetCurrent">
      <arg type="t" direction="out" name="seq"/>
      <arg type="as" direction="out" name="mime_types"/>
      <arg type="s" direction="out" name="source_app"/>
      <arg type="u" direction="out" name="source_pid"/>
      <arg type="s" direction="out" name="owner_client"/>
      <arg type="s" direction="out" name="tag"/>
    </method>
    <method name="Read">
      <arg type="t" direction="in" name="seq"/>
      <arg type="s" direction="in" name="mime"/>
      <arg type="ay" direction="out" name="data"/>
    </method>
    <method name="SetContent">
      <arg type="s" direction="in" name="mime"/>
      <arg type="ay" direction="in" name="data"/>
      <arg type="a{sv}" direction="in" name="options"/>
      <arg type="t" direction="out" name="seq"/>
    </method>
    <signal name="ClipboardChanged">
      <arg type="t" name="seq"/>
      <arg type="as" name="mime_types"/>
      <arg type="s" name="source_app"/>
      <arg type="u" name="source_pid"/>
      <arg type="s" name="owner_client"/>
      <arg type="s" name="tag"/>
    </signal>
  </interface>
</node>
`;

const INPUT_INTERFACE_XML = `
<node>
  <interface name="org.pastepaw.ShellHelper.Input">
    <method name="SendPaste">
      <arg type="s" direction="in" name="mode"/>
      <arg type="u" direction="in" name="delay_ms"/>
    </method>
    <method name="SendKeys">
      <arg type="s" direction="in" name="chord"/>
      <arg type="u" direction="in" name="delay_ms"/>
    </method>
  </interface>
</node>
`;

const FOCUS_INTERFACE_XML = `
<node>
  <interface name="org.pastepaw.ShellHelper.Focus">
    <method name="GetFocusedApp">
      <arg type="s" direction="out" name="app_id"/>
      <arg type="u" direction="out" name="pid"/>
    </method>
    <method name="CapturePrevious"/>
    <method name="RestoreFocus"/>
  </interface>
</node>
`;

const WINDOW_DOCK_INTERFACE_XML = `
<node>
  <interface name="org.pastepaw.ShellHelper.WindowDock">
    <method name="RegisterWindow">
      <arg type="s" direction="in" name="app_id"/>
      <arg type="i" direction="in" name="height"/>
      <arg type="s" direction="in" name="edge"/>
    </method>
    <method name="UnregisterWindow">
      <arg type="s" direction="in" name="app_id"/>
    </method>
    <method name="PrepareOpen">
      <arg type="s" direction="in" name="app_id"/>
      <arg type="u" direction="in" name="pid"/>
      <arg type="i" direction="out" name="x"/>
      <arg type="i" direction="out" name="y"/>
      <arg type="i" direction="out" name="width"/>
      <arg type="i" direction="out" name="height"/>
    </method>
  </interface>
</node>
`;

const HOTKEY_INTERFACE_XML = `
<node>
  <interface name="org.pastepaw.ShellHelper.Hotkey">
    <method name="RegisterHotkey">
      <arg type="s" direction="in" name="accelerator"/>
      <arg type="b" direction="in" name="steal_system_binding"/>
    </method>
    <method name="UnregisterHotkey">
      <arg type="s" direction="in" name="accelerator"/>
    </method>
    <method name="GetHotkeyStatus">
      <arg type="s" direction="in" name="accelerator"/>
      <arg type="s" direction="out" name="status"/>
    </method>
    <signal name="HotkeyActivated">
      <arg type="s" name="accelerator"/>
    </signal>
    <signal name="HotkeyStatusChanged">
      <arg type="s" name="accelerator"/>
      <arg type="s" name="status"/>
    </signal>
  </interface>
</node>
`;

const KEYBINDING_SCHEMAS = [
    'org.gnome.shell.keybindings',
    'org.gnome.desktop.wm.keybindings',
    'org.gnome.mutter.keybindings',
    'org.gnome.mutter.wayland.keybindings',
    'org.gnome.settings-daemon.plugins.media-keys',
];
const MEDIA_KEYS_SCHEMA = 'org.gnome.settings-daemon.plugins.media-keys';
const CUSTOM_KEYBINDINGS_KEY = 'custom-keybindings';
const CUSTOM_KEYBINDING_SCHEMA = 'org.gnome.settings-daemon.plugins.media-keys.custom-keybinding';
const STRV_VARIANT_TYPE = new GLib.VariantType('as');
const AY_VARIANT_TYPE = new GLib.VariantType('ay');

const PENDING_OPEN_TIMEOUT_MS = 2000;
const RESTORE_TIMEOUT_MS = 150;
const REVEAL_TIMEOUT_MS = 200;
const HOTKEY_GRAB_RETRY_MS = 25;
const HOTKEY_GRAB_MAX_RETRIES = 12;
const RECT_TOLERANCE_PX = 2;

const VALID_PASTE_MODES = new Set(['auto', 'ctrl_v', 'ctrl_shift_v', 'shift_insert']);
const VALID_DOCK_EDGES = new Set(['bottom', 'top']);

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

const MODIFIER_KEYVALS = new Map([
    ['ctrl', Clutter.KEY_Control_L],
    ['control', Clutter.KEY_Control_L],
    ['primary', Clutter.KEY_Control_L],
    ['control_l', Clutter.KEY_Control_L],
    ['control_r', Clutter.KEY_Control_R],
    ['shift', Clutter.KEY_Shift_L],
    ['shift_l', Clutter.KEY_Shift_L],
    ['shift_r', Clutter.KEY_Shift_R],
    ['alt', Clutter.KEY_Alt_L],
    ['mod1', Clutter.KEY_Alt_L],
    ['alt_l', Clutter.KEY_Alt_L],
    ['alt_r', Clutter.KEY_Alt_R],
    ['super', Clutter.KEY_Super_L],
    ['meta', Clutter.KEY_Super_L],
    ['mod4', Clutter.KEY_Super_L],
    ['super_l', Clutter.KEY_Super_L],
    ['super_r', Clutter.KEY_Super_R],
]);

const NAMED_KEYVALS = new Map([
    ['insert', Clutter.KEY_Insert],
    ['ins', Clutter.KEY_Insert],
    ['enter', Clutter.KEY_Return],
    ['return', Clutter.KEY_Return],
    ['escape', Clutter.KEY_Escape],
    ['esc', Clutter.KEY_Escape],
    ['tab', Clutter.KEY_Tab],
    ['backspace', Clutter.KEY_BackSpace],
    ['delete', Clutter.KEY_Delete],
    ['del', Clutter.KEY_Delete],
    ['space', Clutter.KEY_space],
    ['home', Clutter.KEY_Home],
    ['end', Clutter.KEY_End],
    ['page_up', Clutter.KEY_Page_Up],
    ['pageup', Clutter.KEY_Page_Up],
    ['page_down', Clutter.KEY_Page_Down],
    ['pagedown', Clutter.KEY_Page_Down],
    ['left', Clutter.KEY_Left],
    ['right', Clutter.KEY_Right],
    ['up', Clutter.KEY_Up],
    ['down', Clutter.KEY_Down],
]);

function getWindowAppId(metaWindow) {
    if (!metaWindow)
        return '';
    return (
        metaWindow.get_wm_class() ||
        metaWindow.get_wm_class_instance() ||
        metaWindow.get_gtk_application_id?.() ||
        ''
    );
}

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

function getActiveWorkArea() {
    const monitorIndex = global.display.get_current_monitor();
    const workArea = Main.layoutManager.getWorkAreaForMonitor(monitorIndex);
    return {monitorIndex, workArea};
}

function getTargetPlacement(rule) {
    const {monitorIndex, workArea} = getActiveWorkArea();
    const y = rule.edge === 'top'
        ? workArea.y
        : workArea.y + workArea.height - rule.height;
    const targetRect = {
        x: workArea.x,
        y,
        width: workArea.width,
        height: rule.height,
    };
    return {monitorIndex, workArea, targetRect};
}

function removeConflictingHotkeyBindings(accelerator) {
    const target = accelerator.toLowerCase();
    const schemaSource = Gio.SettingsSchemaSource.get_default();
    if (!schemaSource)
        return false;

    let removedAny = false;
    let customPaths = [];

    for (const schemaId of KEYBINDING_SCHEMAS) {
        const schema = schemaSource.lookup(schemaId, true);
        if (!schema)
            continue;

        const settings = new Gio.Settings({settings_schema: schema});
        if (schemaId === MEDIA_KEYS_SCHEMA && schema.has_key(CUSTOM_KEYBINDINGS_KEY))
            customPaths = settings.get_strv(CUSTOM_KEYBINDINGS_KEY);

        for (const key of schema.list_keys()) {
            if (!schema.get_key(key).get_value_type().equal(STRV_VARIANT_TYPE))
                continue;

            const current = settings.get_strv(key);
            const filtered = current.filter(binding => binding.toLowerCase() !== target);
            if (filtered.length !== current.length) {
                settings.set_strv(key, filtered);
                removedAny = true;
            }
        }
    }

    const customSchema = schemaSource.lookup(CUSTOM_KEYBINDING_SCHEMA, true);
    if (customSchema) {
        for (const path of customPaths) {
            const customSettings = new Gio.Settings({settings_schema: customSchema, path});
            if (customSettings.get_string('binding').toLowerCase() === target) {
                customSettings.set_string('binding', '');
                removedAny = true;
            }
        }
    }

    return removedAny;
}

function lookupKeyval(token) {
    const lower = token.toLowerCase();
    if (NAMED_KEYVALS.has(lower))
        return NAMED_KEYVALS.get(lower);

    const exact = Clutter[`KEY_${token}`];
    if (typeof exact === 'number')
        return exact;

    if (token.length === 1) {
        const code = token.charCodeAt(0);
        if (code >= 0x20 && code <= 0x7e)
            return code;
    }

    const upperFirst = token.length > 0
        ? token[0].toUpperCase() + token.slice(1).toLowerCase()
        : '';
    const normalized = Clutter[`KEY_${upperFirst}`];
    if (typeof normalized === 'number')
        return normalized;

    const upper = Clutter[`KEY_${token.toUpperCase()}`];
    if (typeof upper === 'number')
        return upper;

    return 0;
}

function parseKeyChord(chord) {
    if (typeof chord !== 'string')
        return null;
    const trimmed = chord.trim();
    if (!trimmed)
        return null;

    // Support both GTK-style (`<Control><Shift>v`) and `+`-separated (`Ctrl+Shift+V`).
    const rawTokens = [];
    let rest = trimmed;
    while (rest.startsWith('<')) {
        const end = rest.indexOf('>');
        if (end <= 1)
            return null;
        rawTokens.push(rest.slice(1, end).trim());
        rest = rest.slice(end + 1).trim();
    }

    if (rawTokens.length > 0) {
        if (!rest)
            return null;
        rawTokens.push(rest);
    } else {
        for (const part of trimmed.split('+')) {
            const p = part.trim();
            if (!p)
                return null;
            rawTokens.push(p);
        }
    }

    if (rawTokens.length === 0)
        return null;

    const modifiers = [];
    for (let i = 0; i < rawTokens.length - 1; i++) {
        const modKeyval = MODIFIER_KEYVALS.get(rawTokens[i].toLowerCase());
        if (!modKeyval)
            return null;
        modifiers.push(modKeyval);
    }

    const keyToken = rawTokens[rawTokens.length - 1];
    const keyval = lookupKeyval(keyToken);
    if (!keyval)
        return null;

    return {modifiers, keyval};
}

function extractStringOption(options, key) {
    if (!options || !Object.prototype.hasOwnProperty.call(options, key))
        return '';
    const value = options[key];
    if (value instanceof GLib.Variant) {
        const unpacked = value.deepUnpack();
        return typeof unpacked === 'string' ? unpacked : '';
    }
    return typeof value === 'string' ? value : '';
}

function dbusError(name) {
    return `${DBUS_ERROR_PREFIX}.${name}`;
}

class RootService {
    get ProtocolVersion() {
        return PROTOCOL_VERSION;
    }
}

class ClipboardService {
    constructor(extension) {
        this._extension = extension;
    }

    GetCurrent() {
        const meta = this._extension._getCurrentClipboardMeta();
        return [
            meta.seq,
            meta.mimeTypes,
            meta.sourceApp,
            meta.sourcePid,
            meta.ownerClient,
            meta.tag,
        ];
    }

    ReadAsync(params, invocation) {
        const [seqRaw, mime] = params;
        const seq = Number(seqRaw);
        this._extension._readClipboard(seq, mime, invocation);
    }

    SetContentAsync(params, invocation) {
        const [mime, data, options] = params;
        this._extension._setClipboard(mime, data, options, invocation);
    }
}

class InputService {
    constructor(extension) {
        this._extension = extension;
    }

    SendPasteAsync(params, invocation) {
        const [mode, delayMsRaw] = params;
        if (!VALID_PASTE_MODES.has(mode)) {
            invocation.return_dbus_error(
                dbusError('InvalidArgument'),
                `Unsupported paste mode: ${mode}`,
            );
            return;
        }
        const delayMs = Math.max(0, Number(delayMsRaw) || 0);
        this._extension._scheduleInput({kind: 'paste', mode}, delayMs);
        invocation.return_value(null);
    }

    SendKeysAsync(params, invocation) {
        const [chord, delayMsRaw] = params;
        const parsed = parseKeyChord(chord);
        if (!parsed) {
            invocation.return_dbus_error(
                dbusError('InvalidArgument'),
                `Invalid key chord: ${chord}`,
            );
            return;
        }
        const delayMs = Math.max(0, Number(delayMsRaw) || 0);
        this._extension._scheduleInput({kind: 'keys', parsed}, delayMs);
        invocation.return_value(null);
    }
}

class FocusService {
    constructor(extension) {
        this._extension = extension;
    }

    GetFocusedApp() {
        return this._extension._getFocusedApp();
    }

    CapturePrevious() {
        this._extension._capturePreviousFocus();
    }

    RestoreFocus() {
        this._extension._requestRestoreFocus();
    }
}

class WindowDockService {
    constructor(extension) {
        this._extension = extension;
    }

    RegisterWindowAsync(params, invocation) {
        const [appId, heightRaw, edge] = params;
        const trimmedAppId = typeof appId === 'string' ? appId.trim() : '';
        const height = Number(heightRaw);
        if (!trimmedAppId || !Number.isFinite(height) || height <= 0 || !VALID_DOCK_EDGES.has(edge)) {
            invocation.return_dbus_error(
                dbusError('InvalidArgument'),
                'RegisterWindow requires non-empty app_id, height > 0, and edge in {bottom, top}',
            );
            return;
        }
        this._extension._registerDockWindow(trimmedAppId, Math.round(height), edge);
        invocation.return_value(null);
    }

    UnregisterWindow(appId) {
        if (typeof appId === 'string')
            this._extension._unregisterDockWindow(appId);
    }

    PrepareOpenAsync(params, invocation) {
        const [appId, pidRaw] = params;
        const trimmedAppId = typeof appId === 'string' ? appId.trim() : '';
        if (!trimmedAppId) {
            invocation.return_dbus_error(
                dbusError('InvalidArgument'),
                'PrepareOpen requires non-empty app_id',
            );
            return;
        }
        const workArea = this._extension._prepareOpen(trimmedAppId, Number(pidRaw) || 0);
        invocation.return_value(
            new GLib.Variant('(iiii)', [workArea.x, workArea.y, workArea.width, workArea.height]),
        );
    }
}

class HotkeyService {
    constructor(extension) {
        this._extension = extension;
    }

    RegisterHotkeyAsync(params, invocation) {
        const [accelerator, stealSystemBinding] = params;
        const trimmed = typeof accelerator === 'string' ? accelerator.trim() : '';
        if (!trimmed) {
            invocation.return_dbus_error(
                dbusError('InvalidArgument'),
                'RegisterHotkey requires non-empty accelerator',
            );
            return;
        }
        this._extension._registerHotkey(trimmed, Boolean(stealSystemBinding));
        invocation.return_value(null);
    }

    UnregisterHotkey(accelerator) {
        if (typeof accelerator === 'string')
            this._extension._unregisterHotkey(accelerator, true);
    }

    GetHotkeyStatus(accelerator) {
        const trimmed = typeof accelerator === 'string' ? accelerator.trim() : '';
        if (!trimmed)
            return 'occupied';
        return this._extension._getHotkeyStatus(trimmed);
    }
}

export default class PastePawShellHelperExtension extends Extension {
    enable() {
        this._dockRules = new Map();
        this._windowSignals = new Map();
        this._actorFirstFrameIds = new Map();
        this._hasFirstFrame = new Set();
        this._pendingLaterIds = new Map();
        this._revealStates = new Map();
        this._opacityLocks = new Map();
        this._pidMatchedWindows = new Map();

        this._pendingOpen = null;
        this._pendingRestore = null;
        this._pendingInputAfterRestore = null;
        this._previousFocusWindow = null;
        this._previousFocusUnmanagedId = 0;

        this._hotkeys = new Map();
        this._hotkeySignalId = global.display.connect(
            'accelerator-activated',
            (_display, action) => this._onAcceleratorActivated(action),
        );

        this._virtualKeyboard = null;
        this._inputTimeoutId = 0;

        this._selection = global.display.get_selection();
        this._selectionChangedId = 0;
        this._clipboardSeq = 0;
        this._currentClipboardMeta = {
            seq: 0,
            mimeTypes: [],
            sourceApp: '',
            sourcePid: 0,
            ownerClient: '',
            tag: '',
        };
        this._pendingOwnedMeta = null;
        this._readCancellables = new Set();

        this._createdId = global.display.connect(
            'window-created',
            (_display, metaWindow) => this._trackWindow(metaWindow),
        );

        this._mapId = global.window_manager.connect(
            'map',
            (_wm, actor) => {
                const metaWindow = actor?.meta_window;
                this._trackWindow(metaWindow);
                const rule = this._matchCandidateRule(metaWindow);
                if (rule)
                    this._onDockWindowMatched(metaWindow, actor, rule, /* fromMap */ true);
            },
        );

        this._monitorsChangedId = Main.layoutManager.connect(
            'monitors-changed',
            () => this._repositionAll(),
        );

        for (const actor of global.get_window_actors())
            this._trackWindow(actor.meta_window);

        this._exportDbus();
        this._selectionChangedId = this._selection.connect(
            'owner-changed',
            (_selection, selectionType, source) =>
                this._onSelectionOwnerChanged(selectionType, source),
        );
    }

    disable() {
        this._cancelReadTransfers();
        if (this._selection && this._selectionChangedId) {
            this._selection.disconnect(this._selectionChangedId);
            this._selectionChangedId = 0;
        }
        this._selection = null;
        this._pendingOwnedMeta = null;

        this._cancelPendingInput();
        this._cancelPendingRestore();
        this._virtualKeyboard = null;

        this._releaseAllHotkeys();
        if (this._hotkeySignalId) {
            global.display.disconnect(this._hotkeySignalId);
            this._hotkeySignalId = 0;
        }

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
        this._dockRules.clear();
    }

    _exportDbus() {
        const specs = [
            ['root', ROOT_INTERFACE_XML, new RootService()],
            ['clipboard', CLIPBOARD_INTERFACE_XML, new ClipboardService(this)],
            ['input', INPUT_INTERFACE_XML, new InputService(this)],
            ['focus', FOCUS_INTERFACE_XML, new FocusService(this)],
            ['windowDock', WINDOW_DOCK_INTERFACE_XML, new WindowDockService(this)],
            ['hotkey', HOTKEY_INTERFACE_XML, new HotkeyService(this)],
        ];

        this._exported = {};
        for (const [key, xml, impl] of specs) {
            const exported = Gio.DBusExportedObject.wrapJSObject(xml, impl);
            exported.export(Gio.DBus.session, DBUS_OBJECT_PATH);
            this._exported[key] = exported;
        }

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
        if (this._exported) {
            for (const exported of Object.values(this._exported))
                exported.unexport();
            this._exported = null;
        }
    }

    // --- Hotkey ---

    _registerHotkey(accelerator, stealSystemBinding) {
        const key = accelerator.toLowerCase();
        this._unregisterHotkey(accelerator, false);

        const entry = {
            key,
            accelerator,
            actionId: 0,
            bindingName: null,
            retryId: 0,
            stealSystemBinding,
            status: 'checking',
        };
        this._hotkeys.set(key, entry);

        const removedBinding = stealSystemBinding
            ? removeConflictingHotkeyBindings(accelerator)
            : false;

        if (this._tryGrabHotkey(entry)) {
            this._setHotkeyStatus(entry, 'bound');
            return;
        }

        if (!removedBinding) {
            this._setHotkeyStatus(entry, 'occupied');
            console.warn(`pastepaw-rust@local: failed to grab ${accelerator}`);
            return;
        }

        this._setHotkeyStatus(entry, 'checking');

        // Mutter queues META_PREF_KEYBINDINGS reloads at G_PRIORITY_DEFAULT_IDLE + 10 (210),
        // so try first at GLib.PRIORITY_LOW (300) right after the reload idle runs.
        this._scheduleHotkeyGrabRetry(entry, 0, /* useIdle */ true);
    }

    _unregisterHotkey(accelerator, emitStatus = true) {
        const key = accelerator.toLowerCase();
        const entry = this._hotkeys.get(key);
        if (!entry)
            return;
        this._hotkeys.delete(key);
        this._releaseHotkeyEntry(entry);
        if (emitStatus)
            this._emitHotkeyStatus(entry.accelerator, 'occupied');
    }

    _getHotkeyStatus(accelerator) {
        const entry = this._hotkeys.get(accelerator.toLowerCase());
        if (!entry)
            return 'occupied';
        if (entry.actionId !== 0)
            return 'bound';
        if (entry.retryId !== 0)
            return 'checking';
        return entry.status || 'occupied';
    }

    _setHotkeyStatus(entry, status) {
        entry.status = status;
        this._emitHotkeyStatus(entry.accelerator, status);
    }

    _emitHotkeyStatus(accelerator, status) {
        const hotkeyExport = this._exported?.hotkey;
        if (!hotkeyExport)
            return;
        hotkeyExport.emit_signal(
            'HotkeyStatusChanged',
            new GLib.Variant('(ss)', [accelerator, status]),
        );
    }

    _releaseAllHotkeys() {
        for (const entry of this._hotkeys.values())
            this._releaseHotkeyEntry(entry);
        this._hotkeys.clear();
    }

    _releaseHotkeyEntry(entry) {
        if (entry.retryId) {
            GLib.source_remove(entry.retryId);
            entry.retryId = 0;
        }
        if (entry.bindingName) {
            Main.wm.allowKeybinding(entry.bindingName, Shell.ActionMode.NONE);
            entry.bindingName = null;
        }
        if (entry.actionId) {
            global.display.ungrab_accelerator(entry.actionId);
            entry.actionId = 0;
        }
    }

    _tryGrabHotkey(entry) {
        const actionId = global.display.grab_accelerator(
            entry.accelerator,
            Meta.KeyBindingFlags.IGNORE_AUTOREPEAT,
        );
        if (actionId === Meta.KeyBindingAction.NONE)
            return false;

        entry.actionId = actionId;
        entry.bindingName = Meta.external_binding_name_for_action(actionId);
        Main.wm.allowKeybinding(entry.bindingName, Shell.ActionMode.NORMAL);
        return true;
    }

    _scheduleHotkeyGrabRetry(entry, attempt, useIdle) {
        const onRetry = () => {
            entry.retryId = 0;
            if (this._hotkeys.get(entry.key) !== entry)
                return GLib.SOURCE_REMOVE;
            if (this._tryGrabHotkey(entry)) {
                this._setHotkeyStatus(entry, 'bound');
                return GLib.SOURCE_REMOVE;
            }
            if (attempt >= HOTKEY_GRAB_MAX_RETRIES) {
                this._setHotkeyStatus(entry, 'occupied');
                console.warn(`pastepaw-rust@local: failed to grab ${entry.accelerator}`);
                return GLib.SOURCE_REMOVE;
            }
            this._scheduleHotkeyGrabRetry(entry, attempt + 1, /* useIdle */ false);
            return GLib.SOURCE_REMOVE;
        };

        entry.retryId = useIdle
            ? GLib.idle_add(GLib.PRIORITY_LOW, onRetry)
            : GLib.timeout_add(GLib.PRIORITY_DEFAULT, HOTKEY_GRAB_RETRY_MS, onRetry);
    }

    _onAcceleratorActivated(action) {
        const hotkeyExport = this._exported?.hotkey;
        if (!hotkeyExport)
            return;

        for (const entry of this._hotkeys.values()) {
            if (entry.actionId === action) {
                hotkeyExport.emit_signal(
                    'HotkeyActivated',
                    new GLib.Variant('(s)', [entry.accelerator]),
                );
                return;
            }
        }
    }

    // --- Clipboard ---

    _cancelReadTransfers() {
        for (const cancellable of this._readCancellables)
            cancellable.cancel();
        this._readCancellables.clear();
    }

    _getCurrentClipboardMeta() {
        if (this._currentClipboardMeta.seq === 0 && this._selection) {
            const mimeTypes = this._selection.get_mimetypes(Meta.SelectionType.SELECTION_CLIPBOARD) ?? [];
            if (mimeTypes.length > 0) {
                this._clipboardSeq += 1;
                this._currentClipboardMeta = {
                    seq: this._clipboardSeq,
                    mimeTypes,
                    sourceApp: '',
                    sourcePid: 0,
                    ownerClient: '',
                    tag: '',
                };
            }
        }
        return this._currentClipboardMeta;
    }

    _emitClipboardChanged(meta) {
        const clipboardExport = this._exported?.clipboard;
        if (!clipboardExport)
            return;

        clipboardExport.emit_signal(
            'ClipboardChanged',
            new GLib.Variant('(tassuss)', [
                meta.seq,
                meta.mimeTypes,
                meta.sourceApp,
                meta.sourcePid,
                meta.ownerClient,
                meta.tag,
            ]),
        );
    }

    _onSelectionOwnerChanged(selectionType, source) {
        if (selectionType !== Meta.SelectionType.SELECTION_CLIPBOARD)
            return;

        this._cancelReadTransfers();

        if (!source) {
            this._pendingOwnedMeta = null;
            this._clipboardSeq += 1;
            const meta = {
                seq: this._clipboardSeq,
                mimeTypes: [],
                sourceApp: '',
                sourcePid: 0,
                ownerClient: '',
                tag: '',
            };
            this._currentClipboardMeta = meta;
            this._emitClipboardChanged(meta);
            return;
        }

        if (this._pendingOwnedMeta && source === this._pendingOwnedMeta.source) {
            const owned = this._pendingOwnedMeta;
            this._pendingOwnedMeta = null;
            const mimeTypes = this._selection?.get_mimetypes(Meta.SelectionType.SELECTION_CLIPBOARD) ?? [];
            const meta = {
                seq: owned.seq,
                mimeTypes: mimeTypes.length > 0 ? mimeTypes : [owned.mime],
                sourceApp: '',
                sourcePid: 0,
                ownerClient: owned.ownerClient,
                tag: owned.tag,
            };
            this._currentClipboardMeta = meta;
            this._emitClipboardChanged(meta);
            return;
        }

        this._pendingOwnedMeta = null;
        this._clipboardSeq += 1;
        const focused = global.display.focus_window;
        const mimeTypes = this._selection?.get_mimetypes(Meta.SelectionType.SELECTION_CLIPBOARD) ?? [];
        const meta = {
            seq: this._clipboardSeq,
            mimeTypes,
            sourceApp: getWindowAppId(focused),
            sourcePid: focused?.get_pid?.() ?? 0,
            ownerClient: '',
            tag: '',
        };
        this._currentClipboardMeta = meta;
        this._emitClipboardChanged(meta);
    }

    _readClipboard(seq, mime, invocation) {
        if (!this._selection || seq <= 0 || seq !== this._clipboardSeq) {
            invocation.return_dbus_error(
                dbusError('StaleSelection'),
                `Selection seq ${seq} is no longer current (current=${this._clipboardSeq})`,
            );
            return;
        }

        const mimeTypes = this._selection.get_mimetypes(Meta.SelectionType.SELECTION_CLIPBOARD) ?? [];
        if (!mime || !mimeTypes.includes(mime)) {
            invocation.return_dbus_error(
                dbusError('MimeUnavailable'),
                `MIME type unavailable for seq ${seq}: ${mime}`,
            );
            return;
        }

        const cancellable = new Gio.Cancellable();
        this._readCancellables.add(cancellable);
        const outputStream = Gio.MemoryOutputStream.new_resizable();
        this._selection.transfer_async(
            Meta.SelectionType.SELECTION_CLIPBOARD,
            mime,
            -1,
            outputStream,
            cancellable,
            (sel, res) => {
                this._readCancellables.delete(cancellable);
                let bytes;
                try {
                    sel.transfer_finish(res);
                    outputStream.close(null);
                    bytes = outputStream.steal_as_bytes();
                } catch (e) {
                    if (
                        e.matches?.(Gio.IOErrorEnum, Gio.IOErrorEnum.CANCELLED) ||
                        this._clipboardSeq !== seq
                    ) {
                        invocation.return_dbus_error(
                            dbusError('StaleSelection'),
                            `Selection seq ${seq} changed during transfer`,
                        );
                        return;
                    }
                    invocation.return_dbus_error(
                        dbusError('TransferFailed'),
                        e.message ?? String(e),
                    );
                    return;
                }

                if (this._clipboardSeq !== seq) {
                    invocation.return_dbus_error(
                        dbusError('StaleSelection'),
                        `Selection seq ${seq} changed after transfer`,
                    );
                    return;
                }

                invocation.return_value(
                    GLib.Variant.new_tuple([
                        GLib.Variant.new_from_bytes(AY_VARIANT_TYPE, bytes, true),
                    ]),
                );
            },
        );
    }

    _setClipboard(mime, data, options, invocation) {
        if (!this._selection) {
            invocation.return_dbus_error(
                dbusError('Unavailable'),
                'Selection manager unavailable',
            );
            return;
        }

        const trimmedMime = typeof mime === 'string' ? mime.trim() : '';
        if (!trimmedMime) {
            invocation.return_dbus_error(
                dbusError('InvalidArgument'),
                'SetContent requires non-empty mime',
            );
            return;
        }

        let bytes;
        if (data instanceof GLib.Bytes) {
            bytes = data;
        } else if (data instanceof Uint8Array) {
            bytes = GLib.Bytes.new(data);
        } else if (ArrayBuffer.isView(data)) {
            bytes = GLib.Bytes.new(new Uint8Array(data.buffer, data.byteOffset, data.byteLength));
        } else {
            invocation.return_dbus_error(
                dbusError('InvalidArgument'),
                'SetContent payload must be a byte array',
            );
            return;
        }

        const explicitClient = extractStringOption(options, 'client_id');
        const ownerClient = explicitClient || invocation.get_sender() || '';
        const tag = extractStringOption(options, 'tag');

        const seq = ++this._clipboardSeq;
        const source = Meta.SelectionSourceMemory.new(trimmedMime, bytes);
        const pending = {seq, mime: trimmedMime, source, ownerClient, tag};
        this._pendingOwnedMeta = pending;

        try {
            this._selection.set_owner(Meta.SelectionType.SELECTION_CLIPBOARD, source);
        } catch (e) {
            if (this._pendingOwnedMeta === pending)
                this._pendingOwnedMeta = null;
            invocation.return_dbus_error(
                dbusError('SetOwnerFailed'),
                e.message ?? String(e),
            );
            return;
        }

        // If owner-changed is delivered asynchronously, expose the new seq immediately
        // so callers invoking GetCurrent/Read right after SetContent see consistent state.
        if (this._pendingOwnedMeta === pending) {
            this._currentClipboardMeta = {
                seq,
                mimeTypes: [trimmedMime],
                sourceApp: '',
                sourcePid: 0,
                ownerClient,
                tag,
            };
        }

        invocation.return_value(new GLib.Variant('(t)', [seq]));
    }

    // --- Focus ---

    _getFocusedApp() {
        const focused = global.display.focus_window;
        if (!focused)
            return ['', 0];
        return [getWindowAppId(focused), focused.get_pid?.() ?? 0];
    }

    _capturePreviousFocus() {
        const focused = global.display.focus_window;
        if (!focused || this._matchRegisteredRule(focused))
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

    _findOpenDockWindow() {
        for (const actor of global.get_window_actors()) {
            const metaWindow = actor?.meta_window;
            if (this._matchRegisteredRule(metaWindow))
                return metaWindow;
        }
        return null;
    }

    _cancelPendingRestore() {
        this._pendingInputAfterRestore = null;
        const pending = this._pendingRestore;
        if (!pending)
            return;
        this._pendingRestore = null;
        if (pending.unmanagedId)
            pending.window.disconnect(pending.unmanagedId);
        if (pending.timeoutId)
            GLib.source_remove(pending.timeoutId);
    }

    // Defer activating the previous window until any open registered dock window is
    // unmanaged before injecting paste/key events.
    _requestRestoreFocus() {
        this._cancelPendingRestore();

        const openDock = this._findOpenDockWindow();
        if (!openDock) {
            this._restorePreviousFocus();
            return;
        }

        const pending = {
            window: openDock,
            unmanagedId: 0,
            timeoutId: 0,
        };
        const finish = () => {
            if (this._pendingRestore !== pending)
                return;
            const queuedInput = this._pendingInputAfterRestore;
            this._cancelPendingRestore();
            this._restorePreviousFocus();
            if (queuedInput)
                this._startInputTimer(queuedInput.action, queuedInput.delayMs);
        };

        pending.unmanagedId = openDock.connect('unmanaged', finish);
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
        if (currentFocus && !this._matchRegisteredRule(currentFocus))
            return;

        Main.activateWindow(prev, global.get_current_time());
    }

    // --- Input ---

    _cancelPendingInput() {
        this._pendingInputAfterRestore = null;
        if (this._inputTimeoutId) {
            GLib.source_remove(this._inputTimeoutId);
            this._inputTimeoutId = 0;
        }
    }

    _scheduleInput(action, delayMs) {
        this._cancelPendingInput();
        if (this._pendingRestore) {
            this._pendingInputAfterRestore = {action, delayMs};
            return;
        }
        this._startInputTimer(action, delayMs);
    }

    _startInputTimer(action, delayMs) {
        if (this._inputTimeoutId) {
            GLib.source_remove(this._inputTimeoutId);
            this._inputTimeoutId = 0;
        }
        this._inputTimeoutId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, delayMs, () => {
            this._inputTimeoutId = 0;
            this._executeInput(action);
            return GLib.SOURCE_REMOVE;
        });
    }

    _ensureVirtualKeyboard() {
        if (!this._virtualKeyboard) {
            const seat = Clutter.get_default_backend().get_default_seat();
            this._virtualKeyboard = seat.create_virtual_device(
                Clutter.InputDeviceType.KEYBOARD_DEVICE,
            );
        }
        return this._virtualKeyboard;
    }

    _emitChord(modifiers, keyval) {
        const keyboard = this._ensureVirtualKeyboard();
        let ts = GLib.get_monotonic_time();
        for (const mod of modifiers)
            keyboard.notify_keyval(ts++, mod, Clutter.KeyState.PRESSED);
        keyboard.notify_keyval(ts++, keyval, Clutter.KeyState.PRESSED);
        keyboard.notify_keyval(ts++, keyval, Clutter.KeyState.RELEASED);
        for (let i = modifiers.length - 1; i >= 0; i--)
            keyboard.notify_keyval(ts++, modifiers[i], Clutter.KeyState.RELEASED);
    }

    _executeInput(action) {
        if (action.kind === 'keys') {
            this._emitChord(action.parsed.modifiers, action.parsed.keyval);
            return;
        }

        const mode = action.mode;
        if (mode === 'ctrl_v') {
            this._emitChord([Clutter.KEY_Control_L], Clutter.KEY_V);
        } else if (mode === 'ctrl_shift_v') {
            this._emitChord([Clutter.KEY_Control_L, Clutter.KEY_Shift_L], Clutter.KEY_V);
        } else if (mode === 'shift_insert') {
            this._emitChord([Clutter.KEY_Shift_L], Clutter.KEY_Insert);
        } else if (isTerminalWindow(global.display.focus_window)) {
            this._emitChord([Clutter.KEY_Control_L, Clutter.KEY_Shift_L], Clutter.KEY_V);
        } else {
            this._emitChord([Clutter.KEY_Shift_L], Clutter.KEY_Insert);
        }
    }

    // --- WindowDock ---

    _registerDockWindow(appId, height, edge) {
        const key = appId.toLowerCase();
        const rule = {appId, key, height, edge};
        this._dockRules.set(key, rule);

        for (const actor of global.get_window_actors()) {
            const metaWindow = actor?.meta_window;
            this._trackWindow(metaWindow);
            if (this._matchRegisteredRule(metaWindow)?.key === key && hasNonZeroBuffer(metaWindow))
                this._schedulePosition(metaWindow);
        }
    }

    _unregisterDockWindow(appId) {
        const key = appId.toLowerCase();
        this._dockRules.delete(key);

        if (this._pendingOpen?.appIdLower === key)
            this._clearPendingOpen();

        for (const [metaWindow, matchedKey] of [...this._pidMatchedWindows.entries()]) {
            if (matchedKey === key) {
                this._pidMatchedWindows.delete(metaWindow);
                this._releaseNonDockWindow(metaWindow);
            }
        }
    }

    _prepareOpen(appId, pid) {
        this._cancelPendingRestore();
        this._capturePreviousFocus();
        this._clearPendingOpen();

        const appIdLower = appId.toLowerCase();
        if (pid > 0 && this._dockRules.has(appIdLower)) {
            const timeoutId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, PENDING_OPEN_TIMEOUT_MS, () => {
                this._pendingOpen = null;
                return GLib.SOURCE_REMOVE;
            });
            this._pendingOpen = {appIdLower, pid, timeoutId};
        }

        const {workArea} = getActiveWorkArea();
        return workArea;
    }

    _clearPendingOpen() {
        if (!this._pendingOpen)
            return;
        if (this._pendingOpen.timeoutId)
            GLib.source_remove(this._pendingOpen.timeoutId);
        this._pendingOpen = null;
    }

    _matchRegisteredRule(metaWindow) {
        if (!metaWindow || metaWindow.get_window_type() !== Meta.WindowType.NORMAL)
            return null;

        const wmClass = (metaWindow.get_wm_class() ?? '').toLowerCase();
        if (wmClass && this._dockRules.has(wmClass))
            return this._dockRules.get(wmClass);

        const wmInstance = (metaWindow.get_wm_class_instance() ?? '').toLowerCase();
        if (wmInstance && this._dockRules.has(wmInstance))
            return this._dockRules.get(wmInstance);

        return null;
    }

    _matchCandidateRule(metaWindow) {
        if (!metaWindow || metaWindow.get_window_type() !== Meta.WindowType.NORMAL)
            return null;

        const registered = this._matchRegisteredRule(metaWindow);
        if (registered)
            return registered;

        const pidRuleKey = this._pidMatchedWindows.get(metaWindow);
        if (pidRuleKey && !hasAnyWmClass(metaWindow))
            return this._dockRules.get(pidRuleKey) ?? null;

        if (
            this._pendingOpen &&
            !hasAnyWmClass(metaWindow) &&
            metaWindow.get_pid() === this._pendingOpen.pid
        ) {
            return this._dockRules.get(this._pendingOpen.appIdLower) ?? null;
        }

        return null;
    }

    _trackWindow(metaWindow) {
        if (!metaWindow || this._windowSignals.has(metaWindow))
            return;

        const ids = [
            metaWindow.connect('notify::wm-class', () => {
                const registered = this._matchRegisteredRule(metaWindow);
                if (registered) {
                    this._pidMatchedWindows.delete(metaWindow);
                    this._clearPendingOpen();
                    this._onDockWindowMatched(
                        metaWindow,
                        metaWindow.get_compositor_private(),
                        registered,
                        false,
                    );
                } else if (this._pidMatchedWindows.delete(metaWindow) && hasAnyWmClass(metaWindow)) {
                    this._releaseNonDockWindow(metaWindow);
                }
            }),
            metaWindow.connect('unmanaged', () => {
                this._untrackWindow(metaWindow, /* restoreVisibility */ false);
            }),
        ];
        this._windowSignals.set(metaWindow, ids);

        const actor = metaWindow.get_compositor_private();
        this._ensureFirstFrameListener(metaWindow, actor);

        const rule = this._matchCandidateRule(metaWindow);
        if (rule)
            this._onDockWindowMatched(metaWindow, actor, rule, false);
    }

    _releaseNonDockWindow(metaWindow) {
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

            if (this._matchRegisteredRule(metaWindow))
                this._schedulePosition(metaWindow);
        });
        this._actorFirstFrameIds.set(metaWindow, firstFrameId);
    }

    _onDockWindowMatched(metaWindow, actor, rule, fromMap) {
        this._ensureFirstFrameListener(metaWindow, actor);

        const registered = this._matchRegisteredRule(metaWindow);
        if (registered) {
            this._pidMatchedWindows.delete(metaWindow);
            this._clearPendingOpen();
            this._capturePreviousFocus();
        } else {
            this._pidMatchedWindows.set(metaWindow, rule.key);
        }

        // Lock opacity to 0 and suppress Shell's map effect before `_mapWindow` runs.
        if (actor && !this._hasFirstFrame.has(metaWindow)) {
            this._lockOpacityZero(metaWindow, actor);
            Main.wm.skipNextEffect(actor);
        } else if (actor && fromMap) {
            Main.wm.skipNextEffect(actor);
        }

        if (registered && this._hasFirstFrame.has(metaWindow))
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

        if (restoreVisibility && actor && this._matchRegisteredRule(metaWindow))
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

        const laterId = global.compositor.get_laters().add(Meta.LaterType.BEFORE_REDRAW, () => {
            this._pendingLaterIds.delete(metaWindow);
            const rule = this._matchRegisteredRule(metaWindow);
            if (!rule)
                return GLib.SOURCE_REMOVE;
            if (!hasNonZeroBuffer(metaWindow)) {
                this._finishReveal(metaWindow, true);
                return GLib.SOURCE_REMOVE;
            }

            const {monitorIndex, targetRect} = getTargetPlacement(rule);
            this._positionWindowAndReveal(metaWindow, monitorIndex, targetRect, /* activate */ true);
            return GLib.SOURCE_REMOVE;
        });
        this._pendingLaterIds.set(metaWindow, laterId);
    }

    _repositionAll() {
        for (const actor of global.get_window_actors()) {
            const metaWindow = actor.meta_window;
            const rule = this._matchRegisteredRule(metaWindow);
            if (rule && hasNonZeroBuffer(metaWindow)) {
                const {monitorIndex, targetRect} = getTargetPlacement(rule);
                this._positionWindowAndReveal(metaWindow, monitorIndex, targetRect, false);
            }
        }
    }

    _positionWindowAndReveal(metaWindow, monitorIndex, targetRect, activate) {
        if (!this._matchRegisteredRule(metaWindow))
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

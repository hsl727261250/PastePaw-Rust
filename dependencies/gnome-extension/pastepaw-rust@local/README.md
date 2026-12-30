# PastePaw Shell Helper (GNOME Shell 50 Extension)

Generic single-client desktop helper extension for Ubuntu 26.04+ / GNOME Shell 50 Wayland (where `zwlr_layer_shell_v1`, `ext-data-control-v1`, and `zwlr-data-control-v1` are not available). Zero GNOME Shell prototype patches and no hardcoded app ID, window height, hotkey, MIME priority, byte limit, or `is_self` policy.

## Installation

Symlink this directory into GNOME Shell's user extensions directory:

```bash
ln -sfn /home/hsl/project/pastepaw-rs/dependencies/gnome-extension/pastepaw-rust@local \
  ~/.local/share/gnome-shell/extensions/pastepaw-rust@local
```

On Wayland, GNOME Shell discovers newly added or updated extensions after logging out and logging back in once. Then enable it with:

```bash
gnome-extensions enable pastepaw-rust@local
```

## D-Bus Interfaces (`ProtocolVersion = 1`)

Bus name: `org.pastepaw.ShellHelper`  
Object path: `/org/pastepaw/ShellHelper`

> Greenfield `0.1.0` development stage: no released versions exist, and backward compatibility is intentionally not maintained. `metadata.json` follows GNOME Shell standards with minimum integer `"version": 1` and `"version-name": "0.1.0"`.

### `org.pastepaw.ShellHelper`
- Property `ProtocolVersion: u` (read-only) — currently `1`.

### `org.pastepaw.ShellHelper.Clipboard`
- `GetCurrent() -> (seq: t, mime_types: as, source_app: s, source_pid: u, owner_client: s, tag: s)` — returns current `SELECTION_CLIPBOARD` metadata without transferring bytes (`seq = 0` when empty).
- `Read(seq: t, mime: s) -> (data: ay)` — asynchronously reads `mime` for the current `seq` (no history cache, no extension byte cap beyond D-Bus's 128 MiB default). Returns `org.pastepaw.ShellHelper.Error.StaleSelection` if `seq` changed or `MimeUnavailable` if `mime` is absent.
- `SetContent(mime: s, data: ay, options: a{sv}) -> (seq: t)` — single-MIME write via `Meta.SelectionSourceMemory`. Optional `options`: `client_id: s` (defaults to caller D-Bus sender), `tag: s`.
- Signal `ClipboardChanged(seq: t, mime_types: as, source_app: s, source_pid: u, owner_client: s, tag: s)` — emitted when `SELECTION_CLIPBOARD` ownership changes. Callers decide self-writes using `owner_client`, `tag`, and `source_pid`.

### `org.pastepaw.ShellHelper.Input`
- `SendPaste(mode: s, delay_ms: u)` — `mode` is `auto` (`Ctrl+Shift+V` for known terminals, `Shift+Insert` otherwise), `ctrl_v`, `ctrl_shift_v`, or `shift_insert`. Waits for any pending `RestoreFocus` before applying `delay_ms`.
- `SendKeys(chord: s, delay_ms: u)` — injects a modifier+key chord (e.g. `Ctrl+Shift+V`, `Shift+Insert`, `<Control><Shift>v`) via `Clutter.VirtualInputDevice`.

### `org.pastepaw.ShellHelper.Focus`
- `GetFocusedApp() -> (app_id: s, pid: u)` — active window identifier and PID.
- `CapturePrevious()` — saves the currently focused window (skipping registered dock windows).
- `RestoreFocus()` — restores focus to the saved window after any open registered dock window unmanages (`150ms` safety timeout).

### `org.pastepaw.ShellHelper.WindowDock`
- `RegisterWindow(app_id: s, height: i, edge: s)` — idempotent in-memory rule (`edge`: `bottom` or `top`); persists across client disconnects until unregistered or extension `disable()`.
- `UnregisterWindow(app_id: s)` — removes a dock rule and releases any opacity lock.
- `PrepareOpen(app_id: s, pid: u) -> (x: i, y: i, width: i, height: i)` — captures previous focus, arms PID-based pre-interception for `2s`, and returns the active monitor's logical work area.

### `org.pastepaw.ShellHelper.Hotkey`
- `RegisterHotkey(accelerator: s, steal_system_binding: b)` — idempotent in-memory grab in `Shell.ActionMode.NORMAL` with `IGNORE_AUTOREPEAT`. Removes conflicting bindings from the 5 standard GNOME keybinding schemas and `custom-keybindings` **only** when `steal_system_binding` is `true`.
- `UnregisterHotkey(accelerator: s)` — ungrabs and deletes the registered hotkey.
- `GetHotkeyStatus(accelerator: s) -> (status: s)` — returns `"bound"`, `"checking"`, or `"occupied"`.
- Signal `HotkeyActivated(accelerator: s)` — emitted when a registered accelerator fires.
- Signal `HotkeyStatusChanged(accelerator: s, status: s)` — emitted when a registered accelerator's grab state changes.

## Notes

- Verify it is loaded with `gnome-extensions info pastepaw-rust@local`.
- Inspect logs with `journalctl -f /usr/bin/gnome-shell`.
- Remove with `gnome-extensions disable pastepaw-rust@local && rm ~/.local/share/gnome-shell/extensions/pastepaw-rust@local`.

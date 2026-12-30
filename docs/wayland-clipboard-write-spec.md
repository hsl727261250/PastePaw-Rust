# Spec: Standardized GNOME Shell Helper & Ubuntu Clipboard Routing

> **Status:** Accepted — Implementing (see [ADR-0002](adr/0002-gnome-shell-helper-standard-interface.md))
> **Targets:** Windows 11 26H2+ and Ubuntu 26.04 + GNOME Wayland+ (GNOME Shell 50 / Mutter 18)
> **License:** `GPL-3.0-only`

## Problem Statement

On Ubuntu 26.04 + GNOME Wayland, GPUI 0.3.0's Wayland clipboard implementation cannot support a clipboard manager:
1. `write_to_clipboard` hardcodes `TEXT_MIME_TYPES` (`text/plain;charset=utf-8`, `UTF8_STRING`, `text/plain`) and `Clipboard::send` only writes `.text()`, silently dropping image payloads (`image/png`), file URIs, and other MIME types. It also requires active window focus plus an input press `serial`, causing writes to drop or race when closing the history panel.
2. `read_from_clipboard` normalizes `\r\n` to `\n`, prioritizes text over images, and lacks `text/plain` / `text/uri-list`.
3. Mutter 18 exposes neither `ext-data-control-v1` nor `zwlr-data-control-v1`, so `wl-clipboard-rs` fails with `Error::MissingProtocol`.
4. The existing `pastepaw-rust@local` extension mixed PastePaw-specific assumptions (`APP_ID = 'pastepaw-rust'`, `WINDOW_HEIGHT = 282`, `<Super>v`, `is_self`, fixed MIME priorities, and 20 MiB / 2 MiB limits) into a single flat D-Bus interface (`org.pastepaw.ShellHelper`), preventing reuse by other clipboard managers.

## Solution

Evolve `pastepaw-rust@local` (kept in this repository under the existing UUID, bus name `org.pastepaw.ShellHelper`, and object path `/org/pastepaw/ShellHelper` until a future repo split) into a **generic, single-client desktop helper** with `ProtocolVersion = 1` (greenfield `0.1.0` development stage; no released versions or backward-compatibility requirements) and five capability interfaces:

- **`org.pastepaw.ShellHelper`** (root): read-only `ProtocolVersion: u` (`1`). Extension `metadata.json` follows GNOME Shell standards with minimum integer `"version": 1` and `"version-name": "0.1.0"`.
- **`org.pastepaw.ShellHelper.Clipboard`**:
  - `GetCurrent() -> (seq: t, mime_types: as, source_app: s, source_pid: u, owner_client: s, tag: s)`
  - `Read(seq: t, mime: s) -> (data: ay)` (async `transfer_async`; returns `StaleSelection` when `seq` is no longer current, `MimeUnavailable` when `mime` is absent; no history cache and no plugin-side byte cap beyond D-Bus's 128 MiB default)
  - `SetContent(mime: s, data: ay, options: a{sv}) -> (seq: t)` (single-MIME `Meta.SelectionSourceMemory`; optional `client_id: s` defaulting to caller D-Bus sender and `tag: s`)
  - Signal `ClipboardChanged(seq: t, mime_types: as, source_app: s, source_pid: u, owner_client: s, tag: s)` (metadata only; clients pull bytes via `Read` and determine self-writes themselves)
- **`org.pastepaw.ShellHelper.Input`**:
  - `SendPaste(mode: s, delay_ms: u)` (`auto` / `ctrl_v` / `ctrl_shift_v` / `shift_insert`; waits for any pending `RestoreFocus` before applying `delay_ms`)
  - `SendKeys(chord: s, delay_ms: u)` (custom chord injection via `Clutter.VirtualInputDevice`)
- **`org.pastepaw.ShellHelper.Focus`**:
  - `GetFocusedApp() -> (app_id: s, pid: u)`
  - `CapturePrevious()` (skips registered dock windows)
  - `RestoreFocus()` (waits for open registered dock window to unmanage, with 150 ms safety timeout)
- **`org.pastepaw.ShellHelper.WindowDock`**:
  - `RegisterWindow(app_id: s, height: i, edge: s)` (`bottom` / `top`; idempotent in-memory overwrite)
  - `UnregisterWindow(app_id: s)`
  - `PrepareOpen(app_id: s, pid: u) -> (x: i, y: i, width: i, height: i)` (captures previous focus, arms PID pre-interception, returns logical work area)
- **`org.pastepaw.ShellHelper.Hotkey`**:
  - `RegisterHotkey(accelerator: s, steal_system_binding: b)` (idempotent in-memory overwrite; removes conflicting GNOME shortcuts across the 5 standard schemas + `custom-keybindings` **only** when `steal_system_binding` is `true`)
  - `UnregisterHotkey(accelerator: s)`
  - `GetHotkeyStatus(accelerator: s) -> (status: s)` (`"bound"`, `"checking"`, or `"occupied"`)
  - Signal `HotkeyActivated(accelerator: s)`
  - Signal `HotkeyStatusChanged(accelerator: s, status: s)`

### PastePaw Integration Rules

- **Ubuntu 26.04+ GNOME Wayland**:
  - Remove **all** GPUI clipboard dependency on Linux (both history panel **Clip** copy/paste and `TextInput` `Ctrl+C/X/V` route exclusively through `org.pastepaw.ShellHelper.Clipboard`).
  - Treat `pastepaw-rust@local` (`ProtocolVersion == 1`) as a **hard startup dependency**: if absent, disabled, or version-mismatched, display a standalone GPUI error dialog and exit `1`.
  - If the extension disappears or errors during runtime, log the error and degrade safely to a no-op without crashing or falling back to GPUI.
  - Register `WindowDock.RegisterWindow("pastepaw-rust", 282, "bottom")` and `Hotkey.RegisterHotkey("<Super>v", true)` on startup (and re-register from the **Settings → Hotkey** repair icon button, querying `GetHotkeyStatus` when opening Settings and tracking `HotkeyStatusChanged`).
  - Use short-timeout (`250ms`) blocking `zbus` calls for `TextInput` `Ctrl+C/X/V` to preserve keystroke ordering; use `client_id = "pastepaw-rust"` on every `SetContent` call and ignore `ClipboardChanged` signals with `owner_client == "pastepaw-rust"`.
  - Keep PastePaw's own fixed capture limits (`20 MiB` image / `2 MiB` text) and `Image > file:// URI > text` priority strictly inside `src/core/clipboard/`.
- **Windows 11 26H2+**: unchanged (GPUI clipboard writer/reader with `Self-Paste` hash queue, Win32 `AddClipboardFormatListener`, `RegisterHotKey`, and `SendInput`).

## Out of Scope

- Multi-MIME concurrent publishing (`Meta.SelectionSource` cannot be subclassed in GJS; revisit with a new D-Bus method if rich text is later un-deferred).
- `PRIMARY` (middle-click) selection reads or writes.
- `wl-clipboard-rs` / `ext-data-control-v1` / `zwlr-data-control-v1` / `org.freedesktop.portal.Clipboard`.
- Multi-client authorization gates, automatic rule cleanup on D-Bus disconnect (single active client assumed by convention), or persisting `WindowDock` / `Hotkey` rules across Shell restarts.
- Extension-side byte limits or historical payload caching.

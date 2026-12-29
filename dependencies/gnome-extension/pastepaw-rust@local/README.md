# PastePaw Bottom Dock (GNOME Shell 50 Extension)

Compositor helper for `pastepaw-rust` on Ubuntu 26.04+ / GNOME Shell 50 Wayland (where `zwlr_layer_shell_v1` is not available).

It matches windows with `app_id` / `wm_class` equal to `pastepaw-rust` (leaving `pastepaw-rust-settings` untouched) and uses zero GNOME Shell prototype patches:
- exposes `org.pastepaw.ShellHelper` at `/org/pastepaw/ShellHelper` on the session bus for pre-registering upcoming panel opens by PID, reading the active monitor's logical work area, and restoring focus when closed from the tray,
- locks the new panel window invisible (`actor.opacity = 0`) and calls `Main.wm.skipNextEffect()` as soon as it is created (even before `wm-class` arrives, via the pre-registered PID),
- repositions and sizes the window in `Meta.LaterType.BEFORE_REDRAW` after verifying a non-zero buffer rect (`282px` tall, matching `layout::PANEL_HEIGHT`, flush along the active monitor's bottom work area edge above Ubuntu Dock),
- reveals the window (`opacity = 255`) once both `get_frame_rect()` and `get_buffer_rect()` match the target geometry (with a `200ms` safety timeout).

Because the history panel is closed via `window.remove_window()` on blur/toggle, Ubuntu Dock, Overview, and Alt+Tab remove it natively with no persistent icon.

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

## D-Bus Interface

Service / interface: `org.pastepaw.ShellHelper`  
Object path: `/org/pastepaw/ShellHelper`

- `PrepareOpen(u pid) -> (i, i, i, i)`: saves the currently focused non-PastePaw window, arms PID-based pre-interception for `2s`, and returns `(x, y, width, height)` for the active monitor's work area.
- `RestoreFocus()`: returns focus to the previously saved window if focus is currently unset or still on the history panel.
- `SendPaste()`: after focus settles (`40ms`), injects `Ctrl+Shift+V` when the focused window matches a known terminal emulator (so VTE terminals paste `CLIPBOARD` rather than `PRIMARY`), or `Shift+Insert` otherwise.
- `AcquireHotkey()`: temporarily removes `<Super>v` from `org.gnome.shell.keybindings` `toggle-message-tray` (preserving `<Super>m`), grabs `<Super>v` in `Shell.ActionMode.NORMAL` with `IGNORE_AUTOREPEAT`, and watches the caller's D-Bus unique name so exit/crash automatically restores the binding.
- `ReleaseHotkey()`: explicitly ungrabs `<Super>v` and restores `toggle-message-tray`.
- `HotkeyActivated()` (signal): emitted whenever the grabbed `<Super>v` accelerator fires.

## Notes

- Verify it is loaded with `gnome-extensions info pastepaw-rust@local`.
- Inspect logs with `journalctl -f /usr/bin/gnome-shell`.
- Remove with `gnome-extensions disable pastepaw-rust@local && rm ~/.local/share/gnome-shell/extensions/pastepaw-rust@local`.

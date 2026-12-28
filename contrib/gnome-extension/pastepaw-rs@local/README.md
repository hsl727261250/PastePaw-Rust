# PastePaw Bottom Dock (GNOME Shell 50 Extension)

Minimal positioning helper for `pastepaw-rs` on Ubuntu 26.04+ / GNOME Shell 50 Wayland (where `zwlr_layer_shell_v1` is not available).

It matches windows with `app_id` / `wm_class` equal to `pastepaw-rs` and:
- sizes the window to the active monitor's work area width and `282px` height (matching `layout::PANEL_HEIGHT`, flush against the bottom edges),
- aligns it to the bottom edge of the work area (automatically avoiding Ubuntu Dock whether placed on the left, right, or bottom),
- keeps it above normal windows via `make_above()`.

## Installation

Symlink this directory into GNOME Shell's user extensions directory:

```bash
ln -sfn /home/hsl/project/pastepaw-rs/contrib/gnome-extension/pastepaw-rs@local \
  ~/.local/share/gnome-shell/extensions/pastepaw-rs@local
```

On Wayland, GNOME Shell discovers newly added extensions after logging out and logging back in once. Then enable it with:

```bash
gnome-extensions enable pastepaw-rs@local
```

## Notes

- Verify it is loaded with `gnome-extensions info pastepaw-rs@local`.
- Inspect logs with `journalctl -f /usr/bin/gnome-shell`.
- Remove with `gnome-extensions disable pastepaw-rs@local && rm ~/.local/share/gnome-shell/extensions/pastepaw-rs@local`.

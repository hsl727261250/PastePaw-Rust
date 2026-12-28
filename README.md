# pastepaw-rs

A local clipboard history manager built with **Rust + GPUI**, targeting strictly **Windows 11 26H2+** and **Ubuntu 26.04 + GNOME Wayland+**.

> **Current stage:** UI-only (`src/ui/`). Starts in the system tray with a working context menu, a minimal Settings placeholder window, and the bottom horizontal history panel backed by demo data. Core storage, clipboard capture, auto-paste, global hotkeys, and AI requests are deferred.

## System Tray Interactions

Consistent across both target platforms:
- **Left single-click / Right single-click:** Open the context menu (`PastePaw v0.1.0`, `History Panel`, `Settings`, `Quit`).
- **Left double-click:** Open or focus the Settings window.

## Ubuntu 26.04+ GNOME Wayland Helper

Install the companion GNOME Shell 50 extension in [`contrib/gnome-extension/pastepaw-rs@local/`](contrib/gnome-extension/pastepaw-rs@local/README.md) so the bottom history panel (`app_id = "pastepaw-rs"`) docks to the bottom edge of the work area at `282px` height. The Settings window uses a distinct `app_id` (`"pastepaw-rs-settings"`) so it opens as a normal centered window.

## License & Attribution

Licensed under the **GNU General Public License v3.0 only** (`GPL-3.0-only`). See [LICENSE](LICENSE).

This project is inspired by **PastePaw** (`GPL-3.0`). Application and tray icons in `assets/icons/` are copied from PastePaw's `src-tauri/icons/`.

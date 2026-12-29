# PastePaw-Rust

A local clipboard history manager built with **Rust + GPUI**, targeting strictly **Windows 11 26H2+** and **Ubuntu 26.04 + GNOME Wayland+**.

> **Current stage:** Local history storage (`src/core::HistoryStore`) is wired into the GPUI history panel (`src/ui/history/`) with partition switching (`Default` and lazily-loaded folders), single-partition inline search, clip deletion, folder create/rename/delete, click-to-paste, copy feedback, and manual tray **Save History**. System clipboard capture, pinning/editing, moving clips across folders, and AI requests are deferred.

## System Tray Interactions

Consistent across both target platforms:
- **Left single-click / Right single-click:** Open the context menu (`PastePaw v0.1.0`, `History Panel`, `Settings`, `Quit`).
- **Left double-click:** Open or focus the Settings window.

## Packaging

### Ubuntu 26.04+ (`.deb` via `cargo-deb`)

```bash
cargo install cargo-deb --locked
./scripts/packaging/package-ubuntu.sh
```

The generated package in `target/debian/` installs `/usr/bin/pastepaw-rust`, both `.desktop` entries (`pastepaw-rust.desktop` and hidden `pastepaw-rust-settings.desktop`), multi-size `hicolor` icons (`32/64/128/256`), and the `pastepaw-rust@local` GNOME Shell extension under `/usr/share/gnome-shell/extensions/pastepaw-rust@local/`. Local debug runs via `cargo run` intentionally do not write icons or `.desktop` files into `~/.local/share/`.

### Windows 11 26H2+ (Inno Setup `.exe`)

Install Inno Setup 6 (`winget install JRSoftware.InnoSetup`), then run on Windows:

```powershell
./scripts/packaging/package-windows.ps1
```

`build.rs` embeds `dependencies/assets/icons/icon.ico` as Win32 icon resource ID `1` so the executable, taskbar, Alt+Tab, and window titlebars display the PastePaw icon. The generated installer in `target/installer/` installs system-wide to `C:\Program Files\PastePaw`.

## Ubuntu 26.04+ GNOME Wayland Helper

For local development, symlink [`dependencies/gnome-extension/pastepaw-rust@local/`](dependencies/gnome-extension/pastepaw-rust@local/README.md) into `~/.local/share/gnome-shell/extensions/` so the bottom history panel (`app_id = "pastepaw-rust"`) docks to the bottom edge of the work area at `282px` height. The Settings window uses a distinct `app_id` (`"pastepaw-rust-settings"`) so it opens as a normal centered window.

## License & Attribution

Licensed under the **GNU General Public License v3.0 only** (`GPL-3.0-only`). See [LICENSE](LICENSE).

This project is inspired by **PastePaw** (`GPL-3.0`). Application and tray icons in `dependencies/assets/icons/` are copied from PastePaw's `src-tauri/icons/`.

Runtime UI icons in `dependencies/assets/material-symbols-rounded/` are sourced from Google's [`material-design-icons`](https://github.com/google/material-design-icons) (`Material Symbols Rounded`, `Fill=0`, `wght=400`, `opsz=24`, commit `10ecc14790612ca8fd164e3f4ffe9c16fc50d5b7`) under the **Apache License 2.0** (see [`dependencies/assets/material-symbols-rounded/LICENSE`](dependencies/assets/material-symbols-rounded/LICENSE)).

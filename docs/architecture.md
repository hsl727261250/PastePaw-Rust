# Architecture Design: PastePaw-Rust (UI Stage)

Rewriting `/home/hsl/project/PastePaw` (Tauri 2 + React + Windows-only, GPL-3.0) as a **Rust + GPUI** desktop application (`GPL-3.0-only`) targeting strictly **Windows 11 26H2+** and **Ubuntu 26.04 + GNOME Wayland+**.

## 1. Current Stage: UI Only

The project is currently focused solely on completing the **GPUI UI layer** and desktop shell interactions using local demo data:
- Core modules (`src/app/`, `src/domain/`, `src/infra/`, `src/platform/`) are removed for now.
- Storage, clipboard capture, deduplication, auto-paste, global hotkeys, and AI requests are deferred until the UI is finished.
- The app runs with `QuitMode::Explicit`: launching enters the system tray without opening any window, closing a window does not terminate the process, and only **Quit** in the tray menu exits.

## 2. Development Principles

1. **Exact target platforms only**: Support strictly **Windows 11 26H2+** and **Ubuntu 26.04 + GNOME Wayland+**. Keep code targeted to these two environments without legacy OS, X11, or fallback compatibility layers; fail compilation on unsupported targets.
2. **Zero extra configuration**: Minimize user-facing knobs and avoid speculative policy or settings structs. Each platform uses its own fixed defaults or computed behavior directly.
3. **UI-first, domain-partitioned layout**: Organize `src/ui/` by DDD bounded contexts (`tray/`, `settings/`, `history/`, `ai/`, `shared/`), keeping files flat inside each context rather than creating empty sublayers.
4. **Minimal platform seams**: Keep `src/ui/{history,settings,ai,shared}/` platform-agnostic and free of `#[cfg(target_os = ...)]`. Isolate window creation and outer framing in `src/ui/window_shell/`, and OS-native tray backends in `src/ui/tray/{linux,windows}.rs`.
5. **Minimum complexity**: Add a seam only where Windows and Ubuntu GNOME Wayland actually diverge; prefer direct platform implementations and element composition over wrapper traits or duplicated views.

## 3. Repository Layout

```text
├── dependencies/
│   ├── assets/
│   │   ├── demo/                    # Demo screenshots used by preview clip cards
│   │   └── icons/                   # Full icon set copied from PastePaw (`src-tauri/icons`)
│   └── gnome-extension/
│       └── pastepaw-rust@local/     # GNOME Shell 50 bottom-dock helper (matches `app_id = "pastepaw-rust"`)
├── docs/
│   ├── agents/                      # Skill/tracker/domain doc conventions
│   └── architecture.md              # This document
├── scripts/
│   └── packaging/
│       ├── package-ubuntu.sh        # `cargo-deb` packaging entrypoint
│       ├── package-windows.ps1      # Release build + Inno Setup packaging entrypoint
│       ├── linux/                   # `.desktop` entries and `postinst`/`postrm` maintainer scripts
│       └── windows/                 # Inno Setup script (`pastepaw-rust.iss`, admin install)
├── build.rs                         # Windows-only `winresource` embedding `icon.ico` as resource ID `1`
├── LICENSE                          # GNU GPLv3
├── README.md                        # Overview, tray behavior, GPLv3 & PastePaw attribution
└── src/
    ├── lib.rs                       # Exports `ui` only
    ├── main.rs                      # `QuitMode::Explicit` entrypoint coordinating tray, history, and settings windows
    └── ui/
        ├── tray/                    # System tray icon + context menu context
        │   ├── mod.rs               # TrayEvent, menu labels/IDs, icon selection, `spawn()`
        │   ├── linux.rs             # Pure-Rust `zbus` StatusNotifierItem + DBusMenu + portal theme watch
        │   └── windows.rs           # Win32 `Shell_NotifyIconW` + popup menu + double-click timer
        ├── settings/                # Application configuration window + AI settings context
        │   ├── mod.rs
        │   ├── settings_view.rs     # Minimal singleton placeholder window (`app_id = "pastepaw-rust-settings"`)
        │   └── ai_settings_modal.rs # AI endpoint settings component (moved from history overlays)
        ├── history/                 # Bottom clipboard history panel context
        │   ├── mod.rs
        │   ├── main_view.rs         # Root horizontal panel view (`ActiveOverlay::AskAi` only)
        │   ├── control_bar.rs       # Search icon, folder pills, and actions
        │   ├── clip_list.rs         # Horizontal clip strip (loading / empty states)
        │   ├── clip_card.rs         # Text/Image preview card
        │   ├── demo.rs              # UI-local clip types & demo data
        │   └── actions.rs           # History panel keyboard actions
        ├── ai/                      # Ask AI dialog/overlay context
        │   ├── mod.rs
        │   └── ai_panel.rs          # Ask AI overlay panel
        ├── shared/                  # Cross-context UI primitives
        │   ├── mod.rs
        │   ├── theme.rs             # ThemeTokens and color helpers
        │   ├── layout.rs            # Panel, card, and settings window metrics
        │   └── icons.rs             # Inline SVGs and embedded PNG bytes from `dependencies/assets/icons/`
        └── window_shell/            # Cross-platform GPUI window-shell seam
            ├── mod.rs               # APP_ID, SETTINGS_APP_ID, window_options, restore_focus, settings_window_options, frame_panel, frame_settings
            ├── linux.rs             # Bottom-dock opaque history panel & centered settings window with CSD header bar
            ├── linux_shell.rs       # `#[cfg(target_os = "linux")]` blocking `zbus` client for `org.pastepaw.ShellHelper`
            └── windows.rs           # Native framed history panel & centered opaque settings window
```

## 4. Platform Seams

### `src/ui/window_shell/`

| Target | History Panel (`APP_ID = "pastepaw-rust"`) | Settings Window (`SETTINGS_APP_ID = "pastepaw-rust-settings"`) |
| --- | --- | --- |
| Ubuntu 26.04+ GNOME Wayland (`linux.rs` + `linux_shell.rs`) | Client decorations, opaque background, bottom-docked bounds (`layout::PANEL_HEIGHT = 282px`, flush with screen edges and a `1px` top border). Auto-closes via `remove_window()` on deactivation so Dock, Overview, and Alt+Tab stay clean with zero Shell prototype patches. Calls `org.pastepaw.ShellHelper` (`pastepaw-rust@local`) over session D-Bus (`PrepareOpen(pid)` for exact logical work area + PID-based pre-lock before `BEFORE_REDRAW` placement, and `RestoreFocus()` when toggled off from the tray); falls back cleanly when the extension is unavailable. | Client decorations (no server-side titlebar on GNOME Wayland), opaque background, centered `520×360` non-resizable window with a lightweight CSD header bar (top-left app icon, `"PastePaw Settings"` title, draggable title region, and top-right close button); distinct `app_id` prevents `pastepaw-rust@local` from docking it to the bottom edge. |
| Windows 11 26H2+ (`windows.rs`) | Native titlebar (uses embedded Win32 icon resource ID `1`), opaque background, centered `1100×282`, panel rendered flush inside the OS frame. Auto-closes on window deactivation. | Native titlebar (uses embedded Win32 icon resource ID `1`), opaque background, centered `520×360` non-resizable window. |

`window_shell/{linux,windows}.rs` remain unconditionally compiled because they depend only on portable GPUI types; Linux-only `zbus` calls live in `window_shell/linux_shell.rs`.

### Icons & Desktop Integration

- **Linux (Ubuntu 26.04+ GNOME Wayland)**: Mutter/GNOME Shell 50 does not advertise `xdg_toplevel_icon_manager_v1` and GPUI's `WindowOptions.icon` is X11-only. Installed `.deb` packages supply `pastepaw-rust.desktop` (`NoDisplay=false`), `pastepaw-rust-settings.desktop` (`NoDisplay=true`), and `hicolor` PNG icons (`32/64/128/256`, with `256x256` from `128x128@2x.png`) under `/usr/share/`, matching both `app_id` values with zero Shell prototype patches. Local `cargo run` sessions do not write into `~/.local/share/`.
- **Windows 11 26H2+**: GPUI's Windows backend loads `LoadImageW(module, PCWSTR(1), IMAGE_ICON, ...)` for `WNDCLASSW.hIcon`. `build.rs` embeds `dependencies/assets/icons/icon.ico` as resource ID `1` via `winresource`.

### `src/ui/tray/`

Both platforms expose the same interaction contract:
- **Left single-click / Right single-click**: open context menu (`PastePaw v0.1.0` disabled, `History Panel` toggle, `Settings` open/focus singleton, separator, `Quit`).
- **Left double-click**: open/focus Settings window (`TrayEvent::OpenSettings`).
- **Tray icon appearance**: dynamically picks `tray_white.png` for dark panels/taskbars and `tray.png` for light panels/taskbars, falling back to `tray_white.png` if detection fails.

| Target | Module | Implementation |
| --- | --- | --- |
| Ubuntu 26.04+ GNOME Wayland | `src/ui/tray/linux.rs` | Pure-Rust `zbus` `org.kde.StatusNotifierItem` + `com.canonical.dbusmenu` + `png` ARGB32 pixmap decoding + `org.freedesktop.portal.Settings` color-scheme read/watch (zero GTK/libayatana C dependencies). |
| Windows 11 26H2+ | `src/ui/tray/windows.rs` | Direct Win32 `Shell_NotifyIconW` on a hidden top-level `WS_POPUP` window (receives broadcast `WM_SETTINGCHANGE` `"ImmersiveColorSet"` for live taskbar theme icon refresh via `NIM_MODIFY`), `GetDoubleClickTime()` timer to separate left single-click menu from double-click, `CreateIconFromResourceEx` PNG icons, and `SystemUsesLightTheme` registry read. |

## 5. Deferred Core Work

- Clipboard capture & deduplication (`ContentHash`, `Self-Paste`)
- SQLite metadata storage & on-disk PNG storage
- Global hotkey toggle, foreground focus restoration, and auto-paste injection (`Shift+Insert` / `Ctrl+V`)
- OpenAI-compatible AI client & settings persistence
- Future platform adapters under `src/platform/{linux,windows}/` kept separate from `gpui`

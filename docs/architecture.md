# Architecture Design: PastePaw-Rust

Rewriting `/home/hsl/project/PastePaw` (Tauri 2 + React + Windows-only, GPL-3.0) as a **Rust + GPUI** desktop application (`GPL-3.0-only`) targeting strictly **Windows 11 26H2+** and **Ubuntu 26.04 + GNOME Wayland+**.

## 1. Current Stage: Local History UI Wired

The project implements the **GPUI UI layer**, desktop shell interactions, and local clipboard history management backed by `src/core::HistoryStore`:
- Storage uses per-folder JSONL files and external MD5-named PNGs under `~/.pastepaw-rust/history/` (see [ADR-0001](adr/0001-jsonl-per-folder-storage.md)); `src/core/` provides the shared atomic file read/write/sync module (`src/core/file_sync.rs`), minimal app settings (`src/core/settings.rs` at `~/.pastepaw-rust/settings.json`), clipboard history management, system clipboard monitoring (`src/core/clipboard/`), lazy folder loading, single-partition search, and manual save.
- Localization (`zh-CN` and `en`) uses `rust-i18n` backed by `dependencies/locales/zh-CN.yml` and `dependencies/locales/en.yml` (`fallback = "en"`). Startup eagerly preloads both static `LocalizedStrings` tables in `src/ui/i18n.rs` (zero `t!()` calls or per-frame allocations on UI render paths) and resolves `settings.json` `language` first, falling back to OS locale detection (`zh*` -> `zh-CN`, else `en`); clicking **Apply** in Settings persists the choice via `AppSettings::update_default` (`file_sync`), updates the active locale atomically, and live-refreshes open GPUI windows (including window titles and placeholders) and the tray menu. Logs, GitHub diagnostics text, raw notice error details, `.desktop` entries, and GNOME extension metadata stay English.
- Appearance theming (`src/ui/shared/theme.rs`) ships two Tailwind Slate palettes (`Light` and `Dark`) selected via `ThemeMode` (`light` / `dark` / `system`, default `system`) and persisted in `settings.json`. Both palettes keep the 216 Web-Safe colors unchanged for **Folder Pill**s and clip card headers (with luminance-based foreground ink), use monochrome `text_primary` icons in the **Control Bar** and `text_muted` for auxiliary icons, retain semantic colors (`danger`, `success`, `pinned_accent`, `accent`), and drive `TextInput` / `PromptTextarea` focus rings, carets, and selections from `theme.accent`. Clicking **Apply** in Settings commits `theme` and `tray_icon` atomically and live-refreshes open windows and the tray icon; when `theme = system`, open windows also follow GPUI `observe_window_appearance` live.
- `MainView` shares a single `Entity<HistoryStore>` created in `src/main.rs` (hard startup load failures display a GPUI error dialog and exit `1`) and observes it for live updates when background clipboard capture arrives. Partition switching (`Default` and lazily-loaded **Folder**s), inline single-partition search (`Ctrl+F` or search icon), clip pinning/unpinning, moving clips to custom **Folder**s, clip deletion, and **Folder** create/rename/delete run in memory and flush on tray **Save History**.
- System clipboard capture runs automatically on launch (`src/core/clipboard/{linux,windows}.rs`), ingesting images (`image/png` on Linux; registered `PNG` or `CF_DIBV5`/`CF_DIB` encoded to PNG on Windows), file URIs (`text/uri-list` / `CF_HDROP` as `file://` URIs), and plain text (verbatim non-empty, ignoring whitespace-only text, `Image > file:// URI > text` priority, fixed 20 MiB image / 2 MiB text limits, ignoring pre-existing clipboard contents on startup and skipping sensitive-hint filtering). `source_app` is captured immediately at event time, and **Self-Paste** / `TextInput` copy-cut writes are completely suppressed.
- **Clip** editing and AI requests are deferred.
- Clip cards support **Copy** (context menu or header copy icon, keeping the panel open with a brief checkmark indicator), **Left-Click / Enter** auto-paste (writes clipboard, closes panel, calls `window_shell::restore_focus()`, and injects `Shift+Insert` / terminal `Ctrl+Shift+V` via `src/ui/paste/`), and **Left / Right** arrow navigation with automatic horizontal scrolling. On Ubuntu 26.04+ GNOME Wayland, **all** clipboard reads and writes (including `TextInput` `Ctrl+C/X/V`) go exclusively through `org.pastepaw.ShellHelper.Clipboard` (see [ADR-0002](adr/0002-gnome-shell-helper-standard-interface.md)); Windows 11 26H2+ continues using GPUI's clipboard API with `Self-Paste` hash suppression.
- On Ubuntu 26.04+ GNOME Wayland, the `pastepaw-rust@local` extension (`org.pastepaw.ShellHelper`, `ProtocolVersion == 1`) is a hard startup dependency: missing, disabled, or version-mismatched states display a GPUI error dialog and exit `1`. Runtime disconnects log errors and degrade safely without falling back to GPUI.
- Global `Win+V` / `Super+V` hotkey interception is active on startup (zero extra configuration) via `src/ui/hotkey/`, reports live binding status in the Settings window's **Hotkey** row, and can be re-run from the repair icon button there.
- The app runs with `QuitMode::Explicit`: launching enters the system tray without opening any window, closing a window does not terminate the process, and only **Quit** in the tray menu exits.
- Startup enforces a single running instance per user desktop session (`src/ui/single_instance/`), shared by both debug and installed release builds. Duplicate launches skip tray/hotkey startup, display a standalone GPUI notice dialog (`Super+V` / `Win+V` and tray hint), and exit `0`; lock initialization failures fail closed with a GPUI error dialog and exit `1`.

## 2. Development Principles

1. **Pre-release `0.1.0` greenfield stage**: There are no released versions yet. Do not design or retain backward-compatibility layers or legacy protocol fallbacks; evolve contracts directly. Keep `Cargo.toml` at `0.1.0`, GNOME extension `metadata.json` at the minimum integer `"version": 1` with `"version-name": "0.1.0"`, and `org.pastepaw.ShellHelper.ProtocolVersion` at `1`.
2. **Exact target platforms only**: Support strictly **Windows 11 26H2+** and **Ubuntu 26.04 + GNOME Wayland+**. Keep code targeted to these two environments without legacy OS, X11, or fallback compatibility layers; fail compilation on unsupported targets.
3. **Zero extra configuration**: Minimize user-facing knobs and avoid speculative policy or settings structs. Each platform uses its own fixed defaults or computed behavior directly.
4. **UI-first, domain-partitioned layout**: Organize `src/ui/` by DDD bounded contexts (`tray/`, `hotkey/`, `settings/`, `history/`, `ai/`, `shared/`), keeping files flat inside each context rather than creating empty sublayers.
5. **Minimal platform seams**: Keep `src/ui/{history,settings,ai,shared}/` platform-agnostic and free of `#[cfg(target_os = ...)]`. Isolate window creation and outer framing in `src/ui/window_shell/`, OS-native tray backends in `src/ui/tray/{linux,windows}.rs`, global `Win+V` / `Super+V` hotkey backends in `src/ui/hotkey/{linux,windows}.rs`, and `Shift+Insert` paste injection backends in `src/ui/paste/{linux,windows}.rs`.
6. **Minimum complexity**: Add a seam only where Windows and Ubuntu GNOME Wayland actually diverge; prefer direct platform implementations and element composition over wrapper traits or duplicated views.

## 3. Repository Layout

```text
├── dependencies/
│   ├── assets/
│   │   ├── icons/                     # Full icon set copied from PastePaw (`src-tauri/icons`)
│   │   └── material-symbols-rounded/  # Google Material Symbols Rounded 24px SVGs (Fill=0, wght=400, Apache-2.0)
│   ├── gnome-extension/
│   │   └── pastepaw-rust@local/     # GNOME Shell 50 bottom-dock helper (matches `app_id = "pastepaw-rust"`)
│   └── locales/                       # `en.yml` (fallback) and `zh-CN.yml` translations (`rust-i18n`)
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
├── src/
│   ├── lib.rs                       # Exports `core` and `ui`
│   ├── main.rs                      # Single-instance guard + `QuitMode::Explicit` entrypoint coordinating `HistoryStore` (startup load / manual save), tray, history, and settings windows
│   ├── core.rs                      # HistoryStore facade (default ClipList + lazy Folders + manual save)
│   ├── core/                        # Clipboard history management core (capability-partitioned)
│   │   ├── clip.rs                  # Clip, ClipId, ClipKind, ContentHash (MD5), TimestampMs, ClipList
│   │   ├── clipboard.rs             # ClipboardPayload, ClipboardEvent, Self-Paste suppression, shared filtering & DIB->PNG decoder
│   │   ├── clipboard/               # OS-native system clipboard listeners (no `gpui` dependency)
│   │   │   ├── linux.rs             # `zbus` client/subscriber for `org.pastepaw.ShellHelper.Clipboard` (startup check, pull `Read`, `SetContent`, zero GPUI clipboard)
│   │   │   └── windows.rs           # Win32 `AddClipboardFormatListener` (`WM_CLIPBOARDUPDATE`)
│   │   ├── folder.rs                # FolderId, FolderMeta, Folder (lazy load state + Option<ClipList>)
│   │   ├── search.rs                # SearchIndex (lowercased text, trim, phrase/word memmem + bounded subsequence)
│   │   ├── file_sync.rs             # Shared app data dir, per-path write lock, atomic write/dir sync, bytes/JSON/JSONL I/O
│   │   ├── settings.rs              # Persistent AppSettings (`~/.pastepaw-rust/settings.json`) built on `file_sync`
│   │   ├── file_io.rs               # ~/.pastepaw-rust/history/ paths (domain wrappers in `file_io/` delegate to `file_sync`)
│   │   └── file_io/
│   ├── ui.rs
│   └── ui/
        ├── single_instance.rs       # AcquireResult, NoticeSpec/NoticeView, `acquire()`, `show_notice()`
        ├── single_instance/         # Per-session single-instance lock & GPUI startup notice dialog
        │   ├── linux.rs             # `File::try_lock()` on `$XDG_RUNTIME_DIR/pastepaw-rust.lock`
        │   └── windows.rs           # Win32 `CreateMutexW` (`Local\pastepaw-rust-single-instance`)
        ├── tray.rs                  # TrayEvent, TrayHandle, localized menu labels/IDs, icon selection, `spawn()`
        ├── tray/                    # System tray icon + context menu context
        │   ├── linux.rs             # Pure-Rust `zbus` StatusNotifierItem + DBusMenu (`LayoutUpdated` refresh) + portal theme watch
        │   └── windows.rs           # Win32 `Shell_NotifyIconW` + popup menu + `TaskbarCreated` re-add + double-click timer
        ├── i18n.rs                  # AppLocale, preloaded `LocalizedStrings`, OS locale detection, startup init, and Apply/persist helper
        ├── hotkey.rs                # HotkeyEvent, HotkeyStatus, HotkeyHandle (`status`/`refresh_status`/`repair`/`release`), `spawn()`
        ├── hotkey/                  # Global `Win+V` / `Super+V` hotkey context
        │   ├── linux.rs             # `zbus` client for `ShellHelper.Hotkey.{RegisterHotkey,GetHotkeyStatus,HotkeyActivated,HotkeyStatusChanged}`
        │   └── windows.rs           # `RegisterHotKey(MOD_WIN | MOD_NOREPEAT, 'V')` + registry/Explorer repair flow
        ├── paste.rs                 # `send_paste()`
        ├── paste/                   # `Shift+Insert` paste injection context
        │   ├── linux.rs             # `zbus` client for `ShellHelper.Input.SendPaste` (Clutter virtual keyboard)
        │   └── windows.rs           # Win32 `SendInput` (`VK_SHIFT` + extended `VK_INSERT`) after focus leaves process
        ├── platform_info.rs         # `APP_VERSION`, `REPOSITORY_URL`, `PlatformInfo`, cached `current()`
        ├── platform_info/           # Runtime OS/desktop/protocol metadata lookup for Settings "About"
        │   ├── linux.rs             # `/etc/os-release`, `XDG_SESSION_TYPE`, `org.gnome.Shell.ShellVersion`, `ShellHelper.ProtocolVersion`
        │   └── windows.rs           # `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion` (`DisplayVersion`, `CurrentBuild`, `UBR`)
        ├── settings.rs
        ├── settings/                # Application configuration window + AI settings context
        │   ├── settings_view.rs     # Minimal singleton placeholder window (`app_id = "pastepaw-rust-settings"`)
        │   └── ai_settings_modal.rs # AI endpoint settings component (moved from history overlays)
        ├── history.rs
        ├── history/                 # Bottom clipboard history panel context
        │   ├── main_view.rs         # Root horizontal panel view backed by `Entity<HistoryStore>`
        │   ├── control_bar.rs       # Inline search, partition pills, and folder actions
        │   ├── clip_list.rs         # Horizontal clip strip (empty / search / error states)
        │   ├── clip_card.rs         # Text/Image preview card
        │   ├── context_menu.rs      # Floating clip and custom-folder context menus
        │   ├── text_input.rs        # Shared single-line input with IME support
        │   └── actions.rs           # History panel keyboard actions
        ├── ai.rs
        ├── ai/                      # Ask AI dialog/overlay context
        │   └── ai_panel.rs          # Ask AI overlay panel
        ├── shared.rs
        ├── shared/                  # Cross-context UI primitives
        │   ├── theme.rs             # ThemeMode, ResolvedTheme, TrayIconMode, light/dark ThemeTokens, and color helpers
        │   ├── layout.rs            # Panel, card, and settings window metrics
        │   └── icons.rs             # Embedded app/tray PNGs from `dependencies/assets/icons/` and runtime SVGs from `dependencies/assets/material-symbols-rounded/`
        ├── window_shell.rs          # APP_ID, SETTINGS_APP_ID, NOTICE_APP_ID, window_options, restore_focus, settings_window_options, notice_window_options, frame_panel, frame_settings, frame_notice
        └── window_shell/            # Cross-platform GPUI window-shell seam
            ├── linux.rs             # Bottom-dock opaque history panel & centered settings window with CSD header bar
            ├── linux_shell.rs       # `#[cfg(target_os = "linux")]` blocking `zbus` client for `org.pastepaw.ShellHelper`
            ├── windows.rs           # Bottom-dock popup history panel & centered opaque settings window
            └── windows_shell.rs     # `#[cfg(target_os = "windows")]` cursor monitor lookup (`MonitorFromPoint`) & foreground focus restore
```

## 4. Platform Seams

### `src/ui/window_shell/`

| Target | History Panel (`APP_ID = "pastepaw-rust"`) | Settings Window (`SETTINGS_APP_ID = "pastepaw-rust-settings"`) |
| --- | --- | --- |
| Ubuntu 26.04+ GNOME Wayland (`linux.rs` + `linux_shell.rs`) | Client decorations, opaque background, bottom-docked bounds (`layout::PANEL_HEIGHT = 282px`, flush with screen edges and a `1px` top border). Auto-closes via `remove_window()` on deactivation so Dock, Overview, and Alt+Tab stay clean with zero Shell prototype patches. On startup, registers `WindowDock.RegisterWindow("pastepaw-rust", 282, "bottom")`. Calls `WindowDock.PrepareOpen(app_id, pid)` before `BEFORE_REDRAW` placement and `Focus.RestoreFocus()` when closing. | Client decorations (no server-side titlebar on GNOME Wayland), opaque background, centered `520×600` resizable window (`440×420` minimum) with a CSD header bar (app icon, title, draggable/double-click-to-maximize/right-click-menu title region, minimize, maximize/restore, and close buttons) and invisible edge/corner resize handles; distinct `app_id` prevents `pastepaw-rust@local` from docking it to the bottom edge. |
| Windows 11 26H2+ (`windows.rs` + `windows_shell.rs`) | Borderless non-resizable `WindowKind::PopUp` (`WS_EX_TOOLWINDOW \| WS_EX_TOPMOST`), opaque background, bottom-docked to the cursor monitor's work area (`display.visible_bounds()`, fixed `layout::PANEL_HEIGHT = 282px`, full monitor width, `1px` top border). Auto-closes on window deactivation. | Native titlebar (uses embedded Win32 icon resource ID `1`), opaque background, centered `520×600` resizable window (`440×420` minimum). |

`window_shell/{linux,windows}.rs` remain unconditionally compiled because they depend only on portable GPUI types; Linux-only `zbus` calls live in `window_shell/linux_shell.rs`, and Windows-only monitor lookup lives in `window_shell/windows_shell.rs`.

### Icons & Desktop Integration

- **Linux (Ubuntu 26.04+ GNOME Wayland)**: Mutter/GNOME Shell 50 does not advertise `xdg_toplevel_icon_manager_v1` and GPUI's `WindowOptions.icon` is X11-only. Installed `.deb` packages supply `pastepaw-rust.desktop` (`NoDisplay=false`), `pastepaw-rust-settings.desktop` (`NoDisplay=true`), and `hicolor` PNG icons (`32/64/128/256`, with `256x256` from `128x128@2x.png`) under `/usr/share/`, matching both `app_id` values with zero Shell prototype patches. Local `cargo run` sessions do not write into `~/.local/share/`.
- **Windows 11 26H2+**: GPUI's Windows backend loads `LoadImageW(module, PCWSTR(1), IMAGE_ICON, ...)` for `WNDCLASSW.hIcon`. `build.rs` embeds `dependencies/assets/icons/icon.ico` as resource ID `1` via `winresource`.

### `src/ui/tray/`

Both platforms expose the same interaction contract:
- **Left single-click / Right single-click**: open context menu (`PastePaw v0.1.0` disabled, `History Panel` toggle, `Save History` manual JSONL flush, `Settings` open/focus singleton, separator, `Quit`).
- **Left double-click**: open/focus Settings window (`TrayEvent::OpenSettings`).
- **Tray icon appearance**: configured in Settings via `TrayIconMode` (`light` = white paw `tray_white.png`, `dark` = dark paw `tray.png`, `follow_theme` default = follows the app's resolved theme: light app -> white paw `tray_white.png`, dark app -> dark paw `tray.png`). When `theme = system` and `tray_icon = follow_theme`, OS app-appearance changes update the tray icon even with no windows open.

| Target | Module | Implementation |
| --- | --- | --- |
| Ubuntu 26.04+ GNOME Wayland | `src/ui/tray/linux.rs` | Pure-Rust `zbus` `org.kde.StatusNotifierItem` + `com.canonical.dbusmenu` + `png` ARGB32 pixmap decoding + `org.freedesktop.portal.Settings` `color-scheme` read/watch (`1` = dark, `0`/`2` = light, matching GPUI) (zero GTK/libayatana C dependencies). |
| Windows 11 26H2+ | `src/ui/tray/windows.rs` | Direct Win32 `Shell_NotifyIconW` on a hidden top-level `WS_POPUP` window (receives broadcast `WM_SETTINGCHANGE` `"ImmersiveColorSet"` and custom `WM_UPDATE_APPEARANCE` for live tray icon refresh via `NIM_MODIFY`, plus `TaskbarCreated` to re-add after Explorer restarts), `GetDoubleClickTime()` timer to separate left single-click menu from double-click, `CreateIconFromResourceEx` PNG icons, and `AppsUseLightTheme` registry read (matching GPUI app appearance). |

### `src/ui/hotkey/`

Both platforms start intercepting `Win+V` / `Super+V` automatically on launch and share toggle + focus-restoration semantics in `src/main.rs`:
- If History Panel is closed: capture previous foreground window, open on cursor/active monitor, and focus it.
- If History Panel is open: call `window_shell::restore_focus()` and close via `window.remove_window()`.
- Auto-repeat is ignored.

| Target | Module | Implementation |
| --- | --- | --- |
| Ubuntu 26.04+ GNOME Wayland | `src/ui/hotkey/linux.rs` + `pastepaw-rust@local` | The extension exposes generic `org.pastepaw.ShellHelper.Hotkey` primitives (no hardcoded `<Super>v`). On startup and Settings **Hotkey** repair, Rust calls `RegisterHotkey("<Super>v", true)` (which removes `<Super>v` from the 5 standard GNOME keybinding schemas + `custom-keybindings` and grabs it in `Shell.ActionMode.NORMAL` with `IGNORE_AUTOREPEAT`), queries `GetHotkeyStatus("<Super>v")` when opening Settings, and subscribes to `HotkeyActivated(accelerator)` and `HotkeyStatusChanged(accelerator, status)`. Registered hotkeys stay in memory until unregistered or the extension is disabled; `release()` is a no-op. |
| Windows 11 26H2+ | `src/ui/hotkey/windows.rs` | Dedicated message-only window thread calling `RegisterHotKey(MOD_WIN \| MOD_NOREPEAT, 'V')` and emitting live `HotkeyStatus` updates. If occupied, ensures `DisabledHotkeys` contains `V` and `EnableClipboardHistory = 0`, confirms before restarting `explorer.exe`, warns once on startup if another program still holds `Win+V` (pointing to **Settings -> Hotkey**), and reports Settings-triggered repair results inline without extra occupied popups. Uninstaller (`pastepaw-rust.iss`) removes `V` from `DisabledHotkeys` and restores `EnableClipboardHistory = 1`. |

### `src/ui/paste/`

| Target | Module | Implementation |
| --- | --- | --- |
| Ubuntu 26.04+ GNOME Wayland | `src/ui/paste/linux.rs` + `pastepaw-rust@local` | Calls `org.pastepaw.ShellHelper.Input.SendPaste("auto", 40)` over session D-Bus on a background thread; the extension waits for any pending `RestoreFocus`, then schedules `Clutter.VirtualInputDevice` (`Ctrl+Shift+V` for known terminals, `Shift_L` + `Insert` otherwise). |
| Windows 11 26H2+ | `src/ui/paste/windows.rs` | Spawns a background thread that polls `GetForegroundWindow()` until focus leaves the PastePaw process, waits briefly for the input queue to settle, and injects `VK_SHIFT` + extended `VK_INSERT` via `SendInput`. |

### `src/core/clipboard/`

Both platforms run automatically on startup, ignore pre-existing clipboard contents, capture `source_app` immediately on change, prioritize `Image > file:// URI > plain text`, preserve non-empty text verbatim while skipping whitespace-only text, enforce fixed caps of 20 MiB images / 2 MiB text, apply no sensitive-hint filtering, and completely suppress **Self-Paste** / `TextInput` writes (neither inserting nor bumping timestamps).

| Target | Module | Implementation |
| --- | --- | --- |
| Ubuntu 26.04+ GNOME Wayland | `src/core/clipboard/linux.rs` + `pastepaw-rust@local` | Startup verifies `ProtocolVersion == 1`. Subscribes to metadata-only `org.pastepaw.ShellHelper.Clipboard.ClipboardChanged(seq, mime_types, source_app, source_pid, owner_client, tag)` (`Meta.Selection`, `SELECTION_CLIPBOARD` only), skips signals where `owner_client == "pastepaw-rust"`, selects `image/png > text/uri-list > text/plain;charset=utf-8 > text/plain`, and pulls bytes via `Read(seq, mime)`. All writes (images, clip text, and `TextInput` `Ctrl+C/X/V`) call `SetContent(mime, data, { client_id: "pastepaw-rust" })` via `Meta.SelectionSourceMemory` with zero GPUI clipboard fallback. |
| Windows 11 26H2+ | `src/core/clipboard/windows.rs` | Hidden `HWND_MESSAGE` thread calling `AddClipboardFormatListener` (`WM_CLIPBOARDUPDATE`). Queries `GetClipboardOwner` (fallback `GetForegroundWindow`) for `source_app` and self-PID suppression; reads registered `PNG` (fallback `CF_DIBV5`/`CF_DIB` encoded to PNG) > `CF_HDROP` (`file:///` URIs) > `CF_UNICODETEXT`. |

## 5. Deferred Core Work

- **Clip** editing and automatic/background save triggers
- OpenAI-compatible AI client & settings persistence
- Future platform adapters under `src/platform/{linux,windows}/` kept separate from `gpui`

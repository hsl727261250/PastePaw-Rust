# Architecture Design: pastepaw-rs (UI Stage)

Rewriting `/home/hsl/project/PastePaw` (Tauri 2 + React + Windows-only) as a **Rust + GPUI** desktop application targeting strictly **Windows 11 26H2+** and **Ubuntu 26.04 + GNOME Wayland+**.

## 1. Current Stage: UI Only

The project is currently focused solely on completing the **GPUI UI layer** and visual interactions using local demo data:
- Core modules (`src/app/`, `src/domain/`, `src/infra/`, `src/platform/`) have been removed from the repository for now.
- Storage, clipboard capture, deduplication, auto-paste, global hotkeys, and AI requests are deferred until the UI is finished.

> **Current build note:** `src/lib.rs`, `src/main.rs`, and `src/ui/{demo.rs, shell/main_view.rs, components/clip_card.rs, components/clip_list.rs}` still reference the removed `app`/`domain`/`infra`/`platform` modules. Replacing those references with UI-local types/state is the prerequisite to compile and preview the standalone UI.

## 2. Development Principles

1. **Exact target platforms only**: Support strictly **Windows 11 26H2+** and **Ubuntu 26.04 + GNOME Wayland+**. Keep code targeted to these two environments without legacy OS, X11, or fallback compatibility layers; fail compilation on unsupported targets.
2. **Zero extra configuration**: Minimize user-facing knobs and avoid speculative policy or settings structs. Each platform uses its own fixed defaults or computed behavior directly.
3. **UI-first, staged execution**: Finish the GPUI interface and interactions before introducing core business logic, persistence, OS hooks, or network clients.
4. **Minimal platform seam, shared UI**: Keep `src/ui/shell/` and `src/ui/components/` platform-agnostic and free of `#[cfg(target_os = ...)]`. Isolate OS-specific GPUI window creation and outer framing inside `src/ui/window_shell/`.
5. **Minimum complexity**: Add a seam only where Windows and Ubuntu GNOME Wayland actually diverge; prefer direct platform implementations and element composition over wrapper traits or duplicated views.

## 3. Current Repository Layout

```text
├── assets/demo/                     # Demo screenshots used by preview clip cards
├── contrib/gnome-extension/
│   └── pastepaw-rs@local/           # GNOME Shell 50 bottom-dock helper (Ubuntu 26.04+ Wayland)
├── docs/
│   ├── agents/                      # Skill/tracker/domain doc conventions
│   └── architecture.md              # This document
└── src/
    ├── main.rs                      # Entry shell (still references deleted core modules)
    ├── lib.rs                       # Module declarations (still declares deleted core modules)
    └── ui/                          # GPUI presentation layer
        ├── layout.rs                # Shared panel/card metrics
        ├── theme.rs                 # ThemeTokens and color helpers
        ├── icons.rs                 # Embedded SVG icons
        ├── demo.rs                  # Preview demo clips & folders
        ├── actions.rs               # Keyboard actions
        ├── window_shell/            # Cross-platform GPUI window-shell seam
        │   ├── mod.rs               # APP_ID, window_options, frame_panel
        │   ├── linux.rs             # Ubuntu 26.04+ GNOME Wayland floating panel & bottom-dock options
        │   └── windows.rs           # Windows 11 26H2+ native framed window & options
        ├── shell/main_view.rs       # Platform-agnostic root view + ActiveOverlay
        └── components/              # Platform-agnostic GPUI components
            ├── control_bar.rs       # Search, folder pills, and actions
            ├── clip_list.rs         # Horizontal clip strip (loading / empty states)
            ├── clip_card.rs         # Text/Image preview card
            ├── ai_panel.rs          # Ask AI overlay panel
            └── ai_settings_modal.rs # Base URL / Model / API Key overlay
```

## 4. Cross-Platform UI Split (`src/ui/window_shell/`)

Most UI code is shared GPUI rendering in `src/ui/shell/` and `src/ui/components/`. Platform differences live behind two functions in `src/ui/window_shell/`:

| Target | Module | Behavior |
| --- | --- | --- |
| Ubuntu 26.04+ GNOME Wayland | `src/ui/window_shell/linux.rs` | Client decorations, transparent background, bottom-docked bounds (`layout::WINDOW_HEIGHT` = `282px`, matching `contrib/gnome-extension/pastepaw-rs@local/`), `8px` outer margin, `16px` rounded panel border/shadow, `app_id = "pastepaw-rs"`. |
| Windows 11 26H2+ | `src/ui/window_shell/windows.rs` | Native titlebar, opaque background, centered bounds (`layout::PANEL_HEIGHT` = `266px`), panel rendered flush inside the OS frame. |

Maintenance rules:
1. Keep platform dispatch strictly inside `src/ui/window_shell/mod.rs`, failing compilation with `compile_error!` on unsupported targets.
2. Keep `window_shell/linux.rs` and `window_shell/windows.rs` unconditionally compiled while they depend only on portable GPUI types, so `cargo test` type-checks both targets from either host. Gate only future raw OS calls (e.g., Win32 DWM) when introduced.
3. Implement each target's fixed defaults directly inside `linux.rs` and `windows.rs` instead of threading policy/config structs through `MainView`.
4. Compose differing per-OS controls via element slots or values returned by `window_shell` instead of duplicating entire views or components.

## 5. Next UI Steps & Deferred Core Work

### Current UI Stage
1. Decouple `src/lib.rs`, `src/main.rs`, and `src/ui/` from the deleted `app`/`domain`/`infra`/`platform` modules using minimal UI-local types so the standalone UI compiles and runs.
2. Complete GPUI interactions and visual polish (keyboard navigation, search input, card selection/actions, scroll feel, `AiPanel`, `AiSettingsModal`).
3. Verify window framing and layout on both Ubuntu 26.04+ GNOME Wayland and Windows 11 26H2+.

### Deferred Until After UI
- Clipboard capture & deduplication (`ContentHash`, `Self-Paste`)
- SQLite metadata storage & on-disk PNG storage
- Global hotkey toggle, foreground focus restoration, and auto-paste injection (`Shift+Insert` / `Ctrl+V`)
- OpenAI-compatible AI client & settings persistence
- Future platform adapters under `src/platform/{linux,windows}/` kept separate from `gpui`

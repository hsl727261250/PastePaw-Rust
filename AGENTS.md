## Development principles

Target strictly **Windows 11 26H2+** and **Ubuntu 26.04 + GNOME Wayland+**; fail compilation on unsupported targets.

- **Pre-release stage (`0.1.0`)**: The project is in greenfield `0.1.0` development with no released versions. Do not add backward-compatibility shims, migrations, or legacy protocol fallbacks; evolve interfaces directly and keep extension versions at the minimum (`metadata.json` `"version": 1` + `"version-name": "0.1.0"`, `ProtocolVersion = 1`).
- **Current stage (UI only)**: Focus solely on the GPUI UI in `src/ui/` (organized by domain contexts: `tray/`, `hotkey/`, `paste/`, `settings/`, `history/`, `ai/`, `shared/`, and `window_shell/`). Core modules (`app`/`domain`/`infra`/`platform`) are intentionally removed; defer storage, clipboard capture, and AI requests until the UI is done.
- **Zero extra configuration**: Use each platform's fixed defaults or computed behavior directly rather than user-facing knobs or speculative policy/config structs.
- **Shared UI, minimal seam**: Keep `src/ui/{history,settings,ai,shared}/` platform-agnostic. Route platform window options and outer framing solely through `src/ui/window_shell/` (`window_options`, `settings_window_options`, `frame_panel`, `frame_settings`), keeping `linux.rs` and `windows.rs` unconditionally compiled while portable. Route OS-native tray, global hotkey, and `Shift+Insert` paste injection backends strictly through `src/ui/tray/{linux,windows}.rs`, `src/ui/hotkey/{linux,windows}.rs`, and `src/ui/paste/{linux,windows}.rs`.
- **Minimum complexity**: Keep each domain context flat unless genuine separation is needed. Introduce seams only where the two target platforms actually diverge; prefer direct implementations and composition over wrapper traits or duplicated views.
- **License**: `GPL-3.0-only` (see `LICENSE` and `README.md`).

Read `docs/architecture.md` before changing UI layout, window framing, platform-specific code, or module boundaries.

## Agent skills

### Issue tracker

GitHub Issues in `hsl727261250/PastePaw-Rust` (via `gh` CLI). See `docs/agents/issue-tracker.md`.

### Triage labels

Default five canonical labels (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context (`GLOSSARY.md` and `docs/adr/` at the repo root). See `docs/agents/domain.md`.

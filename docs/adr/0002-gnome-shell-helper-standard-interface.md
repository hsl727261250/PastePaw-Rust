# Standardize the GNOME Shell helper extension as the sole Linux clipboard backend

On Ubuntu 26.04+ / GNOME Shell 50 (Mutter 18), `pastepaw-rust@local` evolves from a PastePaw-specific window-dock helper into a generic, single-client desktop helper exposing six D-Bus interfaces under `/org/pastepaw/ShellHelper` (`ProtocolVersion = 1` during the `0.1.0` greenfield stage with no backward-compatibility burden), while `pastepaw-rs` routes **all** Ubuntu clipboard reads and writes (history panel **Clip** copy/paste and `TextInput` `Ctrl+C/X/V`) exclusively through that extension with no GPUI clipboard dependency or fallback.

## Considered Options

- **Keep plain text on GPUI and route only images through the extension** (earlier draft in `docs/wayland-clipboard-write-spec.md`): rejected because it preserves dual clipboard paths on Linux, still depends on GPUI's focus/serial-gated `wl_data_device` writer, and keeps the extension tied to PastePaw-specific `is_self` / size / MIME policies.
- **`wl-clipboard-rs` (`ext-data-control-v1` / `zwlr-data-control-v1`)**: rejected because Mutter 18 exposes neither data-control protocol (only `wl_data_device_manager` and `zwp_primary_selection_device_manager_v1`), so `wl-clipboard-rs` fails with `Error::MissingProtocol`.
- **Multi-MIME writes via GJS `Meta.SelectionSource` subclassing**: rejected because GJS does not support overriding `vfunc_read_async` (callback parameter restriction), and single-MIME `Meta.SelectionSourceMemory` covers current PastePaw requirements without introducing a Mutter-ABI-coupled C/GObject helper library.
- **Persistent `org.freedesktop.portal.Clipboard` (`RemoteDesktop`) session**: rejected because it introduces a consent prompt and permanent desktop status indicator.
- **Push raw clipboard bytes inside `ClipboardChanged` signals**: rejected in favor of metadata notification (`ClipboardChanged`) plus pull (`Read(seq, mime)`) with no history cache (`StaleSelection` on mismatch), keeping the extension free of business MIME priorities and byte limits.
- **Split into a separate repository and rename UUID / D-Bus bus immediately**: deferred; keep `pastepaw-rust@local` and `org.pastepaw.ShellHelper` in this repo while splitting sub-interfaces cleanly (`Clipboard`, `Input`, `Focus`, `WindowDock`, `Hotkey`) and removing hardcoded `pastepaw-rust` / `282` / `<Super>v` / `is_self` assumptions.

## Consequences

- `pastepaw-rust@local` is a **hard startup dependency** on Ubuntu 26.04+: `pastepaw-rs` verifies the service and `ProtocolVersion == 1` on launch and displays a GPUI error dialog before exiting `1` if missing or incompatible. Because the project is in greenfield `0.1.0` development with no released versions, interface changes are made directly without compatibility shims. Runtime disconnection logs errors and degrades safely without crashing or falling back to GPUI.
- Because the extension performs no hardcoded `is_self` checks, callers pass optional `client_id` / `tag` on `SetContent` and match `owner_client` / `tag` / `source_pid` on `ClipboardChanged` themselves.
- `WindowDock` and `Hotkey` rules are held in memory across client exits (cleared on extension `disable()` or Shell restart) and re-registered by the client on startup; GNOME conflicting system shortcuts are removed only when `steal_system_binding` is explicitly `true`.
- Live verification on Ubuntu 26.04 GNOME Shell 50 must confirm that `Meta.SelectionSourceMemory('text/plain;charset=utf-8', ...)` pastes cleanly into XWayland apps and terminals.
- If rich text or multi-MIME publishing is later un-deferred, a new v2 write method (e.g. `SetContents`) can be added alongside `SetContent` without breaking single-MIME callers.

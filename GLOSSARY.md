# PastePaw

PastePaw is a local clipboard history manager targeting strictly **Windows 11 26H2+** and **Ubuntu 26.04 + GNOME Wayland+**. It captures text and images the user copies, lets the user select items to auto-paste into the previous app, and lets the user ask AI about selected text clips.

> **Current stage:** UI-only (`src/ui/` divided into `tray/`, `settings/`, `history/`, `ai/`, `shared/`, and `window_shell/`). Core modules (`app`, `domain`, `infra`, `platform`) are intentionally removed while the GPUI interface is completed. The domain terms below are preserved for the later core implementation stage.

## Language

**Clip**:
A single captured snapshot of clipboard content, deduplicated by its **Content Hash**.
_Avoid_: Record, entry, item (when referring to the domain entity)

**Clip Content**:
The payload of a **Clip**, limited initially to plain text or a PNG image.
_Avoid_: Blob, raw data, payload string

**Content Hash**:
The fingerprint computed from a **Clip**'s canonical content bytes, used to ignore unchanged clipboard events and deduplicate repeated copies.
_Avoid_: Checksum, signature

**Self-Paste**:
Writing an existing **Clip** back to the system clipboard from inside PastePaw itself, which must not be re-ingested as a new **Clip**.
_Avoid_: Echo event, loop copy

**Paste Method**:
The simulated key chord injected after hiding PastePaw to insert a selected **Clip** into the previously focused application (`Shift+Insert` or `Ctrl+V`).
_Avoid_: Shortcut (reserve "hotkey" for toggling PastePaw)

**AI Request**:
A user prompt paired with a selected text **Clip**'s content, sent to an OpenAI-compatible endpoint to produce an answer.
_Avoid_: Job, command

> Previewed in UI only (`src/ui/history/demo.rs` & `src/ui/tray/`): Folders, All View, Source App display, system tray icon and context menu, minimal Settings window shell. Deferred until after UI stage: core storage/capture/auto-paste/AI modules, Rich Text (HTML/RTF), Ghost Clip, Ignored App, Stable Hash, Retention Policy, persisted AI annotations, multi-theme switching, i18n, updater.

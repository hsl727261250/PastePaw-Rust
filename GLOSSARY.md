# PastePaw (Phase 1)

PastePaw is a local clipboard history manager that captures text and images the user copies, lets the user select items to auto-paste into the previous app, and lets the user ask AI about selected text clips.

## Language

**Clip**:
A single captured snapshot of clipboard content, deduplicated by its **Content Hash**.
_Avoid_: Record, entry, item (when referring to the domain entity)

**Clip Content**:
The payload of a **Clip**, limited in Phase 1 to plain text or a PNG image.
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

> Deferred beyond Phase 1: Folders, All View, Source App, Ghost Clip, Ignored App, Rich Text (HTML/RTF), Stable Hash, Retention Policy, persisted AI annotations, themes, i18n, tray, updater.

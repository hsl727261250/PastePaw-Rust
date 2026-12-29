# PastePaw

PastePaw is a local clipboard history manager targeting strictly **Windows 11 26H2+** and **Ubuntu 26.04 + GNOME Wayland+**. It captures text and images the user copies, organizes them into **Default History** or user-created **Folder**s, lets the user select items to auto-paste into the previous app, and lets the user ask AI about selected text clips.

> **Current stage:** Core history management (`src/core/`) provides in-memory partitions, single-partition search, system clipboard capture with **Self-Paste** suppression (`src/core/clipboard/`), and JSONL + external PNG persistence with manual save, wired directly into the GPUI interface (`src/ui/history/`) for live updates, partition switching, search, clip pinning/unpinning, moving clips to custom **Folder**s, clip deletion, and **Folder** management.

## Language

**Clip**:
A single captured snapshot of clipboard content, owned exclusively by either **Default History** or one **Folder**, and identified by its **Content Hash** for deduplication in **Default History**.
_Avoid_: Record, entry, item (when referring to the domain entity)

**Clip Content**:
The payload of a **Clip**, limited initially to plain text or a reference to an external PNG image file.
_Avoid_: Blob, raw data, payload string

**Content Hash**:
The MD5 fingerprint computed from a **Clip**'s canonical content bytes, used to deduplicate repeated copies inside **Default History**, deduplicate moves into a **Folder**, and name external PNG image files.
_Avoid_: Checksum, signature

**Default History**:
The built-in clipboard history partition that receives newly captured **Clip**s, deduplicates by **Content Hash**, and caps unpinned **Clip**s at 1,000.
_Avoid_: All Clips, All View, global list

**Folder**:
A user-created named partition that owns its **Clip**s separately from **Default History** with no automatic eviction cap, persisted in its own file and loaded on demand.
_Avoid_: Category, tag, group

**Self-Paste**:
Writing an existing **Clip** back to the system clipboard from inside PastePaw itself, which must not be re-ingested as a new **Clip**.
_Avoid_: Echo event, loop copy

**Paste Method**:
The simulated key chord injected after hiding PastePaw to insert a selected **Clip** into the previously focused application (`Shift+Insert` or `Ctrl+V`).
_Avoid_: Shortcut (reserve "hotkey" for toggling PastePaw)

**AI Request**:
A user prompt paired with a selected text **Clip**'s content, sent to an OpenAI-compatible endpoint to produce an answer.
_Avoid_: Job, command

> Deferred: **Clip** editing, Rich Text (HTML/RTF), Ghost Clip, Ignored App, Retention Policy UI, automatic background saving, persisted AI annotations, multi-theme switching, i18n, updater.

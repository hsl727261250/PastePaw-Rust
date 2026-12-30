# PastePaw

PastePaw is a local clipboard history manager targeting strictly **Windows 11 26H2+** and **Ubuntu 26.04 + GNOME Wayland+**. It captures text and images the user copies, organizes them into **Default History** or user-created **Group**s, lets the user select items to auto-paste into the previous app, and lets the user ask AI about selected text clips.

> **Current stage:** Core history management (`src/core/`) provides in-memory partitions, single-partition search, system clipboard capture with **Self-Paste** suppression (`src/core/clipboard/`), and JSONL + external PNG persistence with manual save, wired directly into the GPUI interface (`src/ui/history/`) for live updates, partition switching, search, clip pinning/unpinning, moving clips to custom **Group**s, clip deletion, and **Group** management.

## Language

**Clip**:
A single captured snapshot of clipboard content, owned exclusively by either **Default History** or one **Group**, and identified by its **Content Hash** for deduplication in **Default History**.
_Avoid_: Record, entry, item (when referring to the domain entity)

**Clip Content**:
The payload of a **Clip**, limited initially to plain text or a reference to an external PNG image file.
_Avoid_: Blob, raw data, payload string

**Content Hash**:
The MD5 fingerprint computed from a **Clip**'s canonical content bytes, used to deduplicate repeated copies inside **Default History**, deduplicate moves into a **Group**, and name external PNG image files.
_Avoid_: Checksum, signature

**Default History**:
The built-in clipboard history partition that receives newly captured **Clip**s, deduplicates by **Content Hash**, and caps unpinned **Clip**s at 1,000.
_Avoid_: All Clips, All View, global list

**Group**:
A user-created named partition (up to 100 custom **Group**s with unique trimmed, case-insensitive names) that owns its **Clip**s separately from **Default History** and shares the same 1,000-unpinned-**Clip** eviction cap (enforced on mutations, not on load), persisted in its own file (`groups/<group_id>.jsonl`, indexed in `groups.json`) and loaded on demand.
_Avoid_: Category, tag, folder

**Self-Paste**:
Writing an existing **Clip** back to the system clipboard from inside PastePaw itself, which must not be re-ingested as a new **Clip**.
_Avoid_: Echo event, loop copy

**Paste Method**:
The simulated key chord injected after hiding PastePaw to insert a selected **Clip** into the previously focused application (`Shift+Insert` or `Ctrl+V`).
_Avoid_: Shortcut (reserve "hotkey" for toggling PastePaw)

**AI Request**:
A user prompt paired with a selected text **Clip**'s content, sent to an OpenAI-compatible endpoint to produce an answer.
_Avoid_: Job, command

## History Panel UI

**Control Bar**:
The top horizontal strip of the history panel holding search, the scrollable row of **Group Pill**s, inline group input, and add/more action buttons.
_Avoid_: Header bar, toolbar, tab bar

**Group Pill**:
The rounded-full button representing **Default History** or a **Group** inside the **Control Bar**, colored deterministically from the web-safe palette (slate for **Default History**).
_Avoid_: Group button, group tab, folder pill, badge, chip

**Pill Slot**:
The interactive wrapper around each **Group Pill** that handles hover, click, and context-menu events, provides spacing between pills, and anchors the **Active Indicator**.
_Avoid_: Group background, pill container, button margin box

**Focus Border**:
The crisp white border drawn on the selected **Group Pill** to highlight the active partition without adding an outer tinted background or persistent glow.
_Avoid_: Focus halo, outer ring, glow

**Active Indicator**:
The thin, top-rounded bar anchored to the bottom center of the selected **Pill Slot** in a slightly darkened shade of the **Group Pill**'s color (Material Design tabs style), inset inside the pill's rounded ends rather than matching full pill width.
_Avoid_: Underline, bottom border, highlight strip

> Deferred: **Clip** editing, Rich Text (HTML/RTF), Ghost Clip, Ignored App, Retention Policy UI, automatic background saving, persisted AI annotations, updater.

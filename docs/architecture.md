# Architecture Design: pastepaw-rs (Phase 1)

Rewriting `/home/hsl/project/PastePaw` (Tauri 2 + React + Windows-only) as a **Rust + GPUI** desktop application targeting **Windows** and **Linux (Wayland / X11)**.

## 1. Phase 1 Scope

Included in Phase 1:
1. **Clipboard history management**: capture plain text and PNG images, deduplicate by content hash, list/search/paginate, delete single clip, clear all.
2. **Select & auto-paste**: write the selected clip (text or image) back to the system clipboard, hide the window, restore previous foreground focus, and inject `Shift+Insert` or `Ctrl+V` (with global hotkey toggle).
3. **Select & ask AI**: pick a text clip, enter a question (or choose a quick prompt), call an OpenAI-compatible endpoint (`base_url`, `api_key`, `model`), display the answer.

Explicitly deferred from Phase 1:
- Folders, drag-to-folder, and folder counts
- Rich text (HTML / RTF), URL / file clip variants
- Source app name, executable, icon extraction, Ghost Clip, and Ignored Apps
- Persisted AI annotations and customizable prompt/title editors
- System tray, auto-updater, multi-theme switching, Mica/DWM rounded corners, slide animations, multi-language i18n, and separate settings window

## 2. Module Layout & Dependency Direction

Single Cargo crate with strict one-way dependencies (`src/domain/` has zero imports from `gpui`, `infra`, `platform`, or `ui`):

```text
ui/  ──►  app/  ──►  domain/  ◄──  infra/
                         ▲
                         └───────  platform/
```

```text
src/
├── main.rs                      # Composition root: wires services and opens MainView
├── lib.rs                       # Crate module declarations
├── domain/                      # Pure domain model, rules, and seam traits (ports)
│   ├── clip.rs                  # Clip, ClipId, ContentHash, ClipContent (Text | Image), ImageMeta, ClipSummary, ClipQuery
│   ├── ai.rs                    # AiSettings, AiRequest, QuickPrompt
│   ├── settings.rs              # AppSettings (hotkey, paste_method, max_items, ai)
│   ├── ingestion.rs             # evaluate_capture: unchanged hash, self-paste suppression, bump vs insert
│   ├── ports.rs                 # ClipRepository, ImageStore, SettingsStore, ClipboardPort, InputInjector, AiClient, WindowControl
│   └── error.rs                 # DomainError
├── app/                         # Application use-case services
│   ├── state.rs                 # AppEvent
│   ├── clip_service.rs          # list/get/count/delete/clear_all/paste (auto-paste sequence)
│   ├── settings_service.rs      # In-memory cache + SettingsStore sync
│   ├── ingestion_coordinator.rs # Self-paste tracking, capture evaluation, persistence
│   ├── ai_service.rs            # Ask AI orchestration for text clips
│   └── window_controller.rs     # Minimal show/hide/toggle with RAII transition guard
├── infra/                       # Non-OS adapters
│   ├── storage/
│   │   ├── sqlite.rs            # SQLite schema (`clips`, `clip_images`)
│   │   ├── clip_repo.rs         # ClipRepository adapter
│   │   └── image_store.rs       # On-disk PNG storage (`images/<clip_id>.png`)
│   ├── settings_store.rs        # settings.json persistence
│   └── ai_client.rs             # OpenAI-compatible HTTP client
├── platform/                    # OS adapters (Linux & Windows)
│   ├── linux/{clipboard,hotkey,input,window}.rs
│   └── windows/{clipboard,hotkey,input,window}.rs
└── ui/                          # GPUI presentation layer (single dark theme)
    ├── layout.rs                # Shared panel/card metrics
    ├── theme.rs                 # ThemeTokens
    ├── actions.rs               # Keyboard actions
    ├── shell/main_view.rs       # Root view + ActiveOverlay (AskAi | AiSettings)
    └── components/
        ├── control_bar.rs       # Search, item count, AI Settings, Clear
        ├── clip_list.rs         # Horizontal clip strip (loading / empty states)
        ├── clip_card.rs         # Text/Image preview card
        ├── ai_panel.rs          # Ask AI overlay panel
        └── ai_settings_modal.rs # Base URL / Model / API Key overlay
```

## 3. Core Flows

### Clipboard Ingestion (Text & Image)
1. Platform clipboard watcher captures text or PNG image bytes and computes `ContentHash`.
2. `IngestionCoordinator` calls `domain::ingestion::evaluate_capture(...)`:
   - Same as `last_hash` → ignore.
   - Matches `ignore_hash` (self-paste) → ignore.
   - Already in DB → bump `created_at` to top.
   - Otherwise → save PNG via `ImageStore` (if image) and insert into `clips` (+ `clip_images`).

### Auto-Paste
1. UI invokes `clip_service.paste(clip_id)`.
2. Service loads the clip (and PNG bytes from `ImageStore` for images), writes to `ClipboardPort`, marks self-paste hash, and bumps `created_at`.
3. `window_controller.hide()` hides PastePaw, restores previous foreground window, and calls `InputInjector::send_paste(method)`.

### Ask AI
1. User selects a text clip and opens `AiPanel` with a prompt (or `QuickPrompt`).
2. `ai_service.ask_about_clip(clip_id, prompt)` validates non-empty prompt, text content, and API key, then calls `AiClient::ask`.
3. `AiPanel` renders the answer for viewing/copying.

## 4. Recommended Implementation Order

1. **Storage & hashing**: add SQLite, `serde`, `sha2`, `uuid`, `chrono` and complete `infra::storage` + `infra::settings_store`.
2. **Platform clipboard + auto-paste**: implement `clipboard.rs`, `input.rs`, `hotkey.rs`, `window.rs` for your primary OS first (Linux or Windows).
3. **GPUI interactions**: wire keyboard navigation, search input, card click/double-click paste, delete, and image rendering.
4. **AI client & overlays**: add HTTP client (`reqwest`) and wire `ai_panel` + `ai_settings_modal`.

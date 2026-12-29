# Store clipboard history as per-folder JSONL files with external MD5 PNGs

Instead of the previously deferred SQLite database, PastePaw stores clipboard history under `~/.pastepaw-rust/history/` as one `default.jsonl` file, a `folders.json` registry, one lazy-loaded `folders/<folder_id>.jsonl` per user-created **Folder**, and external content-addressed PNG files at `images/<md5>.png` written immediately on capture. There is no cross-partition `All Clips` aggregation in memory: each **Clip** lives exclusively in either **Default History** or one **Folder**, and only **Default History** is loaded at startup and capped at 1,000 unpinned **Clip**s.

## Considered Options

- **SQLite metadata store** (previous plan in `docs/architecture.md`): rejected for now to minimize dependencies and complexity while keeping files directly inspectable and human-readable; 1,000-entry benchmarks showed ~2 ms streaming load, ~4 MiB full-index heap, ~2.56 ms atomic rewrite, and sub-100 us pre-lowercased search.
- **Single JSONL file with an in-memory `All Clips` view**: rejected because a single file grows unboundedly and cross-partition aggregation duplicates memory and lifecycle complexity.
- **Immediate auto-save / append-only log**: rejected for the initial core milestone in favor of explicit manual save (`Save History` in the tray menu) using atomic temp-write + `sync_data` + `rename` per dirty JSONL partition, while external PNG bytes are still flushed directly to disk on capture to keep RAM bounded.
- **SHA-256 for image filenames and content hashes**: rejected in favor of MD5 because local deduplication and content-addressed filenames have no adversarial threat model and MD5 minimizes CPU cost and filename length.

## Consequences

- `default.jsonl` and each `folders/<folder_id>.jsonl` stay small and isolated; renaming a **Folder** never renames its file because filenames use UUID `folder_id`.
- Orphaned PNG deletion and deleted **Folder** file removal happen only during explicit `save()`, scanning loaded partitions plus any unloaded `folders/<id>.jsonl` files for `<md5>.png` byte references so lazy loading never deletes a PNG still used elsewhere.
- Switching to a different persistence trigger (debounced auto-save or exit flush) later only requires calling `HistoryStore::save()` from those call sites without changing the on-disk format.

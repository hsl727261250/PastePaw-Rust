//! Clipboard history management core.
//!
//! Each `Clip` lives exclusively in either `Default History` (`default.jsonl`, capped at 1,000
//! unpinned clips and deduplicated by MD5 `ContentHash`) or one lazily-loaded `Folder`
//! (`folders/<folder_id>.jsonl`, uncapped). PNG payloads are written immediately to
//! `images/<md5>.png`; JSONL persistence, deleted folder removal, and orphan PNG cleanup happen
//! strictly on explicit `save()`.

pub mod clip;
pub mod clipboard;
pub mod file_io;
pub mod file_sync;
pub mod folder;
pub mod search;
pub mod settings;

use std::collections::HashSet;
use std::io::{self, ErrorKind};

pub use clip::{Clip, ClipId, ClipKind, ClipList, ContentHash, DEFAULT_MAX_UNPINNED, TimestampMs};
pub use file_io::HistoryPaths;
pub use folder::{Folder, FolderId, FolderMeta};
pub use search::{SearchEntry, SearchIndex};
pub use settings::AppSettings;

/// Selects either the built-in `Default History` or one user-created `Folder`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PartitionTarget {
    Default,
    Folder(FolderId),
}

/// Summary returned by [`HistoryStore::save`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveReport {
    pub default_saved: bool,
    pub folders_saved: usize,
    pub folders_deleted: usize,
    pub folders_meta_saved: bool,
    pub images_deleted: usize,
}

/// Coordinates `Default History`, lazily-loaded `Folder`s, single-partition search,
/// immediate external PNG writes, and explicit manual JSONL saves.
#[derive(Debug)]
pub struct HistoryStore {
    paths: HistoryPaths,
    default: ClipList,
    folders: Vec<Folder>,
    folders_meta_dirty: bool,
    pending_deleted_folders: Vec<FolderId>,
    pending_removed_images: HashSet<ContentHash>,
}

impl HistoryStore {
    /// Opens `~/.pastepaw-rust/history/`, loading only `default.jsonl` and `folders.json`.
    pub fn open_default() -> io::Result<Self> {
        Self::open(HistoryPaths::default_paths()?)
    }

    /// Opens an explicit history root directory, loading only `default.jsonl` and `folders.json`.
    pub fn open(paths: HistoryPaths) -> io::Result<Self> {
        let default_clips = file_io::jsonl::load_clips(&paths.default_jsonl())?;
        let mut metas = file_io::jsonl::load_folders(&paths.folders_json())?;
        metas.sort_unstable_by(|a, b| {
            a.sort_order
                .cmp(&b.sort_order)
                .then_with(|| a.created_at.cmp(&b.created_at))
        });

        let folders: Vec<Folder> = metas.into_iter().map(Folder::from_meta).collect();
        let default = ClipList::from_loaded(default_clips, Some(DEFAULT_MAX_UNPINNED), true);
        tracing::info!(
            root = %paths.root().display(),
            default_clips = default.len(),
            folders = folders.len(),
            "history store opened"
        );
        Ok(Self {
            paths,
            default,
            folders,
            folders_meta_dirty: false,
            pending_deleted_folders: Vec::new(),
            pending_removed_images: HashSet::new(),
        })
    }

    pub fn paths(&self) -> &HistoryPaths {
        &self.paths
    }

    pub fn folders(&self) -> &[Folder] {
        &self.folders
    }

    pub fn default_clips(&self) -> &[Clip] {
        self.default.clips()
    }

    pub fn is_dirty(&self) -> bool {
        self.default.is_dirty()
            || self.folders.iter().any(Folder::is_dirty)
            || self.folders_meta_dirty
            || !self.pending_deleted_folders.is_empty()
            || !self.pending_removed_images.is_empty()
    }

    /// Lazily loads a folder's JSONL file into memory if it has not been loaded yet.
    pub fn ensure_folder_loaded(&mut self, folder_id: &FolderId) -> io::Result<()> {
        let idx = self
            .folders
            .iter()
            .position(|f| &f.meta.id == folder_id)
            .ok_or_else(|| {
                io::Error::new(
                    ErrorKind::NotFound,
                    format!("folder not found: {}", folder_id.0),
                )
            })?;

        if self.folders[idx].is_loaded() {
            return Ok(());
        }

        let clips = file_io::jsonl::load_clips(&self.paths.folder_jsonl(folder_id))?;
        let count = clips.len();
        let folder_name = self.folders[idx].meta.name.clone();
        self.folders[idx].load_clips(clips);
        tracing::debug!(
            folder_id = %folder_id.0,
            folder_name = %folder_name,
            clips = count,
            "lazy-loaded folder clips"
        );
        Ok(())
    }

    /// Returns clips in the selected partition ordered by `pinned DESC, pinned_at DESC, created_at DESC`.
    pub fn clips_in(&mut self, target: &PartitionTarget) -> io::Result<Vec<&Clip>> {
        match target {
            PartitionTarget::Default => Ok(self.default.ordered_clips()),
            PartitionTarget::Folder(folder_id) => {
                self.ensure_folder_loaded(folder_id)?;
                let folder = self.find_folder(folder_id)?;
                Ok(folder
                    .clips()
                    .expect("folder was just loaded")
                    .ordered_clips())
            }
        }
    }

    /// Searches strictly within the selected partition (lazy-loading the folder if needed).
    pub fn search(&mut self, target: &PartitionTarget, query: &str) -> io::Result<Vec<&Clip>> {
        match target {
            PartitionTarget::Default => Ok(self.default.search(query)),
            PartitionTarget::Folder(folder_id) => {
                self.ensure_folder_loaded(folder_id)?;
                let folder = self.find_folder(folder_id)?;
                Ok(folder.clips().expect("folder was just loaded").search(query))
            }
        }
    }

    /// Adds a plain-text clip into `Default History`, deduplicating by MD5 `ContentHash`.
    pub fn add_text(
        &mut self,
        content: String,
        source_app: String,
        created_at: TimestampMs,
    ) -> ClipId {
        let clip = Clip::new_text(content, source_app, created_at);
        let bytes = clip.content.len();
        let chars = clip.content_len;
        let hash_prefix = clip.content_hash.0.get(..8).unwrap_or(&clip.content_hash.0).to_owned();
        let source_app = clip.source_app.clone();
        let (id, evicted) = self.default.push(clip);
        let evicted_images = evicted.len();
        self.pending_removed_images.extend(evicted);
        tracing::debug!(
            clip_id = %id.0,
            bytes,
            chars,
            hash = %hash_prefix,
            source_app = %source_app,
            evicted_images,
            "added text clip to default history"
        );
        id
    }

    /// Immediately writes `png_bytes` to `images/<md5>.png` (skipping if present) and records
    /// an image `Clip` reference in `Default History` without retaining raw PNG bytes in RAM.
    pub fn add_image(
        &mut self,
        png_bytes: &[u8],
        source_app: String,
        created_at: TimestampMs,
    ) -> io::Result<ClipId> {
        let hash = ContentHash::from_bytes(png_bytes);
        let hash_prefix = hash.0.get(..8).unwrap_or(&hash.0).to_owned();
        file_io::image::write_image(&self.paths, &hash, png_bytes)?;
        let clip = Clip::new_image(hash, png_bytes.len() as u64, source_app, created_at);
        let source_app = clip.source_app.clone();
        let (id, evicted) = self.default.push(clip);
        let evicted_images = evicted.len();
        self.pending_removed_images.extend(evicted);
        tracing::debug!(
            clip_id = %id.0,
            bytes = png_bytes.len(),
            hash = %hash_prefix,
            source_app = %source_app,
            evicted_images,
            "added image clip to default history"
        );
        Ok(id)
    }

    /// Reads an image clip's PNG payload from disk on demand.
    pub fn read_image_bytes(&self, clip: &Clip) -> io::Result<Vec<u8>> {
        if clip.kind != ClipKind::Image {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "cannot read image bytes for a text clip",
            ));
        }
        let rel = clip.image_path.as_deref().ok_or_else(|| {
            io::Error::new(ErrorKind::InvalidData, "image clip is missing image_path")
        })?;
        file_io::image::read_image(&self.paths, rel)
    }

    /// Pins or unpins a clip within its owning partition.
    pub fn set_pinned(
        &mut self,
        target: &PartitionTarget,
        clip_id: &ClipId,
        pinned: bool,
        now: TimestampMs,
    ) -> io::Result<bool> {
        let evicted = match target {
            PartitionTarget::Default => self.default.set_pinned(clip_id, pinned, now),
            PartitionTarget::Folder(folder_id) => {
                self.ensure_folder_loaded(folder_id)?;
                self.find_folder_mut(folder_id)?
                    .clips_mut()
                    .expect("folder was just loaded")
                    .set_pinned(clip_id, pinned, now)
            }
        };

        let Some(evicted) = evicted else {
            return Ok(false);
        };
        self.pending_removed_images.extend(evicted);
        tracing::info!(
            clip_id = %clip_id.0,
            pinned,
            partition = ?target,
            "updated clip pin state"
        );
        Ok(true)
    }

    /// Deletes a clip from its owning partition and queues its PNG for orphan cleanup on `save()`.
    pub fn delete_clip(&mut self, target: &PartitionTarget, clip_id: &ClipId) -> io::Result<bool> {
        let removed = match target {
            PartitionTarget::Default => self.default.remove(clip_id),
            PartitionTarget::Folder(folder_id) => {
                self.ensure_folder_loaded(folder_id)?;
                self.find_folder_mut(folder_id)?
                    .clips_mut()
                    .expect("folder was just loaded")
                    .remove(clip_id)
            }
        };

        let Some(clip) = removed else {
            return Ok(false);
        };
        if clip.kind == ClipKind::Image {
            self.pending_removed_images.insert(clip.content_hash);
        }
        tracing::info!(
            clip_id = %clip_id.0,
            kind = ?clip.kind,
            partition = ?target,
            "deleted clip"
        );
        Ok(true)
    }

    /// Creates a new user `Folder` in memory (persisted on next `save()`).
    pub fn create_folder(&mut self, name: String, color: u32, created_at: TimestampMs) -> FolderId {
        let next_order = self
            .folders
            .iter()
            .map(|f| f.meta.sort_order)
            .max()
            .map_or(0, |m| m + 1);
        let folder = Folder::new(name, color, created_at, next_order);
        let id = folder.meta.id.clone();
        tracing::info!(
            folder_id = %id.0,
            folder_name = %folder.meta.name,
            color = format_args!("#{color:06x}"),
            "created folder"
        );
        self.folders.push(folder);
        self.folders_meta_dirty = true;
        id
    }

    /// Renames a `Folder` in memory without touching its `<folder_id>.jsonl` file.
    pub fn rename_folder(&mut self, folder_id: &FolderId, new_name: String) -> bool {
        let Some(folder) = self.folders.iter_mut().find(|f| &f.meta.id == folder_id) else {
            return false;
        };
        if folder.meta.name == new_name {
            return true;
        }
        let old_name = folder.meta.name.clone();
        folder.rename(new_name);
        tracing::info!(
            folder_id = %folder_id.0,
            old_name = %old_name,
            new_name = %folder.meta.name,
            "renamed folder"
        );
        self.folders_meta_dirty = true;
        true
    }

    /// Marks a `Folder` for deletion in memory; its JSONL file and any orphaned PNGs are
    /// removed only when `save()` runs.
    pub fn delete_folder(&mut self, folder_id: &FolderId) -> bool {
        let Some(idx) = self.folders.iter().position(|f| &f.meta.id == folder_id) else {
            return false;
        };
        let removed = self.folders.remove(idx);
        if let Some(clips) = removed.clips() {
            self.pending_removed_images.extend(clips.image_hashes());
        }
        tracing::info!(
            folder_id = %removed.meta.id.0,
            folder_name = %removed.meta.name,
            "marked folder for deletion"
        );
        self.pending_deleted_folders.push(removed.meta.id);
        self.folders_meta_dirty = true;
        true
    }

    /// Moves a clip from `from` to `to`, deduplicating against any matching `ContentHash`
    /// already present in `to` (bumping `created_at` on the target clip).
    pub fn move_clip(
        &mut self,
        from: &PartitionTarget,
        to: &PartitionTarget,
        clip_id: &ClipId,
        now: TimestampMs,
    ) -> io::Result<bool> {
        if from == to {
            return Ok(false);
        }

        if let PartitionTarget::Folder(id) = from {
            self.ensure_folder_loaded(id)?;
        }
        if let PartitionTarget::Folder(id) = to {
            self.ensure_folder_loaded(id)?;
        }

        let mut clip = match from {
            PartitionTarget::Default => match self.default.remove(clip_id) {
                Some(c) => c,
                None => return Ok(false),
            },
            PartitionTarget::Folder(id) => match self
                .find_folder_mut(id)?
                .clips_mut()
                .expect("source folder was just loaded")
                .remove(clip_id)
            {
                Some(c) => c,
                None => return Ok(false),
            },
        };

        clip.created_at = now;
        let evicted = match to {
            PartitionTarget::Default => self.default.insert_dedup(clip).1,
            PartitionTarget::Folder(id) => self
                .find_folder_mut(id)?
                .clips_mut()
                .expect("target folder was just loaded")
                .insert_dedup(clip)
                .1,
        };
        self.pending_removed_images.extend(evicted);
        tracing::info!(
            clip_id = %clip_id.0,
            from = ?from,
            to = ?to,
            "moved clip"
        );
        Ok(true)
    }

    /// Manually flushes dirty JSONL partitions, `folders.json`, pending deleted folder files,
    /// and unreferenced external PNGs.
    pub fn save(&mut self) -> io::Result<SaveReport> {
        let mut report = SaveReport::default();

        if self.default.is_dirty() {
            file_io::jsonl::save_clips(&self.paths.default_jsonl(), self.default.clips())?;
            self.default.mark_clean();
            report.default_saved = true;
        }

        for folder in &mut self.folders {
            if folder.is_dirty() {
                let path = self.paths.folder_jsonl(&folder.meta.id);
                if let Some(clips) = folder.clips_mut() {
                    file_io::jsonl::save_clips(&path, clips.clips())?;
                    clips.mark_clean();
                    report.folders_saved += 1;
                }
            }
        }

        if self.folders_meta_dirty {
            let metas: Vec<FolderMeta> = self.folders.iter().map(|f| f.meta.clone()).collect();
            file_io::jsonl::save_folders(&self.paths.folders_json(), &metas)?;
            self.folders_meta_dirty = false;
            report.folders_meta_saved = true;
        }

        // Collect image references from deleted folders before unlinking their JSONL files.
        let pending_folders = std::mem::take(&mut self.pending_deleted_folders);
        for (pos, folder_id) in pending_folders.iter().enumerate() {
            let path = self.paths.folder_jsonl(folder_id);
            if path.exists() {
                if let Ok(clips) = file_io::jsonl::load_clips(&path) {
                    for clip in clips {
                        if clip.kind == ClipKind::Image {
                            self.pending_removed_images.insert(clip.content_hash);
                        }
                    }
                }
                if let Err(err) = file_sync::remove_if_exists(&path) {
                    self.pending_deleted_folders
                        .extend_from_slice(&pending_folders[pos..]);
                    return Err(err);
                }
            }
            report.folders_deleted += 1;
        }

        // Delete queued PNGs only if no loaded partition and no unloaded folder file still uses them.
        if !self.pending_removed_images.is_empty() {
            let mut candidates = std::mem::take(&mut self.pending_removed_images);
            candidates.retain(|hash| !self.is_image_referenced_in_memory(hash));

            if !candidates.is_empty() {
                let mut still_used = HashSet::new();
                for folder in &self.folders {
                    if folder.is_loaded() {
                        continue;
                    }
                    let path = self.paths.folder_jsonl(&folder.meta.id);
                    let found = match file_io::image::find_referenced_hashes(&path, &candidates) {
                        Ok(found) => found,
                        Err(err) => {
                            self.pending_removed_images = candidates;
                            return Err(err);
                        }
                    };
                    still_used.extend(found);
                }
                candidates.retain(|hash| !still_used.contains(hash));
            }

            let remaining: Vec<ContentHash> = candidates.into_iter().collect();
            for (pos, hash) in remaining.iter().enumerate() {
                if let Err(err) = file_io::image::delete_image_if_exists(&self.paths, hash) {
                    self.pending_removed_images
                        .extend(remaining[pos..].iter().cloned());
                    return Err(err);
                }
                report.images_deleted += 1;
            }
        }

        Ok(report)
    }

    fn is_image_referenced_in_memory(&self, hash: &ContentHash) -> bool {
        self.default.contains_image_hash(hash)
            || self
                .folders
                .iter()
                .filter_map(Folder::clips)
                .any(|clips| clips.contains_image_hash(hash))
    }

    fn find_folder(&self, id: &FolderId) -> io::Result<&Folder> {
        self.folders
            .iter()
            .find(|f| &f.meta.id == id)
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, format!("folder not found: {}", id.0)))
    }

    fn find_folder_mut(&mut self, id: &FolderId) -> io::Result<&mut Folder> {
        self.folders
            .iter_mut()
            .find(|f| &f.meta.id == id)
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, format!("folder not found: {}", id.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use uuid::Uuid;

    struct TempHistoryDir(PathBuf);

    impl TempHistoryDir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("pastepaw-core-test-{}", Uuid::new_v4()));
            fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }

        fn paths(&self) -> HistoryPaths {
            HistoryPaths::from_root(&self.0)
        }
    }

    impl Drop for TempHistoryDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn default_dedups_and_evicts_only_unpinned_past_cap() {
        let tmp = TempHistoryDir::new();
        let mut store = HistoryStore::open(tmp.paths()).unwrap();

        let id1 = store.add_text("hello".into(), "Code".into(), TimestampMs(10));
        let id2 = store.add_text("hello".into(), "Terminal".into(), TimestampMs(20));
        assert_eq!(id1, id2);
        assert_eq!(store.default_clips().len(), 1);
        assert_eq!(store.default_clips()[0].created_at, TimestampMs(20));
        assert_eq!(store.default_clips()[0].source_app, "Terminal");

        // Pin the oldest clip, then insert 1001 more unpinned clips.
        assert!(
            store
                .set_pinned(&PartitionTarget::Default, &id1, true, TimestampMs(50))
                .unwrap()
        );
        for i in 0..=DEFAULT_MAX_UNPINNED {
            store.add_text(format!("clip-{i}"), "Code".into(), TimestampMs(100 + i as i64));
        }

        assert_eq!(store.default_clips().len(), DEFAULT_MAX_UNPINNED + 1);
        assert!(store.default_clips().iter().any(|c| c.id == id1 && c.pinned));
        assert!(!store.default_clips().iter().any(|c| c.content == "clip-0"));
        assert!(store.default_clips().iter().any(|c| c.content == "clip-1000"));
    }

    #[test]
    fn folders_lazy_load_and_manual_save_defers_deletion() {
        let tmp = TempHistoryDir::new();
        let folder_id;
        {
            let mut store = HistoryStore::open(tmp.paths()).unwrap();
            let clip_id = store.add_text("api-key-123".into(), "Code".into(), TimestampMs(10));
            folder_id = store.create_folder("AI Keys".into(), 0x3399cc, TimestampMs(20));
            store
                .move_clip(
                    &PartitionTarget::Default,
                    &PartitionTarget::Folder(folder_id.clone()),
                    &clip_id,
                    TimestampMs(30),
                )
                .unwrap();

            // Nothing persisted before manual save.
            assert!(!tmp.paths().default_jsonl().exists());
            assert!(!tmp.paths().folder_jsonl(&folder_id).exists());

            let report = store.save().unwrap();
            assert!(report.default_saved);
            assert_eq!(report.folders_saved, 1);
            assert!(report.folders_meta_saved);
        }

        // Reopen: folder must stay unloaded until accessed.
        let mut reopened = HistoryStore::open(tmp.paths()).unwrap();
        assert_eq!(reopened.default_clips().len(), 0);
        assert_eq!(reopened.folders().len(), 1);
        assert!(!reopened.folders()[0].is_loaded());

        assert_eq!(reopened.folders()[0].meta.color, 0x3399cc);

        // Rename does not require loading, renaming the JSONL file, or changing the saved color.
        assert!(reopened.rename_folder(&folder_id, "Secrets".into()));
        assert!(!reopened.folders()[0].is_loaded());
        assert_eq!(reopened.folders()[0].meta.color, 0x3399cc);

        // Access triggers lazy load.
        let clips = reopened
            .clips_in(&PartitionTarget::Folder(folder_id.clone()))
            .unwrap();
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].content, "api-key-123");
        assert!(reopened.folders()[0].is_loaded());

        // Duplicate copied again creates a new entry in Default (no cross-folder dedup).
        reopened.add_text("api-key-123".into(), "Chrome".into(), TimestampMs(40));
        assert_eq!(reopened.default_clips().len(), 1);

        // Delete folder is deferred in memory until save().
        assert!(reopened.delete_folder(&folder_id));
        assert!(tmp.paths().folder_jsonl(&folder_id).exists());
        let report = reopened.save().unwrap();
        assert_eq!(report.folders_deleted, 1);
        assert!(!tmp.paths().folder_jsonl(&folder_id).exists());
    }

    #[test]
    fn move_into_folder_dedups_by_content_hash() {
        let tmp = TempHistoryDir::new();
        let mut store = HistoryStore::open(tmp.paths()).unwrap();
        let folder_id = store.create_folder("Notes".into(), 0x66cc99, TimestampMs(1));
        let folder = PartitionTarget::Folder(folder_id);

        let first = store.add_text("same note".into(), "Obsidian".into(), TimestampMs(10));
        store
            .move_clip(&PartitionTarget::Default, &folder, &first, TimestampMs(20))
            .unwrap();

        let second = store.add_text("same note".into(), "Chrome".into(), TimestampMs(30));
        store
            .move_clip(&PartitionTarget::Default, &folder, &second, TimestampMs(40))
            .unwrap();

        assert!(store.default_clips().is_empty());
        let clips = store.clips_in(&folder).unwrap();
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].id, first);
        assert_eq!(clips[0].created_at, TimestampMs(40));
    }

    #[test]
    fn image_writes_immediately_and_orphan_cleanup_respects_unloaded_folders() {
        let tmp = TempHistoryDir::new();
        let png = b"\x89PNG\r\n\x1a\nfake-image-payload-bytes";
        let hash = ContentHash::from_bytes(png);
        let folder_id;
        {
            let mut store = HistoryStore::open(tmp.paths()).unwrap();
            let img_id = store.add_image(png, "Snipaste".into(), TimestampMs(10)).unwrap();
            // Written to disk immediately before manual JSONL save.
            assert!(tmp.paths().image_file(&hash).exists());
            assert!(!tmp.paths().default_jsonl().exists());

            folder_id = store.create_folder("Images".into(), 0xcc6699, TimestampMs(15));
            store
                .move_clip(
                    &PartitionTarget::Default,
                    &PartitionTarget::Folder(folder_id.clone()),
                    &img_id,
                    TimestampMs(20),
                )
                .unwrap();

            // Copy same PNG again into Default.
            store.add_image(png, "Chrome".into(), TimestampMs(30)).unwrap();
            store.save().unwrap();
        }

        // Reopen with folder unloaded, delete Default copy, save -> PNG must survive!
        let mut store = HistoryStore::open(tmp.paths()).unwrap();
        assert!(!store.folders()[0].is_loaded());
        let default_img_id = store.default_clips()[0].id.clone();
        assert!(store.delete_clip(&PartitionTarget::Default, &default_img_id).unwrap());
        let r1 = store.save().unwrap();
        assert_eq!(r1.images_deleted, 0);
        assert!(tmp.paths().image_file(&hash).exists());

        // Delete the still-unloaded folder and save -> save scans folder file before unlink and deletes orphan PNG.
        assert!(store.delete_folder(&folder_id));
        let r2 = store.save().unwrap();
        assert_eq!(r2.folders_deleted, 1);
        assert_eq!(r2.images_deleted, 1);
        assert!(!tmp.paths().image_file(&hash).exists());
    }

    #[test]
    fn search_trims_matches_literal_phrases_and_bounds_subsequence() {
        let tmp = TempHistoryDir::new();
        let mut store = HistoryStore::open(tmp.paths()).unwrap();
        store.add_text("fresh apple pie recipe".into(), "Chrome".into(), TimestampMs(10));
        store.add_text("apple and green pie".into(), "Notes".into(), TimestampMs(20));
        store.add_text("PastePaw clipboard tool".into(), "Code".into(), TimestampMs(30));
        store.add_text(
            "z____z____q____x____j____n____o____m____a____t____c____h".into(),
            "Terminal".into(),
            TimestampMs(40),
        );

        // Blank query skips matching and returns newest-first order.
        let all = store.search(&PartitionTarget::Default, "   ").unwrap();
        assert_eq!(all.len(), 4);
        assert_eq!(all[0].created_at, TimestampMs(40));

        // Outer whitespace trimmed; internal whitespace matches literal contiguous phrase only.
        let phrase = store
            .search(&PartitionTarget::Default, "  apple pie  ")
            .unwrap();
        assert_eq!(phrase.len(), 1);
        assert_eq!(phrase[0].content, "fresh apple pie recipe");

        // Single word substring (case-insensitive).
        let single = store.search(&PartitionTarget::Default, "  APPLE ").unwrap();
        assert_eq!(single.len(), 2);

        // Single word bounded subsequence fallback.
        let fuzzy = store.search(&PartitionTarget::Default, "ppaw").unwrap();
        assert_eq!(fuzzy.len(), 1);
        assert_eq!(fuzzy[0].content, "PastePaw clipboard tool");

        // Scattered letters across long text must NOT false-positive.
        let miss = store
            .search(&PartitionTarget::Default, "zzqxj_nomatch")
            .unwrap();
        assert!(miss.is_empty());
    }

    #[test]
    fn pinned_clips_order_by_most_recently_pinned_first() {
        let tmp = TempHistoryDir::new();
        let mut store = HistoryStore::open(tmp.paths()).unwrap();

        let old = store.add_text("old".into(), "Code".into(), TimestampMs(10));
        let mid = store.add_text("mid".into(), "Code".into(), TimestampMs(20));
        let new = store.add_text("new".into(), "Code".into(), TimestampMs(30));

        // Pin `new` first, then `old` -> `old` must appear before `new`.
        assert!(
            store
                .set_pinned(&PartitionTarget::Default, &new, true, TimestampMs(100))
                .unwrap()
        );
        assert!(
            store
                .set_pinned(&PartitionTarget::Default, &old, true, TimestampMs(200))
                .unwrap()
        );
        let ids: Vec<ClipId> = store
            .clips_in(&PartitionTarget::Default)
            .unwrap()
            .into_iter()
            .map(|c| c.id.clone())
            .collect();
        assert_eq!(ids, vec![old.clone(), new.clone(), mid.clone()]);

        let search_ids: Vec<ClipId> = store
            .search(&PartitionTarget::Default, " ")
            .unwrap()
            .into_iter()
            .map(|c| c.id.clone())
            .collect();
        assert_eq!(search_ids, ids);

        // Unpinning `old` clears `pinned_at` while preserving original `created_at` (10).
        assert!(
            store
                .set_pinned(&PartitionTarget::Default, &old, false, TimestampMs(300))
                .unwrap()
        );
        let ids_after_unpin: Vec<ClipId> = store
            .clips_in(&PartitionTarget::Default)
            .unwrap()
            .into_iter()
            .map(|c| c.id.clone())
            .collect();
        assert_eq!(ids_after_unpin, vec![new, mid, old]);

        // Legacy JSONL clip with `pinned: true` and no `pinned_at` deserializes cleanly.
        let legacy_json = r#"{"id":"legacy","kind":"text","content":"x","content_len":1,"content_hash":"9dd4e461268c8034f5c8564e155c67a6","source_app":"Code","image_path":null,"image_size_bytes":null,"pinned":true,"created_at":5}"#;
        let legacy: Clip = serde_json::from_str(legacy_json).unwrap();
        assert!(legacy.pinned);
        assert_eq!(legacy.pinned_at, None);
    }

    #[test]
    fn corrupted_jsonl_lines_are_skipped_on_load() {
        let tmp = TempHistoryDir::new();
        let valid = Clip::new_text("kept".into(), "Code".into(), TimestampMs(10));
        let line = serde_json::to_string(&valid).unwrap();
        fs::write(
            tmp.paths().default_jsonl(),
            format!("{{bad json\n{line}\ntruncated"),
        )
        .unwrap();

        let store = HistoryStore::open(tmp.paths()).unwrap();
        assert_eq!(store.default_clips().len(), 1);
        assert_eq!(store.default_clips()[0].content, "kept");
    }
}

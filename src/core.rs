//! Clipboard history management core.
//!
//! Each `Clip` lives exclusively in either `Default History` (`default.jsonl`) or one
//! lazily-loaded `Group` (`groups/<group_id>.jsonl`, up to 100 custom groups with unique
//! case-insensitive trimmed names). All partitions share `ClipList`'s 1,000-unpinned-clip cap
//! (enforced on mutations, not on load). PNG payloads are written immediately to
//! `images/<md5>.png`; JSONL persistence, deleted group removal, and orphan PNG cleanup happen
//! strictly on explicit `save()`.

pub mod clip;
pub mod clipboard;
pub mod file_io;
pub mod file_sync;
pub mod group;
pub mod search;
pub mod settings;

use std::collections::HashSet;
use std::io::{self, ErrorKind};

pub use clip::{Clip, ClipId, ClipKind, ClipList, ContentHash, DEFAULT_MAX_UNPINNED, TimestampMs};
pub use file_io::HistoryPaths;
pub use group::{Group, GroupId, GroupMeta, MAX_GROUPS};
pub use search::{SearchEntry, SearchIndex};
pub use settings::AppSettings;

/// Selects either the built-in `Default History` or one user-created `Group`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PartitionTarget {
    Default,
    Group(GroupId),
}

/// Validation failure returned by [`HistoryStore::create_group`] and
/// [`HistoryStore::rename_group`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupError {
    EmptyName,
    DuplicateName,
    LimitReached,
    NotFound,
}

/// Summary returned by [`HistoryStore::save`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveReport {
    pub default_saved: bool,
    pub groups_saved: usize,
    pub groups_deleted: usize,
    pub groups_meta_saved: bool,
    pub images_deleted: usize,
}

/// Coordinates `Default History`, lazily-loaded `Group`s, single-partition search,
/// immediate external PNG writes, and explicit manual JSONL saves.
#[derive(Debug)]
pub struct HistoryStore {
    paths: HistoryPaths,
    default: ClipList,
    groups: Vec<Group>,
    groups_meta_dirty: bool,
    pending_deleted_groups: Vec<GroupId>,
    pending_removed_images: HashSet<ContentHash>,
}

impl HistoryStore {
    /// Opens `~/.pastepaw-rust/history/`, loading only `default.jsonl` and `groups.json`.
    pub fn open_default() -> io::Result<Self> {
        Self::open(HistoryPaths::default_paths()?)
    }

    /// Opens an explicit history root directory, loading only `default.jsonl` and `groups.json`.
    pub fn open(paths: HistoryPaths) -> io::Result<Self> {
        let default_clips = file_io::jsonl::load_clips(&paths.default_jsonl())?;
        let mut metas = file_io::jsonl::load_groups(&paths.groups_json())?;
        metas.sort_unstable_by(|a, b| {
            a.sort_order
                .cmp(&b.sort_order)
                .then_with(|| a.created_at.cmp(&b.created_at))
        });

        let groups: Vec<Group> = metas.into_iter().map(Group::from_meta).collect();
        let default = ClipList::from_loaded(default_clips, Some(DEFAULT_MAX_UNPINNED), true);
        tracing::info!(
            root = %paths.root().display(),
            default_clips = default.len(),
            groups = groups.len(),
            "history store opened"
        );
        Ok(Self {
            paths,
            default,
            groups,
            groups_meta_dirty: false,
            pending_deleted_groups: Vec::new(),
            pending_removed_images: HashSet::new(),
        })
    }

    pub fn paths(&self) -> &HistoryPaths {
        &self.paths
    }

    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn default_clips(&self) -> &[Clip] {
        self.default.clips()
    }

    pub fn is_dirty(&self) -> bool {
        self.default.is_dirty()
            || self.groups.iter().any(Group::is_dirty)
            || self.groups_meta_dirty
            || !self.pending_deleted_groups.is_empty()
            || !self.pending_removed_images.is_empty()
    }

    /// Lazily loads a group's JSONL file into memory if it has not been loaded yet.
    pub fn ensure_group_loaded(&mut self, group_id: &GroupId) -> io::Result<()> {
        let idx = self
            .groups
            .iter()
            .position(|f| &f.meta.id == group_id)
            .ok_or_else(|| {
                io::Error::new(
                    ErrorKind::NotFound,
                    format!("group not found: {}", group_id.0),
                )
            })?;

        if self.groups[idx].is_loaded() {
            return Ok(());
        }

        let clips = file_io::jsonl::load_clips(&self.paths.group_jsonl(group_id))?;
        let count = clips.len();
        let group_name = self.groups[idx].meta.name.clone();
        self.groups[idx].load_clips(clips);
        tracing::debug!(
            group_id = %group_id.0,
            group_name = %group_name,
            clips = count,
            "lazy-loaded group clips"
        );
        Ok(())
    }

    /// Returns clips in the selected partition ordered by `pinned DESC, pinned_at DESC, created_at DESC`.
    pub fn clips_in(&mut self, target: &PartitionTarget) -> io::Result<Vec<&Clip>> {
        match target {
            PartitionTarget::Default => Ok(self.default.ordered_clips()),
            PartitionTarget::Group(group_id) => {
                self.ensure_group_loaded(group_id)?;
                let group = self.find_group(group_id)?;
                Ok(group
                    .clips()
                    .expect("group was just loaded")
                    .ordered_clips())
            }
        }
    }

    /// Searches strictly within the selected partition (lazy-loading the group if needed).
    pub fn search(&mut self, target: &PartitionTarget, query: &str) -> io::Result<Vec<&Clip>> {
        match target {
            PartitionTarget::Default => Ok(self.default.search(query)),
            PartitionTarget::Group(group_id) => {
                self.ensure_group_loaded(group_id)?;
                let group = self.find_group(group_id)?;
                Ok(group.clips().expect("group was just loaded").search(query))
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
            PartitionTarget::Group(group_id) => {
                self.ensure_group_loaded(group_id)?;
                self.find_group_mut(group_id)?
                    .clips_mut()
                    .expect("group was just loaded")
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
            PartitionTarget::Group(group_id) => {
                self.ensure_group_loaded(group_id)?;
                self.find_group_mut(group_id)?
                    .clips_mut()
                    .expect("group was just loaded")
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

    /// Removes all clips (including pinned clips) from the target partition and queues
    /// any removed image hashes for orphan cleanup on `save()`. Empty partitions are a no-op
    /// and leave `dirty` unchanged.
    pub fn clear_partition(&mut self, target: &PartitionTarget) -> io::Result<usize> {
        let (removed, images) = match target {
            PartitionTarget::Default => {
                let count = self.default.len();
                (count, self.default.clear())
            }
            PartitionTarget::Group(group_id) => {
                self.ensure_group_loaded(group_id)?;
                let list = self
                    .find_group_mut(group_id)?
                    .clips_mut()
                    .expect("group was just loaded");
                let count = list.len();
                (count, list.clear())
            }
        };

        if removed == 0 {
            return Ok(0);
        }
        self.pending_removed_images.extend(images);
        tracing::info!(
            partition = ?target,
            removed,
            "cleared partition clips"
        );
        Ok(removed)
    }

    /// Creates a new user `Group` in memory (persisted on next `save()`).
    pub fn create_group(
        &mut self,
        name: String,
        color: u32,
        created_at: TimestampMs,
    ) -> Result<GroupId, GroupError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(GroupError::EmptyName);
        }
        if self.groups.len() >= MAX_GROUPS {
            return Err(GroupError::LimitReached);
        }
        let normalized = trimmed.to_lowercase();
        if self.has_group_name_conflict(&normalized, None) {
            return Err(GroupError::DuplicateName);
        }
        let next_order = self
            .groups
            .iter()
            .map(|f| f.meta.sort_order)
            .max()
            .map_or(0, |m| m + 1);
        let group = Group::new(trimmed.to_owned(), color, created_at, next_order);
        let id = group.meta.id.clone();
        tracing::info!(
            group_id = %id.0,
            group_name = %group.meta.name,
            color = format_args!("#{color:06x}"),
            "created group"
        );
        self.groups.push(group);
        self.groups_meta_dirty = true;
        Ok(id)
    }

    /// Renames a `Group` in memory without touching its `<group_id>.jsonl` file.
    pub fn rename_group(
        &mut self,
        group_id: &GroupId,
        new_name: String,
    ) -> Result<(), GroupError> {
        let trimmed = new_name.trim();
        if trimmed.is_empty() {
            return Err(GroupError::EmptyName);
        }
        if !self.groups.iter().any(|f| &f.meta.id == group_id) {
            return Err(GroupError::NotFound);
        }
        let normalized = trimmed.to_lowercase();
        if self.has_group_name_conflict(&normalized, Some(group_id)) {
            return Err(GroupError::DuplicateName);
        }
        let group = self
            .groups
            .iter_mut()
            .find(|f| &f.meta.id == group_id)
            .expect("group existence was just checked");
        if group.meta.name == trimmed {
            return Ok(());
        }
        let old_name = group.meta.name.clone();
        group.rename(trimmed.to_owned());
        tracing::info!(
            group_id = %group_id.0,
            old_name = %old_name,
            new_name = %group.meta.name,
            "renamed group"
        );
        self.groups_meta_dirty = true;
        Ok(())
    }

    /// Marks a `Group` for deletion in memory; its JSONL file and any orphaned PNGs are
    /// removed only when `save()` runs.
    pub fn delete_group(&mut self, group_id: &GroupId) -> bool {
        let Some(idx) = self.groups.iter().position(|f| &f.meta.id == group_id) else {
            return false;
        };
        let removed = self.groups.remove(idx);
        if let Some(clips) = removed.clips() {
            self.pending_removed_images.extend(clips.image_hashes());
        }
        tracing::info!(
            group_id = %removed.meta.id.0,
            group_name = %removed.meta.name,
            "marked group for deletion"
        );
        self.pending_deleted_groups.push(removed.meta.id);
        self.groups_meta_dirty = true;
        true
    }

    /// Reorders a `Group` within `self.groups` (clamping `to_index`), rewriting
    /// sequential `sort_order` values only when its position actually changes.
    pub fn reorder_group(&mut self, group_id: &GroupId, to_index: usize) -> bool {
        let Some(from_index) = self.groups.iter().position(|g| &g.meta.id == group_id) else {
            return false;
        };
        let target = to_index.min(self.groups.len() - 1);
        if from_index == target {
            return false;
        }
        let group = self.groups.remove(from_index);
        self.groups.insert(target, group);
        for (i, group) in self.groups.iter_mut().enumerate() {
            group.meta.sort_order = i as i64;
        }
        self.groups_meta_dirty = true;
        tracing::info!(
            group_id = %group_id.0,
            from = from_index,
            to = target,
            "reordered group"
        );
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

        if let PartitionTarget::Group(id) = from {
            self.ensure_group_loaded(id)?;
        }
        if let PartitionTarget::Group(id) = to {
            self.ensure_group_loaded(id)?;
        }

        let mut clip = match from {
            PartitionTarget::Default => match self.default.remove(clip_id) {
                Some(c) => c,
                None => return Ok(false),
            },
            PartitionTarget::Group(id) => match self
                .find_group_mut(id)?
                .clips_mut()
                .expect("source group was just loaded")
                .remove(clip_id)
            {
                Some(c) => c,
                None => return Ok(false),
            },
        };

        clip.created_at = now;
        let evicted = match to {
            PartitionTarget::Default => self.default.insert_dedup(clip).1,
            PartitionTarget::Group(id) => self
                .find_group_mut(id)?
                .clips_mut()
                .expect("target group was just loaded")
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

    /// Manually flushes dirty JSONL partitions, `groups.json`, pending deleted group files,
    /// and unreferenced external PNGs.
    pub fn save(&mut self) -> io::Result<SaveReport> {
        let mut report = SaveReport::default();

        if self.default.is_dirty() {
            file_io::jsonl::save_clips(&self.paths.default_jsonl(), self.default.clips())?;
            self.default.mark_clean();
            report.default_saved = true;
        }

        for group in &mut self.groups {
            if group.is_dirty() {
                let path = self.paths.group_jsonl(&group.meta.id);
                if let Some(clips) = group.clips_mut() {
                    file_io::jsonl::save_clips(&path, clips.clips())?;
                    clips.mark_clean();
                    report.groups_saved += 1;
                }
            }
        }

        if self.groups_meta_dirty {
            let metas: Vec<GroupMeta> = self.groups.iter().map(|f| f.meta.clone()).collect();
            file_io::jsonl::save_groups(&self.paths.groups_json(), &metas)?;
            self.groups_meta_dirty = false;
            report.groups_meta_saved = true;
        }

        // Collect image references from deleted groups before unlinking their JSONL files.
        let pending_groups = std::mem::take(&mut self.pending_deleted_groups);
        for (pos, group_id) in pending_groups.iter().enumerate() {
            let path = self.paths.group_jsonl(group_id);
            if path.exists() {
                if let Ok(clips) = file_io::jsonl::load_clips(&path) {
                    for clip in clips {
                        if clip.kind == ClipKind::Image {
                            self.pending_removed_images.insert(clip.content_hash);
                        }
                    }
                }
                if let Err(err) = file_sync::remove_if_exists(&path) {
                    self.pending_deleted_groups
                        .extend_from_slice(&pending_groups[pos..]);
                    return Err(err);
                }
            }
            report.groups_deleted += 1;
        }

        // Delete queued PNGs only if no loaded partition and no unloaded group file still uses them.
        if !self.pending_removed_images.is_empty() {
            let mut candidates = std::mem::take(&mut self.pending_removed_images);
            candidates.retain(|hash| !self.is_image_referenced_in_memory(hash));

            if !candidates.is_empty() {
                let mut still_used = HashSet::new();
                for group in &self.groups {
                    if group.is_loaded() {
                        continue;
                    }
                    let path = self.paths.group_jsonl(&group.meta.id);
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
                .groups
                .iter()
                .filter_map(Group::clips)
                .any(|clips| clips.contains_image_hash(hash))
    }

    fn has_group_name_conflict(
        &self,
        normalized_name: &str,
        exclude_id: Option<&GroupId>,
    ) -> bool {
        self.groups.iter().any(|group| {
            exclude_id.is_none_or(|id| &group.meta.id != id)
                && group.meta.name.trim().to_lowercase() == normalized_name
        })
    }

    fn find_group(&self, id: &GroupId) -> io::Result<&Group> {
        self.groups
            .iter()
            .find(|f| &f.meta.id == id)
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, format!("group not found: {}", id.0)))
    }

    fn find_group_mut(&mut self, id: &GroupId) -> io::Result<&mut Group> {
        self.groups
            .iter_mut()
            .find(|f| &f.meta.id == id)
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, format!("group not found: {}", id.0)))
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
    fn groups_lazy_load_and_manual_save_defers_deletion() {
        let tmp = TempHistoryDir::new();
        let group_id;
        {
            let mut store = HistoryStore::open(tmp.paths()).unwrap();
            let clip_id = store.add_text("api-key-123".into(), "Code".into(), TimestampMs(10));
            group_id = store
                .create_group("AI Keys".into(), 0x3399cc, TimestampMs(20))
                .unwrap();
            store
                .move_clip(
                    &PartitionTarget::Default,
                    &PartitionTarget::Group(group_id.clone()),
                    &clip_id,
                    TimestampMs(30),
                )
                .unwrap();

            // Nothing persisted before manual save.
            assert!(!tmp.paths().default_jsonl().exists());
            assert!(!tmp.paths().group_jsonl(&group_id).exists());

            let report = store.save().unwrap();
            assert!(report.default_saved);
            assert_eq!(report.groups_saved, 1);
            assert!(report.groups_meta_saved);
        }

        // Reopen: group must stay unloaded until accessed.
        let mut reopened = HistoryStore::open(tmp.paths()).unwrap();
        assert_eq!(reopened.default_clips().len(), 0);
        assert_eq!(reopened.groups().len(), 1);
        assert!(!reopened.groups()[0].is_loaded());

        assert_eq!(reopened.groups()[0].meta.color, 0x3399cc);

        // Rename does not require loading, renaming the JSONL file, or changing the saved color.
        assert!(reopened.rename_group(&group_id, "Secrets".into()).is_ok());
        assert!(!reopened.groups()[0].is_loaded());
        assert_eq!(reopened.groups()[0].meta.color, 0x3399cc);

        // Access triggers lazy load.
        let clips = reopened
            .clips_in(&PartitionTarget::Group(group_id.clone()))
            .unwrap();
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].content, "api-key-123");
        assert!(reopened.groups()[0].is_loaded());

        // Duplicate copied again creates a new entry in Default (no cross-group dedup).
        reopened.add_text("api-key-123".into(), "Chrome".into(), TimestampMs(40));
        assert_eq!(reopened.default_clips().len(), 1);

        // Delete group is deferred in memory until save().
        assert!(reopened.delete_group(&group_id));
        assert!(tmp.paths().group_jsonl(&group_id).exists());
        let report = reopened.save().unwrap();
        assert_eq!(report.groups_deleted, 1);
        assert!(!tmp.paths().group_jsonl(&group_id).exists());
    }

    #[test]
    fn move_into_group_dedups_by_content_hash() {
        let tmp = TempHistoryDir::new();
        let mut store = HistoryStore::open(tmp.paths()).unwrap();
        let group_id = store
            .create_group("Notes".into(), 0x66cc99, TimestampMs(1))
            .unwrap();
        let group = PartitionTarget::Group(group_id);

        let first = store.add_text("same note".into(), "Obsidian".into(), TimestampMs(10));
        store
            .move_clip(&PartitionTarget::Default, &group, &first, TimestampMs(20))
            .unwrap();

        let second = store.add_text("same note".into(), "Chrome".into(), TimestampMs(30));
        store
            .move_clip(&PartitionTarget::Default, &group, &second, TimestampMs(40))
            .unwrap();

        assert!(store.default_clips().is_empty());
        let clips = store.clips_in(&group).unwrap();
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].id, first);
        assert_eq!(clips[0].created_at, TimestampMs(40));
    }

    #[test]
    fn image_writes_immediately_and_orphan_cleanup_respects_unloaded_groups() {
        let tmp = TempHistoryDir::new();
        let png = b"\x89PNG\r\n\x1a\nfake-image-payload-bytes";
        let hash = ContentHash::from_bytes(png);
        let group_id;
        {
            let mut store = HistoryStore::open(tmp.paths()).unwrap();
            let img_id = store.add_image(png, "Snipaste".into(), TimestampMs(10)).unwrap();
            // Written to disk immediately before manual JSONL save.
            assert!(tmp.paths().image_file(&hash).exists());
            assert!(!tmp.paths().default_jsonl().exists());

            group_id = store
                .create_group("Images".into(), 0xcc6699, TimestampMs(15))
                .unwrap();
            store
                .move_clip(
                    &PartitionTarget::Default,
                    &PartitionTarget::Group(group_id.clone()),
                    &img_id,
                    TimestampMs(20),
                )
                .unwrap();

            // Copy same PNG again into Default.
            store.add_image(png, "Chrome".into(), TimestampMs(30)).unwrap();
            store.save().unwrap();
        }

        // Reopen with group unloaded, delete Default copy, save -> PNG must survive!
        let mut store = HistoryStore::open(tmp.paths()).unwrap();
        assert!(!store.groups()[0].is_loaded());
        let default_img_id = store.default_clips()[0].id.clone();
        assert!(store.delete_clip(&PartitionTarget::Default, &default_img_id).unwrap());
        let r1 = store.save().unwrap();
        assert_eq!(r1.images_deleted, 0);
        assert!(tmp.paths().image_file(&hash).exists());

        // Delete the still-unloaded group and save -> save scans group file before unlink and deletes orphan PNG.
        assert!(store.delete_group(&group_id));
        let r2 = store.save().unwrap();
        assert_eq!(r2.groups_deleted, 1);
        assert_eq!(r2.images_deleted, 1);
        assert!(!tmp.paths().image_file(&hash).exists());
    }

    #[test]
    fn reorder_group_updates_sort_order_persists_and_ignores_noops() {
        let tmp = TempHistoryDir::new();
        let mut store = HistoryStore::open(tmp.paths()).unwrap();
        let a = store.create_group("A".into(), 0x111111, TimestampMs(1)).unwrap();
        let b = store.create_group("B".into(), 0x222222, TimestampMs(2)).unwrap();
        let c = store.create_group("C".into(), 0x333333, TimestampMs(3)).unwrap();
        store.save().unwrap();
        assert!(!store.is_dirty());

        // Same index and missing group are no-ops and do not dirty metadata.
        assert!(!store.reorder_group(&a, 0));
        assert!(!store.reorder_group(&GroupId("missing".into()), 1));
        assert!(!store.is_dirty());

        // Move forward, backward, and clamp past the end.
        assert!(store.reorder_group(&a, 2));
        assert!(store.is_dirty());
        let ids = |s: &HistoryStore| {
            s.groups()
                .iter()
                .map(|g| g.meta.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&store), vec![b.clone(), c.clone(), a.clone()]);
        assert_eq!(
            store.groups().iter().map(|g| g.meta.sort_order).collect::<Vec<_>>(),
            vec![0, 1, 2]
        );

        assert!(store.reorder_group(&a, 0));
        assert_eq!(ids(&store), vec![a.clone(), b.clone(), c.clone()]);

        assert!(store.reorder_group(&b, 99));
        assert_eq!(ids(&store), vec![a.clone(), c.clone(), b.clone()]);

        let report = store.save().unwrap();
        assert!(report.groups_meta_saved);

        let reopened = HistoryStore::open(tmp.paths()).unwrap();
        assert_eq!(ids(&reopened), vec![a, c, b]);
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

    #[test]
    fn groups_reject_empty_and_case_insensitive_duplicates_on_create_and_rename() {
        let tmp = TempHistoryDir::new();
        let mut store = HistoryStore::open(tmp.paths()).unwrap();

        assert_eq!(
            store.create_group("   ".into(), 0x336699, TimestampMs(1)),
            Err(GroupError::EmptyName)
        );
        let work_id = store
            .create_group("  Work  ".into(), 0x336699, TimestampMs(2))
            .unwrap();
        let cafe_id = store
            .create_group("Café".into(), 0x3399cc, TimestampMs(3))
            .unwrap();

        assert_eq!(store.groups()[0].meta.name, "Work");
        assert_eq!(
            store.create_group("work".into(), 0x6699cc, TimestampMs(4)),
            Err(GroupError::DuplicateName)
        );
        assert_eq!(
            store.create_group("  café ".into(), 0x6699cc, TimestampMs(5)),
            Err(GroupError::DuplicateName)
        );

        // Built-in default partition names are not reserved.
        assert!(store.create_group("默认".into(), 0x66cc99, TimestampMs(6)).is_ok());
        assert!(store.create_group("Default".into(), 0x99cc66, TimestampMs(7)).is_ok());

        // Self-rename (exact or case-only change) succeeds; colliding with another group fails.
        assert_eq!(store.rename_group(&work_id, "   ".into()), Err(GroupError::EmptyName));
        assert_eq!(
            store.rename_group(&work_id, "CAFÉ".into()),
            Err(GroupError::DuplicateName)
        );
        assert_eq!(
            store.rename_group(&GroupId("missing".into()), "Other".into()),
            Err(GroupError::NotFound)
        );
        assert_eq!(store.rename_group(&work_id, "Work".into()), Ok(()));
        assert_eq!(store.rename_group(&work_id, "  work  ".into()), Ok(()));
        assert_eq!(store.groups()[0].meta.name, "work");
        assert_eq!(store.rename_group(&cafe_id, "Cafe Notes".into()), Ok(()));
    }

    #[test]
    fn groups_enforce_max_count_without_truncating_existing_registry() {
        let tmp = TempHistoryDir::new();
        let mut store = HistoryStore::open(tmp.paths()).unwrap();
        let mut ids = Vec::with_capacity(MAX_GROUPS);
        for i in 0..MAX_GROUPS {
            let id = store
                .create_group(format!("Group {i}"), 0x336699, TimestampMs(i as i64))
                .unwrap();
            ids.push(id);
        }

        assert_eq!(
            store.create_group("Overflow".into(), 0x336699, TimestampMs(999)),
            Err(GroupError::LimitReached)
        );
        // Renaming and deleting still work at the limit, freeing a slot to create again.
        assert_eq!(store.rename_group(&ids[0], "Renamed 0".into()), Ok(()));
        assert!(store.delete_group(&ids[0]));
        assert!(
            store
                .create_group("Replacement".into(), 0x336699, TimestampMs(1000))
                .is_ok()
        );
        store.save().unwrap();

        // Pre-existing >MAX_GROUPS registry entries (and duplicates) stay intact on load.
        let mut metas: Vec<GroupMeta> = (0..MAX_GROUPS + 2)
            .map(|i| GroupMeta {
                id: GroupId(format!("f-{i}")),
                name: if i == 1 {
                    "Dup".into()
                } else {
                    format!("Dup{i}").replace("Dup0", "Dup")
                },
                color: 0x336699,
                created_at: TimestampMs(i as i64),
                sort_order: i as i64,
            })
            .collect();
        metas[1].name = "dup".into();
        file_io::jsonl::save_groups(&tmp.paths().groups_json(), &metas).unwrap();

        let mut reopened = HistoryStore::open(tmp.paths()).unwrap();
        assert_eq!(reopened.groups().len(), MAX_GROUPS + 2);
        assert_eq!(
            reopened.create_group("Extra".into(), 0x336699, TimestampMs(2000)),
            Err(GroupError::LimitReached)
        );
        assert_eq!(
            reopened.rename_group(&GroupId("f-2".into()), "DUP".into()),
            Err(GroupError::DuplicateName)
        );
    }

    #[test]
    fn custom_group_shares_unpinned_clip_cap_without_trimming_on_load() {
        let tmp = TempHistoryDir::new();
        let mut store = HistoryStore::open(tmp.paths()).unwrap();
        let group_id = store
            .create_group("Saved".into(), 0x3399cc, TimestampMs(1))
            .unwrap();
        let group_target = PartitionTarget::Group(group_id.clone());

        let pinned_id = store.add_text("pinned-item".into(), "Code".into(), TimestampMs(1));
        store
            .move_clip(&PartitionTarget::Default, &group_target, &pinned_id, TimestampMs(2))
            .unwrap();
        assert!(
            store
                .set_pinned(&group_target, &pinned_id, true, TimestampMs(3))
                .unwrap()
        );

        let evicted_png = b"\x89PNG\r\n\x1a\noldest-group-image";
        let evicted_hash = ContentHash::from_bytes(evicted_png);
        let img_id = store
            .add_image(evicted_png, "Snipaste".into(), TimestampMs(10))
            .unwrap();
        store
            .move_clip(&PartitionTarget::Default, &group_target, &img_id, TimestampMs(10))
            .unwrap();

        for i in 1..=DEFAULT_MAX_UNPINNED {
            let cid = store.add_text(format!("f-clip-{i}"), "Code".into(), TimestampMs(100 + i as i64));
            store
                .move_clip(
                    &PartitionTarget::Default,
                    &group_target,
                    &cid,
                    TimestampMs(100 + i as i64),
                )
                .unwrap();
        }

        let clips = store.clips_in(&group_target).unwrap();
        assert_eq!(clips.len(), DEFAULT_MAX_UNPINNED + 1);
        assert!(clips.iter().any(|c| c.id == pinned_id && c.pinned));
        assert!(!clips.iter().any(|c| c.id == img_id));
        let report = store.save().unwrap();
        assert_eq!(report.images_deleted, 1);
        assert!(!tmp.paths().image_file(&evicted_hash).exists());

        // Pre-existing oversized group JSONL is NOT trimmed on load, only on next mutation.
        let oversized: Vec<Clip> = (0..DEFAULT_MAX_UNPINNED + 5)
            .map(|i| Clip::new_text(format!("disk-{i}"), "Code".into(), TimestampMs(i as i64)))
            .collect();
        file_io::jsonl::save_clips(&tmp.paths().group_jsonl(&group_id), &oversized).unwrap();

        let mut reopened = HistoryStore::open(tmp.paths()).unwrap();
        assert_eq!(
            reopened.clips_in(&group_target).unwrap().len(),
            DEFAULT_MAX_UNPINNED + 5
        );
        let extra = reopened.add_text("incoming".into(), "Code".into(), TimestampMs(50_000));
        reopened
            .move_clip(&PartitionTarget::Default, &group_target, &extra, TimestampMs(50_000))
            .unwrap();
        let after = reopened.clips_in(&group_target).unwrap();
        assert_eq!(after.len(), DEFAULT_MAX_UNPINNED);
        assert!(after.iter().any(|c| c.content == "incoming"));
        assert!(!after.iter().any(|c| c.content == "disk-0"));
        assert!(!after.iter().any(|c| c.content == "disk-5"));
        assert!(after.iter().any(|c| c.content == "disk-6"));
    }

    #[test]
    fn clear_partition_removes_pinned_clips_respects_empty_noop_and_cleans_orphan_images() {
        let tmp = TempHistoryDir::new();
        let shared_png = b"\x89PNG\r\n\x1a\nshared-image";
        let shared_hash = ContentHash::from_bytes(shared_png);
        let group_only_png = b"\x89PNG\r\n\x1a\ngroup-only-image";
        let group_only_hash = ContentHash::from_bytes(group_only_png);
        let group_id;
        let empty_group_id;

        {
            let mut store = HistoryStore::open(tmp.paths()).unwrap();
            let text_id = store.add_text("pinned".into(), "Code".into(), TimestampMs(10));
            assert!(
                store
                    .set_pinned(&PartitionTarget::Default, &text_id, true, TimestampMs(20))
                    .unwrap()
            );
            store
                .add_image(shared_png, "Chrome".into(), TimestampMs(30))
                .unwrap();

            group_id = store
                .create_group("Work".into(), 0x336699, TimestampMs(40))
                .unwrap();
            empty_group_id = store
                .create_group("Empty".into(), 0x6699cc, TimestampMs(41))
                .unwrap();
            let g_target = PartitionTarget::Group(group_id.clone());

            let g_text = store.add_text("group-pinned".into(), "Notes".into(), TimestampMs(42));
            store
                .move_clip(&PartitionTarget::Default, &g_target, &g_text, TimestampMs(43))
                .unwrap();
            assert!(
                store
                    .set_pinned(&g_target, &g_text, true, TimestampMs(44))
                    .unwrap()
            );
            let g_shared = store
                .add_image(shared_png, "Chrome".into(), TimestampMs(45))
                .unwrap();
            store
                .move_clip(&PartitionTarget::Default, &g_target, &g_shared, TimestampMs(46))
                .unwrap();
            let g_only = store
                .add_image(group_only_png, "Snipaste".into(), TimestampMs(47))
                .unwrap();
            store
                .move_clip(&PartitionTarget::Default, &g_target, &g_only, TimestampMs(48))
                .unwrap();
            // Re-copy shared_png into Default after moving the previous copy into Work.
            store
                .add_image(shared_png, "Chrome".into(), TimestampMs(49))
                .unwrap();

            store.save().unwrap();
            assert!(!store.is_dirty());

            // Clearing Default removes all clips including pinned ones and queues image cleanup.
            assert_eq!(store.clear_partition(&PartitionTarget::Default).unwrap(), 2);
            assert!(store.default_clips().is_empty());
            assert!(store.is_dirty());
            let r1 = store.save().unwrap();
            assert!(r1.default_saved);
            assert_eq!(r1.images_deleted, 0);
            assert!(tmp.paths().image_file(&shared_hash).exists());

            // Clearing an already-empty partition is a no-op and does not dirty the store.
            assert_eq!(store.clear_partition(&PartitionTarget::Default).unwrap(), 0);
            assert_eq!(
                store
                    .clear_partition(&PartitionTarget::Group(empty_group_id.clone()))
                    .unwrap(),
                0
            );
            assert!(!store.is_dirty());
        }

        // Reopen with Work unloaded; clearing it lazily loads, removes pinned+images, preserves meta,
        // and deletes both now-orphaned PNGs on save().
        let mut reopened = HistoryStore::open(tmp.paths()).unwrap();
        assert!(!reopened.groups()[0].is_loaded());
        assert_eq!(
            reopened
                .clear_partition(&PartitionTarget::Group(group_id.clone()))
                .unwrap(),
            3
        );
        assert!(reopened.groups()[0].is_loaded());
        assert_eq!(reopened.groups()[0].meta.name, "Work");
        assert!(reopened.groups()[0].clips().unwrap().is_empty());
        assert!(reopened.is_dirty());
        let r2 = reopened.save().unwrap();
        assert_eq!(r2.groups_saved, 1);
        assert_eq!(r2.images_deleted, 2);
        assert!(!tmp.paths().image_file(&shared_hash).exists());
        assert!(!tmp.paths().image_file(&group_only_hash).exists());
        assert_eq!(reopened.groups().len(), 2);
    }
}

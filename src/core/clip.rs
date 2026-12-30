//! Single-clip entities and reusable per-partition `ClipList` storage.

use std::cmp::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::search::SearchIndex;

/// Per-partition cap for unpinned clips (pinned clips are never evicted).
pub const DEFAULT_MAX_UNPINNED: usize = 1_000;

/// Unique identifier for a `Clip`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ClipId(pub String);

impl ClipId {
    pub fn new() -> Self {
        Self(Uuid::new_v4().to_string())
    }
}

impl Default for ClipId {
    fn default() -> Self {
        Self::new()
    }
}

/// Content kind for a `Clip`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipKind {
    Text,
    Image,
}

/// Lowercase MD5 hex fingerprint computed from a `Clip`'s canonical content bytes.
/// Used for deduplication inside `Default History`, move-in deduplication, and PNG filenames.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContentHash(pub String);

impl ContentHash {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let digest = Md5::digest(bytes);
        let mut hex = String::with_capacity(32);
        for byte in digest {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{byte:02x}");
        }
        Self(hex)
    }

    pub fn image_filename(&self) -> String {
        format!("{}.png", self.0)
    }

    pub fn image_rel_path(&self) -> String {
        format!("images/{}.png", self.0)
    }
}

/// Milliseconds since Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct TimestampMs(pub i64);

impl TimestampMs {
    pub fn now() -> Self {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        Self(ms)
    }
}

/// A single captured clipboard snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clip {
    pub id: ClipId,
    pub kind: ClipKind,
    pub content: String,
    pub content_len: usize,
    pub content_hash: ContentHash,
    pub source_app: String,
    pub image_path: Option<String>,
    pub image_size_bytes: Option<u64>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub pinned_at: Option<TimestampMs>,
    pub created_at: TimestampMs,
}

impl Clip {
    pub fn new_text(content: String, source_app: String, created_at: TimestampMs) -> Self {
        let content_hash = ContentHash::from_bytes(content.as_bytes());
        let content_len = content.chars().count();
        Self {
            id: ClipId::new(),
            kind: ClipKind::Text,
            content,
            content_len,
            content_hash,
            source_app,
            image_path: None,
            image_size_bytes: None,
            pinned: false,
            pinned_at: None,
            created_at,
        }
    }

    pub fn new_image(
        content_hash: ContentHash,
        image_size_bytes: u64,
        source_app: String,
        created_at: TimestampMs,
    ) -> Self {
        let image_path = Some(content_hash.image_rel_path());
        Self {
            id: ClipId::new(),
            kind: ClipKind::Image,
            content: String::new(),
            content_len: 0,
            content_hash,
            source_app,
            image_path,
            image_size_bytes: Some(image_size_bytes),
            pinned: false,
            pinned_at: None,
            created_at,
        }
    }
}

/// Default display order: pinned first (most recently pinned first), then newest `created_at`.
pub(crate) fn cmp_display_order(a: &Clip, b: &Clip) -> Ordering {
    b.pinned
        .cmp(&a.pinned)
        .then_with(|| b.pinned_at.cmp(&a.pinned_at))
        .then_with(|| b.created_at.cmp(&a.created_at))
}

/// Single-partition in-memory clip collection with a paired lowercase `SearchIndex`.
/// Reused by both `Default History` and each `Group` (capped at `DEFAULT_MAX_UNPINNED`).
#[derive(Debug)]
pub struct ClipList {
    clips: Vec<Clip>,
    search_index: SearchIndex,
    max_unpinned: Option<usize>,
    dedup_on_insert: bool,
    dirty: bool,
}

impl ClipList {
    pub fn new(max_unpinned: Option<usize>, dedup_on_insert: bool) -> Self {
        Self {
            clips: Vec::new(),
            search_index: SearchIndex::new(),
            max_unpinned,
            dedup_on_insert,
            dirty: false,
        }
    }

    pub fn from_loaded(
        clips: Vec<Clip>,
        max_unpinned: Option<usize>,
        dedup_on_insert: bool,
    ) -> Self {
        let search_index = SearchIndex::from_clips(&clips);
        Self {
            clips,
            search_index,
            max_unpinned,
            dedup_on_insert,
            dirty: false,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn mark_clean(&mut self) {
        self.dirty = false;
    }

    pub fn len(&self) -> usize {
        self.clips.len()
    }

    pub fn is_empty(&self) -> bool {
        self.clips.is_empty()
    }

    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }

    pub fn ordered_clips(&self) -> Vec<&Clip> {
        let mut refs: Vec<&Clip> = self.clips.iter().collect();
        refs.sort_unstable_by(|a, b| cmp_display_order(a, b));
        refs
    }

    pub fn get(&self, id: &ClipId) -> Option<&Clip> {
        self.clips.iter().find(|c| &c.id == id)
    }

    pub fn contains_image_hash(&self, hash: &ContentHash) -> bool {
        self.clips
            .iter()
            .any(|c| c.kind == ClipKind::Image && &c.content_hash == hash)
    }

    pub fn image_hashes(&self) -> Vec<ContentHash> {
        self.clips
            .iter()
            .filter(|c| c.kind == ClipKind::Image)
            .map(|c| c.content_hash.clone())
            .collect()
    }

    /// Inserts a clip honoring this list's `dedup_on_insert` policy and returns any
    /// image `ContentHash`es evicted by `max_unpinned`.
    pub fn push(&mut self, clip: Clip) -> (ClipId, Vec<ContentHash>) {
        if self.dedup_on_insert {
            self.insert_dedup(clip)
        } else {
            let id = clip.id.clone();
            self.search_index.push(&clip);
            self.clips.push(clip);
            self.dirty = true;
            let evicted = self.evict_overflow();
            (id, evicted)
        }
    }

    /// Inserts a clip, deduplicating against any existing clip in this list with the same
    /// `ContentHash` by bumping its `created_at` (and keeping its `id` and `pinned` state).
    pub fn insert_dedup(&mut self, clip: Clip) -> (ClipId, Vec<ContentHash>) {
        if let Some(idx) = self
            .clips
            .iter()
            .position(|c| c.content_hash == clip.content_hash)
        {
            let existing = &mut self.clips[idx];
            existing.created_at = clip.created_at;
            if !clip.source_app.is_empty() && existing.source_app != clip.source_app {
                existing.source_app = clip.source_app;
                self.search_index
                    .update_source_app(idx, &existing.source_app);
            }
            self.dirty = true;
            return (existing.id.clone(), Vec::new());
        }

        let id = clip.id.clone();
        self.search_index.push(&clip);
        self.clips.push(clip);
        self.dirty = true;
        let evicted = self.evict_overflow();
        (id, evicted)
    }

    pub fn remove(&mut self, id: &ClipId) -> Option<Clip> {
        let idx = self.clips.iter().position(|c| &c.id == id)?;
        self.search_index.remove(idx);
        let removed = self.clips.remove(idx);
        self.dirty = true;
        Some(removed)
    }

    /// Removes all clips (including pinned clips) and returns any removed image hashes.
    /// Leaves `dirty` unchanged when the list is already empty.
    pub fn clear(&mut self) -> Vec<ContentHash> {
        if self.clips.is_empty() {
            return Vec::new();
        }
        let images = self.image_hashes();
        self.clips.clear();
        self.search_index = SearchIndex::new();
        self.dirty = true;
        images
    }

    /// Updates `pinned` (and `pinned_at`) on the target clip. Returns `None` if not found, or
    /// `Some(evicted_image_hashes)` if found (unpinning may trigger eviction when capped).
    pub fn set_pinned(
        &mut self,
        id: &ClipId,
        pinned: bool,
        now: TimestampMs,
    ) -> Option<Vec<ContentHash>> {
        let idx = self.clips.iter().position(|c| &c.id == id)?;
        if self.clips[idx].pinned == pinned {
            return Some(Vec::new());
        }
        self.clips[idx].pinned = pinned;
        self.clips[idx].pinned_at = pinned.then_some(now);
        self.dirty = true;
        let evicted = if !pinned {
            self.evict_overflow()
        } else {
            Vec::new()
        };
        Some(evicted)
    }

    pub fn search(&self, query: &str) -> Vec<&Clip> {
        self.search_index.search(&self.clips, query)
    }

    fn evict_overflow(&mut self) -> Vec<ContentHash> {
        let Some(limit) = self.max_unpinned else {
            return Vec::new();
        };

        let mut unpinned: Vec<(usize, TimestampMs)> = self
            .clips
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.pinned)
            .map(|(idx, c)| (idx, c.created_at))
            .collect();

        if unpinned.len() <= limit {
            return Vec::new();
        }

        let excess = unpinned.len() - limit;
        unpinned.sort_unstable_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));

        let mut to_remove: Vec<usize> = unpinned.into_iter().take(excess).map(|(i, _)| i).collect();
        to_remove.sort_unstable_by(|a, b| b.cmp(a));

        let mut evicted_images = Vec::new();
        for idx in to_remove {
            self.search_index.remove(idx);
            let removed = self.clips.remove(idx);
            if removed.kind == ClipKind::Image {
                evicted_images.push(removed.content_hash);
            }
        }
        evicted_images
    }
}

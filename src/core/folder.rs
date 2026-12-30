//! User-created `Folder` metadata and lazily-loaded per-folder `ClipList`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::clip::{Clip, ClipList, TimestampMs};

/// Unique identifier for a user-created `Folder`, used directly as `<id>.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FolderId(pub String);

impl FolderId {
    pub fn new() -> Self {
        Self(Uuid::new_v4().to_string())
    }
}

impl Default for FolderId {
    fn default() -> Self {
        Self::new()
    }
}

/// Persisted metadata stored in `folders.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderMeta {
    pub id: FolderId,
    pub name: String,
    pub color: u32,
    pub created_at: TimestampMs,
    pub sort_order: i64,
}

/// A single user-created folder instance owning its own lazily-loaded `ClipList`.
#[derive(Debug)]
pub struct Folder {
    pub meta: FolderMeta,
    clips: Option<ClipList>,
}

impl Folder {
    /// Creates a brand-new empty folder in memory (already loaded) with a fixed RGB color.
    pub fn new(name: String, color: u32, created_at: TimestampMs, sort_order: i64) -> Self {
        Self {
            meta: FolderMeta {
                id: FolderId::new(),
                name,
                color,
                created_at,
                sort_order,
            },
            clips: Some(ClipList::new(None, false)),
        }
    }

    /// Reconstructs folder metadata at startup without loading its JSONL file.
    pub fn from_meta(meta: FolderMeta) -> Self {
        Self { meta, clips: None }
    }

    pub fn is_loaded(&self) -> bool {
        self.clips.is_some()
    }

    pub fn is_dirty(&self) -> bool {
        self.clips.as_ref().is_some_and(ClipList::is_dirty)
    }

    pub fn load_clips(&mut self, clips: Vec<Clip>) {
        self.clips = Some(ClipList::from_loaded(clips, None, false));
    }

    pub fn rename(&mut self, new_name: String) {
        self.meta.name = new_name;
    }

    pub fn clips(&self) -> Option<&ClipList> {
        self.clips.as_ref()
    }

    pub fn clips_mut(&mut self) -> Option<&mut ClipList> {
        self.clips.as_mut()
    }
}

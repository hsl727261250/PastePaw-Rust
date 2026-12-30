//! User-created `Group` metadata and lazily-loaded per-group `ClipList`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::clip::{Clip, ClipList, DEFAULT_MAX_UNPINNED, TimestampMs};

/// Maximum number of user-created custom `Group`s (excluding `Default History`).
pub const MAX_GROUPS: usize = 100;

/// Unique identifier for a user-created `Group`, used directly as `<id>.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GroupId(pub String);

impl GroupId {
    pub fn new() -> Self {
        Self(Uuid::new_v4().to_string())
    }
}

impl Default for GroupId {
    fn default() -> Self {
        Self::new()
    }
}

/// Persisted metadata stored in `groups.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupMeta {
    pub id: GroupId,
    pub name: String,
    pub color: u32,
    pub created_at: TimestampMs,
    pub sort_order: i64,
}

/// A single user-created group instance owning its own lazily-loaded `ClipList`.
#[derive(Debug)]
pub struct Group {
    pub meta: GroupMeta,
    clips: Option<ClipList>,
}

impl Group {
    /// Creates a brand-new empty group in memory (already loaded) with a fixed RGB color.
    pub fn new(name: String, color: u32, created_at: TimestampMs, sort_order: i64) -> Self {
        Self {
            meta: GroupMeta {
                id: GroupId::new(),
                name,
                color,
                created_at,
                sort_order,
            },
            clips: Some(ClipList::new(Some(DEFAULT_MAX_UNPINNED), false)),
        }
    }

    /// Reconstructs group metadata at startup without loading its JSONL file.
    pub fn from_meta(meta: GroupMeta) -> Self {
        Self { meta, clips: None }
    }

    pub fn is_loaded(&self) -> bool {
        self.clips.is_some()
    }

    pub fn is_dirty(&self) -> bool {
        self.clips.as_ref().is_some_and(ClipList::is_dirty)
    }

    pub fn load_clips(&mut self, clips: Vec<Clip>) {
        self.clips = Some(ClipList::from_loaded(
            clips,
            Some(DEFAULT_MAX_UNPINNED),
            false,
        ));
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

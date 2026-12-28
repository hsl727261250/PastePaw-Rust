/// Stable external identifier for a clip (maps to `clips.uuid` in SQLite).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClipId(pub String);

/// SHA-256 fingerprint of a clip's canonical content bytes.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContentHash(pub String);

/// Milliseconds since UNIX epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TimestampMs(pub i64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    Text,
    Image,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageMeta {
    pub width: u32,
    pub height: u32,
    pub size_bytes: u64,
    pub file_path: Option<String>,
}

/// Content payload supported in Phase 1: plain text and PNG images.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipContent {
    Text(String),
    Image(ImageMeta),
}

impl ClipContent {
    pub fn kind(&self) -> ClipKind {
        match self {
            Self::Text(_) => ClipKind::Text,
            Self::Image(_) => ClipKind::Image,
        }
    }

    pub fn as_ai_input_text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text.as_str()),
            Self::Image(_) => None,
        }
    }
}

/// Aggregate root representing a captured clipboard history entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    pub id: ClipId,
    pub content: ClipContent,
    pub preview: String,
    pub content_hash: ContentHash,
    pub created_at: TimestampMs,
}

/// Lightweight summary projection used by the horizontal clip list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipSummary {
    pub id: ClipId,
    pub kind: ClipKind,
    pub preview: String,
    pub content_len: usize,
    pub image_path: Option<String>,
    pub image_size_bytes: Option<u64>,
    pub created_at: TimestampMs,
}

/// Query parameters for listing or searching clips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipQuery {
    pub search: Option<String>,
    pub limit: usize,
    pub offset: usize,
}

impl Default for ClipQuery {
    fn default() -> Self {
        Self {
            search: None,
            limit: 20,
            offset: 0,
        }
    }
}

use std::path::PathBuf;

/// Placeholder for SQLite connection pool and Phase 1 schema migrations (`clips`, `clip_images`).
pub struct SqliteDatabase {
    pub path: PathBuf,
}

impl SqliteDatabase {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn migrate(&self) {
        // TODO: add sqlite crate and create `clips` and `clip_images` tables.
    }
}

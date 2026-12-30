//! Domain wrappers over `core::file_sync` for clips JSONL and group metadata JSON.

use std::io;
use std::path::Path;

use crate::core::clip::Clip;
use crate::core::file_sync;
use crate::core::group::GroupMeta;

/// Streams a JSONL file line by line, skipping malformed lines with a warning log.
/// Returns an empty `Vec` when the file does not exist yet.
pub fn load_clips(path: &Path) -> io::Result<Vec<Clip>> {
    Ok(file_sync::read_jsonl::<Clip>(path)?.items)
}

/// Atomically rewrites all clips of a single partition as one JSON object per line.
pub fn save_clips(path: &Path, clips: &[Clip]) -> io::Result<()> {
    file_sync::write_jsonl(path, clips)
}

/// Loads `groups.json`. Returns an empty `Vec` if missing or logs a warning if malformed.
pub fn load_groups(path: &Path) -> io::Result<Vec<GroupMeta>> {
    match file_sync::read_json::<Vec<GroupMeta>>(path) {
        Ok(Some(metas)) => Ok(metas),
        Ok(None) => Ok(Vec::new()),
        Err(err) => {
            tracing::warn!(
                path = %path.display(),
                error = %err,
                "failed to parse group registry"
            );
            Ok(Vec::new())
        }
    }
}

/// Atomically writes `groups.json`.
pub fn save_groups(path: &Path, metas: &[GroupMeta]) -> io::Result<()> {
    file_sync::write_json_pretty(path, metas)
}

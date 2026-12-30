//! External MD5-named PNG file storage and chunked reference scanning for safe orphan cleanup.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};

use memchr::memmem;

use crate::core::clip::ContentHash;
use crate::core::file_io::HistoryPaths;
use crate::core::file_sync;

const SCAN_CHUNK_SIZE: usize = 64 * 1024;

/// Immediately writes `png_bytes` to `images/<md5>.png` if absent (idempotent by MD5).
pub fn write_image(paths: &HistoryPaths, hash: &ContentHash, png_bytes: &[u8]) -> io::Result<PathBuf> {
    let target = paths.image_file(hash);
    if target.exists() {
        tracing::debug!(
            hash = hash.0.get(..8).unwrap_or(&hash.0),
            bytes = png_bytes.len(),
            "image file already exists, skipping write"
        );
        return Ok(target);
    }
    file_sync::write_bytes(&target, png_bytes)?;
    tracing::debug!(
        hash = hash.0.get(..8).unwrap_or(&hash.0),
        bytes = png_bytes.len(),
        "wrote image file"
    );
    Ok(target)
}

pub fn read_image(paths: &HistoryPaths, rel_path: &str) -> io::Result<Vec<u8>> {
    let path = paths.image_path_from_rel(rel_path);
    file_sync::read_bytes(&path)?.ok_or_else(|| {
        io::Error::new(
            ErrorKind::NotFound,
            format!("image file not found: {}", path.display()),
        )
    })
}

pub fn delete_image_if_exists(paths: &HistoryPaths, hash: &ContentHash) -> io::Result<()> {
    tracing::debug!(
        hash = hash.0.get(..8).unwrap_or(&hash.0),
        "removing orphan image file if present"
    );
    file_sync::remove_if_exists(&paths.image_file(hash))
}

/// Scans raw bytes of an unloaded JSONL file for `<md5>.png` references without parsing JSON.
/// Returns the subset of `candidates` found in the file.
pub fn find_referenced_hashes(
    path: &Path,
    candidates: &HashSet<ContentHash>,
) -> io::Result<HashSet<ContentHash>> {
    let mut found = HashSet::new();
    if candidates.is_empty() {
        return Ok(found);
    }

    let mut file = match File::open(path) {
        Ok(f) => f,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(found),
        Err(err) => return Err(err),
    };

    let needles: Vec<(ContentHash, String)> = candidates
        .iter()
        .map(|h| (h.clone(), h.image_filename()))
        .collect();
    let max_overlap = needles
        .iter()
        .map(|(_, s)| s.len())
        .max()
        .unwrap_or(0)
        .saturating_sub(1);

    let mut buf = vec![0u8; SCAN_CHUNK_SIZE + max_overlap];
    let mut carried = 0usize;

    loop {
        let n = file.read(&mut buf[carried..])?;
        if n == 0 {
            break;
        }
        let valid_len = carried + n;
        let window = &buf[..valid_len];

        for (hash, filename) in &needles {
            if found.contains(hash) {
                continue;
            }
            if memmem::find(window, filename.as_bytes()).is_some() {
                found.insert(hash.clone());
            }
        }

        if found.len() == candidates.len() {
            break;
        }

        if max_overlap > 0 && valid_len > max_overlap {
            buf.copy_within(valid_len - max_overlap..valid_len, 0);
            carried = max_overlap;
        } else {
            carried = valid_len;
        }
    }

    Ok(found)
}

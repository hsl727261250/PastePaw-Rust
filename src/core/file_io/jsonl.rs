//! Tolerant streaming JSONL reader and atomic writer for clips and folder metadata.

use std::fs::File;
use std::io::{self, BufRead, BufReader, ErrorKind, Write};
use std::path::Path;

use crate::core::clip::Clip;
use crate::core::file_io::atomic_write;
use crate::core::folder::FolderMeta;

/// Streams a JSONL file line by line, skipping malformed lines with a warning log.
/// Returns an empty `Vec` when the file does not exist yet.
pub fn load_clips(path: &Path) -> io::Result<Vec<Clip>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };

    let mut reader = BufReader::with_capacity(64 * 1024, file);
    let mut line = String::with_capacity(4096);
    let mut clips = Vec::new();
    let mut line_no = 0usize;

    loop {
        line.clear();
        let bytes_read = match reader.read_line(&mut line) {
            Ok(n) => n,
            Err(err) if err.kind() == ErrorKind::InvalidData => {
                line_no += 1;
                tracing::warn!(
                    path = %path.display(),
                    line_no,
                    error = %err,
                    "skipping invalid UTF-8 JSONL line"
                );
                continue;
            }
            Err(err) => return Err(err),
        };
        if bytes_read == 0 {
            break;
        }
        line_no += 1;
        let trimmed = line.trim_end_matches(['\n', '\r']);
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<Clip>(trimmed) {
            Ok(clip) => clips.push(clip),
            Err(err) => {
                tracing::warn!(
                    path = %path.display(),
                    line_no,
                    error = %err,
                    "skipping corrupted JSONL line"
                );
            }
        }
    }

    Ok(clips)
}

/// Atomically rewrites all clips of a single partition as one JSON object per line.
pub fn save_clips(path: &Path, clips: &[Clip]) -> io::Result<()> {
    atomic_write(path, |writer| {
        for clip in clips {
            serde_json::to_writer(&mut *writer, clip).map_err(io::Error::other)?;
            writer.write_all(b"\n")?;
        }
        Ok(())
    })
}

/// Loads `folders.json`. Returns an empty `Vec` if missing or logs a warning if malformed.
pub fn load_folders(path: &Path) -> io::Result<Vec<FolderMeta>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };

    let reader = BufReader::new(file);
    match serde_json::from_reader::<_, Vec<FolderMeta>>(reader) {
        Ok(metas) => Ok(metas),
        Err(err) => {
            tracing::warn!(
                path = %path.display(),
                error = %err,
                "failed to parse folder registry"
            );
            Ok(Vec::new())
        }
    }
}

/// Atomically writes `folders.json`.
pub fn save_folders(path: &Path, metas: &[FolderMeta]) -> io::Result<()> {
    atomic_write(path, |writer| {
        serde_json::to_writer_pretty(&mut *writer, metas).map_err(io::Error::other)?;
        writer.write_all(b"\n")?;
        Ok(())
    })
}

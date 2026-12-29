//! Filesystem paths and atomic write helpers under `~/.pastepaw-rust/history/`.

pub mod image;
pub mod jsonl;

use std::fs::{self, File};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::core::clip::ContentHash;
use crate::core::folder::FolderId;

/// Directory layout for persisted clipboard history.
#[derive(Debug, Clone)]
pub struct HistoryPaths {
    root: PathBuf,
}

impl HistoryPaths {
    pub fn default_paths() -> io::Result<Self> {
        let home = dirs::home_dir()
            .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "home directory unavailable"))?;
        Ok(Self::from_root(home.join(".pastepaw-rust").join("history")))
    }

    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn default_jsonl(&self) -> PathBuf {
        self.root.join("default.jsonl")
    }

    pub fn folders_json(&self) -> PathBuf {
        self.root.join("folders.json")
    }

    pub fn folders_dir(&self) -> PathBuf {
        self.root.join("folders")
    }

    pub fn folder_jsonl(&self, id: &FolderId) -> PathBuf {
        self.folders_dir().join(format!("{}.jsonl", id.0))
    }

    pub fn images_dir(&self) -> PathBuf {
        self.root.join("images")
    }

    pub fn image_file(&self, hash: &ContentHash) -> PathBuf {
        self.images_dir().join(hash.image_filename())
    }

    pub fn image_path_from_rel(&self, rel_path: &str) -> PathBuf {
        self.root.join(rel_path)
    }
}

/// Atomically writes `path` via a unique sibling temp file, `flush`, `sync_data`, and `rename`.
pub fn atomic_write(
    path: &Path,
    write_fn: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>,
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let filename = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("data");
    let tmp_path = path.with_file_name(format!(".{filename}.{}.tmp", Uuid::new_v4()));

    let write_result = (|| -> io::Result<()> {
        let file = File::create(&tmp_path)?;
        let mut writer = BufWriter::with_capacity(64 * 1024, file);
        write_fn(&mut writer)?;
        writer.flush()?;
        writer.get_ref().sync_data()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    Ok(())
}

pub fn remove_file_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

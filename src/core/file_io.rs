//! Filesystem path layout under `~/.pastepaw-rust/history/`.

pub mod image;
pub mod jsonl;

use std::io;
use std::path::{Path, PathBuf};

use crate::core::clip::ContentHash;
use crate::core::file_sync;
use crate::core::folder::FolderId;

/// Directory layout for persisted clipboard history.
#[derive(Debug, Clone)]
pub struct HistoryPaths {
    root: PathBuf,
}

impl HistoryPaths {
    pub fn default_paths() -> io::Result<Self> {
        Ok(Self::from_root(file_sync::app_data_dir()?.join("history")))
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

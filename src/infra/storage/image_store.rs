use std::path::PathBuf;

use crate::domain::clip::ClipId;
use crate::domain::error::{DomainError, DomainResult};
use crate::domain::ports::ImageStore;

/// Persists full-resolution clipboard images on disk under `<data_dir>/images/<clip_id>.png`.
pub struct FileImageStore {
    pub root_dir: PathBuf,
}

impl FileImageStore {
    pub fn new(root_dir: PathBuf) -> Self {
        Self { root_dir }
    }
}

impl ImageStore for FileImageStore {
    fn save_png(&self, id: &ClipId, bytes: &[u8]) -> DomainResult<String> {
        std::fs::create_dir_all(&self.root_dir).map_err(|e| DomainError::Storage(e.to_string()))?;
        let path = self.root_dir.join(format!("{}.png", id.0));
        std::fs::write(&path, bytes).map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(path.to_string_lossy().to_string())
    }

    fn load_png(&self, path: &str) -> DomainResult<Vec<u8>> {
        std::fs::read(path).map_err(|e| DomainError::Storage(e.to_string()))
    }

    fn remove(&self, path: &str) -> DomainResult<()> {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(DomainError::Storage(e.to_string())),
        }
    }
}

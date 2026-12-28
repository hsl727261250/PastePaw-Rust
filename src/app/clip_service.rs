use std::sync::Arc;

use crate::app::settings_service::SettingsService;
use crate::app::window_controller::WindowController;
use crate::domain::clip::{Clip, ClipContent, ClipId, ClipQuery, ClipSummary};
use crate::domain::error::{DomainError, DomainResult};
use crate::domain::ports::{ClipRepository, ClipboardPort, ImageStore, InputInjector};

/// Coordinates clip history queries, deletion, and auto-paste execution.
pub struct ClipService {
    repo: Arc<dyn ClipRepository>,
    images: Arc<dyn ImageStore>,
    clipboard: Arc<dyn ClipboardPort>,
    input: Arc<dyn InputInjector>,
    settings: Arc<SettingsService>,
    window: Arc<WindowController>,
}

impl ClipService {
    pub fn new(
        repo: Arc<dyn ClipRepository>,
        images: Arc<dyn ImageStore>,
        clipboard: Arc<dyn ClipboardPort>,
        input: Arc<dyn InputInjector>,
        settings: Arc<SettingsService>,
        window: Arc<WindowController>,
    ) -> Self {
        Self {
            repo,
            images,
            clipboard,
            input,
            settings,
            window,
        }
    }

    pub fn list(&self, query: &ClipQuery) -> DomainResult<Vec<ClipSummary>> {
        self.repo.list(query)
    }

    pub fn get(&self, id: &ClipId) -> DomainResult<Option<Clip>> {
        self.repo.get(id)
    }

    pub fn count(&self) -> DomainResult<usize> {
        self.repo.count()
    }

    pub fn delete(&self, id: &ClipId) -> DomainResult<()> {
        if let Some(image_path) = self.repo.delete(id)? {
            self.images.remove(&image_path)?;
        }
        Ok(())
    }

    pub fn clear_all(&self) -> DomainResult<()> {
        let image_paths = self.repo.clear_all()?;
        for path in image_paths {
            self.images.remove(&path)?;
        }
        Ok(())
    }

    /// Writes the clip back to the system clipboard, hides PastePaw,
    /// restores the previous foreground window, and injects the paste chord.
    pub fn paste(&self, id: &ClipId) -> DomainResult<()> {
        let clip = self
            .repo
            .get(id)?
            .ok_or_else(|| DomainError::ClipNotFound(id.0.clone()))?;

        match &clip.content {
            ClipContent::Text(text) => self.clipboard.write_text(text)?,
            ClipContent::Image(meta) => {
                if let Some(path) = meta.file_path.as_deref() {
                    let bytes = self.images.load_png(path)?;
                    self.clipboard.write_image_png(&bytes)?;
                }
            }
        }

        // TODO: notify IngestionCoordinator to suppress the resulting self-paste event.
        self.repo.bump_created_at(id)?;

        let method = self.settings.get().paste_method;
        self.window.hide()?;
        self.window.restore_previous_foreground();
        self.input.send_paste(method)
    }
}

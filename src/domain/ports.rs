//! Seam traits implemented by `infra` and `platform` adapters (Phase 1).
//!
//! Keep each interface small and expressed strictly in domain types.

use crate::domain::ai::{AiRequest, AiSettings};
use crate::domain::clip::{Clip, ClipId, ClipQuery, ClipSummary, ContentHash};
use crate::domain::error::DomainResult;
use crate::domain::settings::{AppSettings, PasteMethod};

pub trait ClipRepository: Send + Sync {
    fn list(&self, query: &ClipQuery) -> DomainResult<Vec<ClipSummary>>;
    fn get(&self, id: &ClipId) -> DomainResult<Option<Clip>>;
    fn find_by_hash(&self, hash: &ContentHash) -> DomainResult<Option<Clip>>;
    fn save(&self, clip: &Clip) -> DomainResult<()>;
    fn bump_created_at(&self, id: &ClipId) -> DomainResult<()>;
    fn delete(&self, id: &ClipId) -> DomainResult<Option<String>>;
    fn clear_all(&self) -> DomainResult<Vec<String>>;
    fn count(&self) -> DomainResult<usize>;
}

pub trait ImageStore: Send + Sync {
    fn save_png(&self, id: &ClipId, bytes: &[u8]) -> DomainResult<String>;
    fn load_png(&self, path: &str) -> DomainResult<Vec<u8>>;
    fn remove(&self, path: &str) -> DomainResult<()>;
}

pub trait SettingsStore: Send + Sync {
    fn load(&self) -> DomainResult<AppSettings>;
    fn save(&self, settings: &AppSettings) -> DomainResult<()>;
}

pub trait ClipboardPort: Send + Sync {
    fn read_text(&self) -> DomainResult<Option<String>>;
    fn read_image_png(&self) -> DomainResult<Option<(Vec<u8>, u32, u32)>>;
    fn write_text(&self, text: &str) -> DomainResult<()>;
    fn write_image_png(&self, png_bytes: &[u8]) -> DomainResult<()>;
}

pub trait InputInjector: Send + Sync {
    fn send_paste(&self, method: PasteMethod) -> DomainResult<()>;
}

pub trait AiClient: Send + Sync {
    fn ask(&self, request: &AiRequest, config: &AiSettings) -> DomainResult<String>;
}

pub trait WindowControl: Send + Sync {
    fn show(&self) -> DomainResult<()>;
    fn hide(&self) -> DomainResult<()>;
    fn is_visible_and_focused(&self) -> bool;
    fn restore_previous_foreground(&self);
}

use std::path::PathBuf;

use crate::domain::error::DomainResult;
use crate::domain::ports::SettingsStore;
use crate::domain::settings::AppSettings;

/// Persists `AppSettings` to `settings.json` (atomic write when implemented).
pub struct JsonSettingsStore {
    pub path: PathBuf,
}

impl JsonSettingsStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl SettingsStore for JsonSettingsStore {
    fn load(&self) -> DomainResult<AppSettings> {
        // TODO: deserialize JSON with serde once added to Cargo.toml.
        Ok(AppSettings::default())
    }

    fn save(&self, _settings: &AppSettings) -> DomainResult<()> {
        // TODO: serialize to temp file and rename atomically for thread safety.
        Ok(())
    }
}

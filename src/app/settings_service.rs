use std::sync::{Arc, RwLock};

use crate::domain::error::DomainResult;
use crate::domain::ports::SettingsStore;
use crate::domain::settings::AppSettings;

/// Holds the in-memory settings cache and synchronizes updates with `SettingsStore`.
pub struct SettingsService {
    store: Arc<dyn SettingsStore>,
    cache: RwLock<AppSettings>,
}

impl SettingsService {
    pub fn new(store: Arc<dyn SettingsStore>) -> Self {
        let initial = store.load().unwrap_or_default();
        Self {
            store,
            cache: RwLock::new(initial),
        }
    }

    pub fn get(&self) -> AppSettings {
        self.cache.read().expect("settings lock poisoned").clone()
    }

    pub fn save(&self, settings: AppSettings) -> DomainResult<()> {
        self.store.save(&settings)?;
        *self.cache.write().expect("settings lock poisoned") = settings;
        Ok(())
    }
}

//! Persistent application settings stored at `~/.pastepaw-rust/settings.json`.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::file_sync;

const SETTINGS_FILENAME: &str = "settings.json";

/// Minimal persisted settings shared across startup and the Settings window.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tray_icon: Option<String>,
}

impl AppSettings {
    pub fn default_path() -> io::Result<PathBuf> {
        Ok(file_sync::app_data_dir()?.join(SETTINGS_FILENAME))
    }

    /// Loads `~/.pastepaw-rust/settings.json`, falling back to defaults with a warning on failure.
    pub fn load_default() -> Self {
        match Self::default_path() {
            Ok(path) => Self::load(&path),
            Err(err) => {
                tracing::warn!(error = %err, "settings path unavailable; using defaults");
                Self::default()
            }
        }
    }

    /// Loads settings from `path`, falling back to defaults with a warning if unreadable or invalid.
    pub fn load(path: &Path) -> Self {
        match file_sync::read_json::<Self>(path) {
            Ok(Some(settings)) => settings,
            Ok(None) => Self::default(),
            Err(err) => {
                tracing::warn!(
                    path = %path.display(),
                    error = %err,
                    "failed to parse settings file; using defaults"
                );
                Self::default()
            }
        }
    }

    /// Atomically persists settings to `~/.pastepaw-rust/settings.json`.
    pub fn save_default(&self) -> io::Result<()> {
        let path = Self::default_path()?;
        self.save(&path)
    }

    /// Atomically persists settings to `path` via [`file_sync::write_json_pretty`].
    pub fn save(&self, path: &Path) -> io::Result<()> {
        file_sync::write_json_pretty(path, self)
    }

    /// Loads `~/.pastepaw-rust/settings.json`, applies `update`, and atomically writes it back
    /// so independent settings callers never clobber sibling fields.
    pub fn update_default(update: impl FnOnce(&mut Self)) -> io::Result<()> {
        let path = Self::default_path()?;
        Self::update(&path, update)
    }

    /// Loads settings from `path`, applies `update`, and atomically writes the result back.
    pub fn update(path: &Path, update: impl FnOnce(&mut Self)) -> io::Result<()> {
        let mut settings = Self::load(path);
        update(&mut settings);
        settings.save(path)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use uuid::Uuid;

    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("pastepaw-settings-{}", Uuid::new_v4()));
            fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn settings_round_trip_and_missing_or_corrupt_fall_back_to_default() {
        let dir = TempDir::new();
        let path = dir.path().join("settings.json");

        assert_eq!(AppSettings::load(&path), AppSettings::default());

        let settings = AppSettings {
            language: Some("zh-CN".into()),
            theme: Some("dark".into()),
            tray_icon: Some("light".into()),
        };
        settings.save(&path).unwrap();
        assert_eq!(AppSettings::load(&path), settings);

        AppSettings::update(&path, |s| {
            s.language = Some("en".into());
        })
        .unwrap();
        assert_eq!(
            AppSettings::load(&path),
            AppSettings {
                language: Some("en".into()),
                theme: Some("dark".into()),
                tray_icon: Some("light".into()),
            }
        );

        file_sync::write_bytes(&path, b"{broken").unwrap();
        assert_eq!(AppSettings::load(&path), AppSettings::default());
    }
}

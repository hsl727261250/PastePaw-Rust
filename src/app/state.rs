use crate::domain::clip::ClipId;
use crate::domain::settings::AppSettings;

/// High-level events emitted from `app` services to the UI layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppEvent {
    ClipIngested(ClipId),
    HistoryChanged,
    SettingsChanged(AppSettings),
    WindowShown,
}

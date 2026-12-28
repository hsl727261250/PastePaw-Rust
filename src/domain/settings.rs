use crate::domain::ai::AiSettings;

/// Key chord injected after hiding the panel during auto-paste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PasteMethod {
    #[default]
    ShiftInsert,
    CtrlV,
}

/// Phase 1 minimal application settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSettings {
    pub hotkey: String,
    pub paste_method: PasteMethod,
    pub max_items: usize,
    pub ai: AiSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            hotkey: "Ctrl+Shift+V".to_string(),
            paste_method: PasteMethod::ShiftInsert,
            max_items: 1000,
            ai: AiSettings::default(),
        }
    }
}

//! System tray icon and context menu domain.
//!
//! Interaction is intentionally consistent across Windows 11 26H2+ and
//! Ubuntu 26.04+ GNOME Wayland:
//! - Left single-click / Right single-click: open the context menu.
//! - Left double-click: open or focus the Settings window.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;

use async_channel::Receiver;

use crate::ui::shared::icons;

pub const APP_TOOLTIP: &str = "PastePaw";
pub const VERSION_LABEL: &str = concat!("PastePaw v", env!("CARGO_PKG_VERSION"));

pub(super) fn menu_label_history() -> &'static str {
    crate::ui::i18n::strings().tray_history_panel.as_ref()
}

pub(super) fn menu_label_save_history() -> &'static str {
    crate::ui::i18n::strings().tray_save_history.as_ref()
}

pub(super) fn menu_label_settings() -> &'static str {
    crate::ui::i18n::strings().tray_settings.as_ref()
}

pub(super) fn menu_label_quit() -> &'static str {
    crate::ui::i18n::strings().tray_quit.as_ref()
}

pub const MENU_ID_VERSION: i32 = 1;
pub const MENU_ID_HISTORY: i32 = 2;
pub const MENU_ID_SAVE_HISTORY: i32 = 7;
pub const MENU_ID_SETTINGS: i32 = 3;
pub const MENU_ID_SEPARATOR: i32 = 5;
pub const MENU_ID_QUIT: i32 = 6;

/// Events emitted by the platform system tray icon/menu back to GPUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    ToggleHistory,
    SaveHistory,
    OpenSettings,
    Quit,
}

/// Choose the tray icon PNG matching the system panel/taskbar appearance.
/// Falls back to the white paw icon (`tray_white.png`) when appearance is dark or unknown.
pub(super) fn tray_icon_png(is_dark_panel: bool) -> &'static [u8] {
    if is_dark_panel {
        icons::TRAY_ICON_DARK_PNG
    } else {
        icons::TRAY_ICON_LIGHT_PNG
    }
}

/// Map a clickable menu item ID to its corresponding `TrayEvent`.
pub(super) fn event_for_menu_id(id: i32) -> Option<TrayEvent> {
    match id {
        MENU_ID_HISTORY => Some(TrayEvent::ToggleHistory),
        MENU_ID_SAVE_HISTORY => Some(TrayEvent::SaveHistory),
        MENU_ID_SETTINGS => Some(TrayEvent::OpenSettings),
        MENU_ID_QUIT => Some(TrayEvent::Quit),
        _ => None,
    }
}

/// Control handle for refreshing the platform tray menu after runtime updates (e.g. locale changes).
#[derive(Clone)]
pub struct TrayHandle {
    #[cfg(target_os = "linux")]
    inner: linux::Handle,
    #[cfg(target_os = "windows")]
    inner: windows::Handle,
}

impl TrayHandle {
    /// Notify the host desktop that menu labels may have changed.
    pub fn refresh_menu(&self) {
        #[cfg(target_os = "linux")]
        self.inner.refresh_menu();

        #[cfg(target_os = "windows")]
        self.inner.refresh_menu();
    }
}

/// Start the platform system tray on a dedicated background thread and return its event stream and handle.
pub fn spawn() -> (Receiver<TrayEvent>, TrayHandle) {
    let (tx, rx) = async_channel::unbounded();

    #[cfg(target_os = "linux")]
    let handle = TrayHandle {
        inner: linux::start(tx),
    };

    #[cfg(target_os = "windows")]
    let handle = TrayHandle {
        inner: windows::start(tx),
    };

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");

    (rx, handle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_map_to_expected_events() {
        assert_eq!(event_for_menu_id(MENU_ID_VERSION), None);
        assert_eq!(event_for_menu_id(MENU_ID_SEPARATOR), None);
        assert_eq!(
            event_for_menu_id(MENU_ID_HISTORY),
            Some(TrayEvent::ToggleHistory)
        );
        assert_eq!(
            event_for_menu_id(MENU_ID_SAVE_HISTORY),
            Some(TrayEvent::SaveHistory)
        );
        assert_eq!(
            event_for_menu_id(MENU_ID_SETTINGS),
            Some(TrayEvent::OpenSettings)
        );
        assert_eq!(event_for_menu_id(MENU_ID_QUIT), Some(TrayEvent::Quit));
    }

    #[test]
    fn dark_panel_uses_white_tray_icon() {
        assert_eq!(tray_icon_png(true), icons::TRAY_ICON_DARK_PNG);
        assert_eq!(tray_icon_png(false), icons::TRAY_ICON_LIGHT_PNG);
    }
}

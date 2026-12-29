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
pub const MENU_LABEL_HISTORY: &str = "History Panel";
pub const MENU_LABEL_SAVE_HISTORY: &str = "Save History";
pub const MENU_LABEL_SETTINGS: &str = "Settings";
pub const MENU_LABEL_REPAIR_HOTKEY: &str = "Repair Hotkey";
pub const MENU_LABEL_QUIT: &str = "Quit";

pub const MENU_ID_VERSION: i32 = 1;
pub const MENU_ID_HISTORY: i32 = 2;
pub const MENU_ID_SAVE_HISTORY: i32 = 7;
pub const MENU_ID_SETTINGS: i32 = 3;
pub const MENU_ID_REPAIR_HOTKEY: i32 = 4;
pub const MENU_ID_SEPARATOR: i32 = 5;
pub const MENU_ID_QUIT: i32 = 6;

/// Events emitted by the platform system tray icon/menu back to GPUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    ToggleHistory,
    SaveHistory,
    OpenSettings,
    RepairHotkey,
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
        MENU_ID_REPAIR_HOTKEY => Some(TrayEvent::RepairHotkey),
        MENU_ID_QUIT => Some(TrayEvent::Quit),
        _ => None,
    }
}

/// Start the platform system tray on a dedicated background thread and return its event stream.
pub fn spawn() -> Receiver<TrayEvent> {
    let (tx, rx) = async_channel::unbounded();

    #[cfg(target_os = "linux")]
    linux::start(tx);

    #[cfg(target_os = "windows")]
    windows::start(tx);

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");

    rx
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
        assert_eq!(
            event_for_menu_id(MENU_ID_REPAIR_HOTKEY),
            Some(TrayEvent::RepairHotkey)
        );
        assert_eq!(event_for_menu_id(MENU_ID_QUIT), Some(TrayEvent::Quit));
    }

    #[test]
    fn dark_panel_uses_white_tray_icon() {
        assert_eq!(tray_icon_png(true), icons::TRAY_ICON_DARK_PNG);
        assert_eq!(tray_icon_png(false), icons::TRAY_ICON_LIGHT_PNG);
    }
}

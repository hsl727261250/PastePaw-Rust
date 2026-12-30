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
use crate::ui::shared::theme::{ResolvedTheme, ThemeMode, TrayIconMode};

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

/// Resolve whether the tray icon should render the white paw (`tray_white.png`).
/// `FollowTheme` tracks the app's resolved appearance theme (matching GPUI's `WindowAppearance`).
pub(super) fn should_use_light_icon(
    theme_mode: ThemeMode,
    tray_icon_mode: TrayIconMode,
    system_is_dark: bool,
) -> bool {
    let resolved = match theme_mode {
        ThemeMode::Light => ResolvedTheme::Light,
        ThemeMode::Dark => ResolvedTheme::Dark,
        ThemeMode::System => {
            if system_is_dark {
                ResolvedTheme::Dark
            } else {
                ResolvedTheme::Light
            }
        }
    };
    tray_icon_mode.use_light_icon(resolved)
}

/// Choose the tray icon PNG (`tray_white.png` when `use_light_icon` is `true`, else `tray.png`).
pub(super) fn tray_icon_png(use_light_icon: bool) -> &'static [u8] {
    if use_light_icon {
        icons::TRAY_ICON_WHITE_PAW_PNG
    } else {
        icons::TRAY_ICON_DARK_PAW_PNG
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

/// Control handle for refreshing the platform tray menu and icon after runtime updates.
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

    /// Update the active theme and tray icon preferences and refresh the icon if it changed.
    pub fn set_appearance(&self, theme_mode: ThemeMode, tray_icon_mode: TrayIconMode) {
        #[cfg(target_os = "linux")]
        self.inner.set_appearance(theme_mode, tray_icon_mode);

        #[cfg(target_os = "windows")]
        self.inner.set_appearance(theme_mode, tray_icon_mode);
    }
}

/// Start the platform system tray on a dedicated background thread and return its event stream and handle.
pub fn spawn(theme_mode: ThemeMode, tray_icon_mode: TrayIconMode) -> (Receiver<TrayEvent>, TrayHandle) {
    let (tx, rx) = async_channel::unbounded();

    #[cfg(target_os = "linux")]
    let handle = TrayHandle {
        inner: linux::start(tx, theme_mode, tray_icon_mode),
    };

    #[cfg(target_os = "windows")]
    let handle = TrayHandle {
        inner: windows::start(tx, theme_mode, tray_icon_mode),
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
    fn tray_icon_selection_respects_mode_and_resolved_theme() {
        assert_eq!(tray_icon_png(true), icons::TRAY_ICON_WHITE_PAW_PNG);
        assert_eq!(tray_icon_png(false), icons::TRAY_ICON_DARK_PAW_PNG);

        assert!(should_use_light_icon(ThemeMode::Light, TrayIconMode::Light, false));
        assert!(!should_use_light_icon(ThemeMode::Dark, TrayIconMode::Dark, true));
        assert!(should_use_light_icon(
            ThemeMode::Light,
            TrayIconMode::FollowTheme,
            true
        ));
        assert!(!should_use_light_icon(
            ThemeMode::Dark,
            TrayIconMode::FollowTheme,
            false
        ));
        assert!(should_use_light_icon(
            ThemeMode::System,
            TrayIconMode::FollowTheme,
            false
        ));
        assert!(!should_use_light_icon(
            ThemeMode::System,
            TrayIconMode::FollowTheme,
            true
        ));
    }
}

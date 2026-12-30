//! Cross-platform GPUI window-shell seam for the two supported targets:
//! - Ubuntu 26.04+ (GNOME Wayland)
//! - Windows 11 26H2+
//!
//! Each platform owns its fixed window options and outer frame wrapping directly;
//! no policy/config struct is exposed to callers or users.
//!
//! Both `linux` and `windows` submodules stay unconditionally compiled while they
//! only depend on portable GPUI types, preventing silent bit-rot across hosts.
//! Linux-only D-Bus IPC for the GNOME Shell helper lives in `linux_shell.rs`.
//! Windows-only display lookup lives in `windows_shell.rs`.

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod linux;
#[cfg(target_os = "linux")]
mod linux_shell;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
mod windows;
#[cfg(target_os = "windows")]
mod windows_shell;

use std::sync::Arc;

use gpui::{App, Div, Image, Window, WindowOptions};

use crate::ui::shared::theme::ThemeTokens;

/// Shared application/window identifier for the bottom history panel (matched by the GNOME extension).
pub const APP_ID: &str = "pastepaw-rust";

/// Distinct identifier for the Settings window so the GNOME bottom-dock extension does not hijack it.
pub const SETTINGS_APP_ID: &str = "pastepaw-rust-settings";

/// Distinct identifier for startup notice dialogs so the GNOME bottom-dock extension does not hijack them.
pub const NOTICE_APP_ID: &str = "pastepaw-rust-notice";

/// Localized display title shared by the Settings window header and native titlebar.
pub fn settings_title() -> &'static str {
    crate::ui::i18n::strings().settings_window_title.as_ref()
}

/// Register the bottom history panel dock rule with the platform shell helper (no-op on Windows).
pub fn register_panel() {
    #[cfg(target_os = "linux")]
    {
        linux_shell::register_panel();
    }

    #[cfg(target_os = "windows")]
    {}

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

/// Build the target platform's GPUI `WindowOptions` for the bottom history panel.
pub fn window_options(cx: &App) -> WindowOptions {
    #[cfg(target_os = "linux")]
    {
        let work_area = linux_shell::prepare_open();
        linux::window_options(work_area, cx)
    }

    #[cfg(target_os = "windows")]
    {
        windows_shell::capture_previous_focus();
        let display_id = windows_shell::cursor_display_id();
        windows::window_options(display_id, cx)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

/// Ask the platform shell to restore focus to the window that was active before the panel opened.
pub fn restore_focus() {
    #[cfg(target_os = "linux")]
    {
        linux_shell::restore_focus();
    }

    #[cfg(target_os = "windows")]
    {
        windows_shell::restore_focus();
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

/// Build GPUI `WindowOptions` for the standalone centered Settings window.
pub fn settings_window_options(cx: &App) -> WindowOptions {
    #[cfg(target_os = "linux")]
    {
        linux::settings_window_options(cx)
    }

    #[cfg(target_os = "windows")]
    {
        windows::settings_window_options(cx)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

/// Build GPUI `WindowOptions` for a standalone centered startup notice dialog.
pub fn notice_window_options(title: &'static str, cx: &App) -> WindowOptions {
    #[cfg(target_os = "linux")]
    {
        linux::notice_window_options(title, cx)
    }

    #[cfg(target_os = "windows")]
    {
        windows::notice_window_options(title, cx)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

/// Wrap the platform-agnostic root panel with the target platform's window frame.
pub fn frame_panel(panel: Div, theme: ThemeTokens) -> Div {
    #[cfg(target_os = "linux")]
    {
        linux::frame_panel(panel, theme)
    }

    #[cfg(target_os = "windows")]
    {
        windows::frame_panel(panel, theme)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

/// Wrap the platform-agnostic Settings view with target-specific window chrome.
pub fn frame_settings(
    content: Div,
    app_icon: Arc<Image>,
    theme: ThemeTokens,
    window: &Window,
) -> Div {
    #[cfg(target_os = "linux")]
    {
        linux::frame_settings(content, app_icon, theme, window)
    }

    #[cfg(target_os = "windows")]
    {
        windows::frame_settings(content, app_icon, theme, window)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

/// Wrap a standalone startup notice dialog with target-specific window chrome.
pub fn frame_notice(
    title: &'static str,
    content: Div,
    app_icon: Arc<Image>,
    theme: ThemeTokens,
) -> Div {
    #[cfg(target_os = "linux")]
    {
        linux::frame_notice(title, content, app_icon, theme)
    }

    #[cfg(target_os = "windows")]
    {
        windows::frame_notice(title, content, app_icon, theme)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

#[cfg(test)]
mod tests {
    use gpui::{Bounds, point, px, size};

    use super::*;

    #[test]
    fn linux_bottom_dock_bounds_anchors_to_display_bottom() {
        let display = Bounds::new(point(px(100.0), px(40.0)), size(px(1920.0), px(1040.0)));
        let docked = linux::bottom_dock_bounds(display);
        assert_eq!(docked.origin.x, px(100.0));
        assert_eq!(docked.origin.y, px(798.0));
        assert_eq!(docked.size.width, px(1920.0));
        assert_eq!(docked.size.height, px(282.0));
    }

    #[test]
    fn windows_bottom_dock_bounds_anchors_to_work_area_bottom() {
        let work_area = Bounds::new(point(px(0.0), px(0.0)), size(px(1920.0), px(1032.0)));
        let docked = windows::bottom_dock_bounds(work_area);
        assert_eq!(docked.origin.x, px(0.0));
        assert_eq!(docked.origin.y, px(750.0));
        assert_eq!(docked.size.width, px(1920.0));
        assert_eq!(docked.size.height, px(282.0));
    }
}

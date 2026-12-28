//! Cross-platform GPUI window-shell seam for the two supported targets:
//! - Ubuntu 26.04+ (GNOME Wayland)
//! - Windows 11 26H2+
//!
//! Each platform owns its fixed window options and outer frame wrapping directly;
//! no policy/config struct is exposed to callers or users.
//!
//! Both `linux` and `windows` submodules stay unconditionally compiled while they
//! only depend on portable GPUI types, preventing silent bit-rot across hosts.

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod linux;
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
mod windows;

use gpui::{App, Div, WindowOptions};

use crate::ui::theme::ThemeTokens;

/// Shared application/window identifier used by Linux (`app_id` / GNOME extension) and Windows.
pub const APP_ID: &str = "pastepaw-rs";

/// Build the target platform's GPUI `WindowOptions`.
pub fn window_options(cx: &App) -> WindowOptions {
    #[cfg(target_os = "linux")]
    {
        linux::window_options(cx)
    }

    #[cfg(target_os = "windows")]
    {
        windows::window_options(cx)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rs only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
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
    compile_error!("pastepaw-rs only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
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
}

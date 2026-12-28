use std::sync::Arc;

use gpui::{
    App, Bounds, Div, Image, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowOptions, div, prelude::*, px, size,
};

use super::{APP_ID, SETTINGS_APP_ID, SETTINGS_TITLE};
use crate::ui::shared::layout;
use crate::ui::shared::theme::ThemeTokens;

const DEFAULT_WINDOW_WIDTH: f32 = 1100.0;

pub(super) fn window_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(
        None,
        size(px(DEFAULT_WINDOW_WIDTH), px(layout::PANEL_HEIGHT)),
        cx,
    );

    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_ID.into()),
            ..Default::default()
        }),
        window_background: WindowBackgroundAppearance::Opaque,
        app_id: Some(APP_ID.into()),
        ..Default::default()
    }
}

pub(super) fn settings_window_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(
        None,
        size(px(layout::SETTINGS_WIDTH), px(layout::SETTINGS_HEIGHT)),
        cx,
    );

    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(SETTINGS_TITLE.into()),
            ..Default::default()
        }),
        window_background: WindowBackgroundAppearance::Opaque,
        is_resizable: false,
        app_id: Some(SETTINGS_APP_ID.into()),
        ..Default::default()
    }
}

/// Windows 11 26H2+ panel rendered flush inside the native OS window frame.
pub(super) fn frame_panel(panel: Div, theme: ThemeTokens) -> Div {
    div().size_full().bg(theme.background).child(panel)
}

/// Windows 11 26H2+ already renders a native titlebar with the executable's icon and close button.
pub(super) fn frame_settings(content: Div, _app_icon: Arc<Image>, _theme: ThemeTokens) -> Div {
    content
}

use std::sync::Arc;

use gpui::{
    App, Bounds, DisplayId, Div, Image, Pixels, TitlebarOptions, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, point, prelude::*,
    px, size,
};

use super::{APP_ID, NOTICE_APP_ID, SETTINGS_APP_ID, settings_title};
use crate::ui::shared::layout;
use crate::ui::shared::theme::ThemeTokens;

const FALLBACK_WINDOW_WIDTH: f32 = 1280.0;

pub(super) fn bottom_dock_bounds(work_area: Bounds<Pixels>) -> Bounds<Pixels> {
    let height = px(layout::PANEL_HEIGHT);
    Bounds::new(
        point(work_area.origin.x, work_area.bottom() - height),
        size(work_area.size.width, height),
    )
}

pub(super) fn window_options(display_id: Option<DisplayId>, cx: &App) -> WindowOptions {
    let display = display_id
        .and_then(|id| cx.displays().into_iter().find(|d| d.id() == id))
        .or_else(|| cx.primary_display());
    let (bounds, target_display_id) = if let Some(display) = display {
        (
            bottom_dock_bounds(display.visible_bounds()),
            Some(display.id()),
        )
    } else {
        (
            Bounds::centered(
                None,
                size(px(FALLBACK_WINDOW_WIDTH), px(layout::PANEL_HEIGHT)),
                cx,
            ),
            None,
        )
    };

    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        display_id: target_display_id,
        window_background: WindowBackgroundAppearance::Opaque,
        kind: WindowKind::PopUp,
        is_resizable: false,
        app_id: Some(APP_ID.into()),
        ..Default::default()
    }
}

fn centered_window_options(
    app_id: &'static str,
    title: &str,
    width: f32,
    height: f32,
    min_size: Option<(f32, f32)>,
    cx: &App,
) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);

    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.to_owned().into()),
            ..Default::default()
        }),
        window_background: WindowBackgroundAppearance::Opaque,
        is_resizable: min_size.is_some(),
        window_min_size: min_size.map(|(w, h)| size(px(w), px(h))),
        app_id: Some(app_id.into()),
        ..Default::default()
    }
}

pub(super) fn settings_window_options(cx: &App) -> WindowOptions {
    centered_window_options(
        SETTINGS_APP_ID,
        settings_title(),
        layout::SETTINGS_WIDTH,
        layout::SETTINGS_HEIGHT,
        Some((layout::SETTINGS_MIN_WIDTH, layout::SETTINGS_MIN_HEIGHT)),
        cx,
    )
}

pub(super) fn notice_window_options(title: &'static str, cx: &App) -> WindowOptions {
    centered_window_options(
        NOTICE_APP_ID,
        title,
        layout::NOTICE_WIDTH,
        layout::NOTICE_HEIGHT,
        None,
        cx,
    )
}

/// Windows 11 26H2+ borderless bottom-docked panel flush against the current screen work area.
pub(super) fn frame_panel(panel: Div, theme: ThemeTokens) -> Div {
    div()
        .size_full()
        .bg(theme.background)
        .border_t_1()
        .border_color(theme.panel_border)
        .child(panel)
}

/// Windows 11 26H2+ already renders a native titlebar with the executable's icon and window controls.
pub(super) fn frame_settings(
    content: Div,
    _app_icon: Arc<Image>,
    _theme: ThemeTokens,
    _window: &Window,
) -> Div {
    content
}

/// Windows 11 26H2+ already renders a native titlebar for standalone notice dialogs.
pub(super) fn frame_notice(
    _title: &'static str,
    content: Div,
    _app_icon: Arc<Image>,
    _theme: ThemeTokens,
) -> Div {
    content
}

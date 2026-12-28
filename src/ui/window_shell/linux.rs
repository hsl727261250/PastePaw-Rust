use gpui::{
    App, Bounds, BoxShadow, Div, Pixels, TitlebarOptions, WindowBackgroundAppearance,
    WindowBounds, WindowDecorations, WindowOptions, div, point, prelude::*, px, size,
    transparent_black,
};

use super::{APP_ID, SETTINGS_APP_ID};
use crate::ui::shared::layout;
use crate::ui::shared::theme::ThemeTokens;

const FALLBACK_WINDOW_WIDTH: f32 = 1280.0;
const MIN_WINDOW_WIDTH: f32 = 320.0;

pub(super) fn bottom_dock_bounds(display_bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let height = px(layout::WINDOW_HEIGHT);
    Bounds::new(
        point(display_bounds.origin.x, display_bounds.bottom() - height),
        size(display_bounds.size.width, height),
    )
}

pub(super) fn window_options(cx: &App) -> WindowOptions {
    let bounds = if let Some(display) = cx.primary_display() {
        bottom_dock_bounds(display.bounds())
    } else {
        Bounds::centered(
            None,
            size(px(FALLBACK_WINDOW_WIDTH), px(layout::WINDOW_HEIGHT)),
            cx,
        )
    };

    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        is_resizable: true,
        window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(layout::WINDOW_HEIGHT))),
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
            title: Some("PastePaw Settings".into()),
            ..Default::default()
        }),
        window_background: WindowBackgroundAppearance::Opaque,
        is_resizable: false,
        app_id: Some(SETTINGS_APP_ID.into()),
        ..Default::default()
    }
}

/// Ubuntu 26.04+ GNOME Wayland floating transparent panel with rounded corners and shadow margin.
pub(super) fn frame_panel(panel: Div, theme: ThemeTokens) -> Div {
    let framed = panel
        .rounded(px(layout::PANEL_RADIUS))
        .border_1()
        .border_color(theme.panel_border)
        .shadow(vec![
            BoxShadow::new(px(0.0), px(4.0), theme.shadow_soft.into()).blur_radius(px(12.0)),
        ]);

    div()
        .size_full()
        .p(px(layout::WINDOW_MARGIN))
        .bg(transparent_black())
        .child(framed)
}

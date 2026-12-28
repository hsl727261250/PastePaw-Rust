use gpui::{
    App, Bounds, Div, Hsla, Pixels, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowOptions, div, point, prelude::*, px, size, svg,
};

use super::{APP_ID, SETTINGS_APP_ID};
use crate::ui::shared::icons;
use crate::ui::shared::layout;
use crate::ui::shared::theme::ThemeTokens;

const FALLBACK_WINDOW_WIDTH: f32 = 1280.0;
const MIN_WINDOW_WIDTH: f32 = 320.0;

pub(super) fn bottom_dock_bounds(display_bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let height = px(layout::PANEL_HEIGHT);
    Bounds::new(
        point(display_bounds.origin.x, display_bounds.bottom() - height),
        size(display_bounds.size.width, height),
    )
}

pub(super) fn window_options(work_area: Option<Bounds<Pixels>>, cx: &App) -> WindowOptions {
    let bounds = if let Some(area) = work_area {
        bottom_dock_bounds(area)
    } else if let Some(display) = cx.primary_display() {
        bottom_dock_bounds(display.bounds())
    } else {
        Bounds::centered(
            None,
            size(px(FALLBACK_WINDOW_WIDTH), px(layout::PANEL_HEIGHT)),
            cx,
        )
    };

    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Opaque,
        is_resizable: true,
        window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(layout::PANEL_HEIGHT))),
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

/// Ubuntu 26.04+ GNOME Wayland bottom-docked opaque panel flush against screen edges.
pub(super) fn frame_panel(panel: Div, theme: ThemeTokens) -> Div {
    panel.border_t_1().border_color(theme.panel_border)
}

/// Ubuntu 26.04+ GNOME Wayland lacks server-side decorations, so add an in-window close button.
pub(super) fn frame_settings(content: Div, theme: ThemeTokens) -> Div {
    let hover_bg: Hsla = theme.border.into();
    let active_bg: Hsla = theme.text_muted.into();
    let close_button = div()
        .id("settings-close-btn")
        .absolute()
        .top(px(12.0))
        .right(px(12.0))
        .flex()
        .items_center()
        .justify_center()
        .w(px(30.0))
        .h(px(30.0))
        .rounded_md()
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .active(move |style| style.bg(active_bg.opacity(0.22)))
        .on_click(|_, window, _| window.remove_window())
        .child(
            svg()
                .data(icons::CLOSE)
                .size(px(16.0))
                .text_color(theme.text_muted),
        );

    div()
        .relative()
        .size_full()
        .child(content)
        .child(close_button)
}

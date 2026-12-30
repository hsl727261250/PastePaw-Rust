use std::sync::Arc;

use gpui::{
    App, Bounds, CursorStyle, Div, FontWeight, Hsla, Image, MouseButton, ObjectFit, Pixels,
    ResizeEdge, TitlebarOptions, Window, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowOptions, div, img, point, prelude::*, px, size, svg,
};

use super::{APP_ID, NOTICE_APP_ID, SETTINGS_APP_ID, settings_title};
use crate::ui::shared::icons;
use crate::ui::shared::layout;
use crate::ui::shared::theme::ThemeTokens;

const FALLBACK_WINDOW_WIDTH: f32 = 1280.0;
const MIN_WINDOW_WIDTH: f32 = 320.0;
const RESIZE_EDGE_PX: f32 = 5.0;
const RESIZE_CORNER_PX: f32 = 12.0;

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
        window_decorations: Some(WindowDecorations::Client),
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

/// Ubuntu 26.04+ GNOME Wayland bottom-docked opaque panel flush against screen edges.
pub(super) fn frame_panel(panel: Div, theme: ThemeTokens) -> Div {
    panel.border_t_1().border_color(theme.panel_border)
}

fn window_control_button(
    id: &'static str,
    icon_data: &'static [u8],
    icon_size: f32,
    theme: ThemeTokens,
    on_click: impl Fn(&mut Window) + 'static,
) -> impl IntoElement {
    let hover_bg: Hsla = theme.border.into();
    let active_bg: Hsla = theme.text_muted.into();
    div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w(px(28.0))
        .h(px(28.0))
        .rounded_md()
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .active(move |style| style.bg(active_bg.opacity(0.22)))
        .on_click(move |_, window, _| on_click(window))
        .child(
            svg()
                .data(icon_data)
                .size(px(icon_size))
                .text_color(theme.text_muted),
        )
}

fn resize_handle(edge: ResizeEdge, cursor: CursorStyle) -> Div {
    div()
        .absolute()
        .occlude()
        .cursor(cursor)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            window.start_window_resize(edge);
        })
}

fn add_resize_handles(root: Div) -> Div {
    let edge = px(RESIZE_EDGE_PX);
    let corner = px(RESIZE_CORNER_PX);
    let stem = px(RESIZE_CORNER_PX - RESIZE_EDGE_PX);

    root.child(
        resize_handle(ResizeEdge::Top, CursorStyle::ResizeUpDown)
            .top_0()
            .left(corner)
            .right(corner)
            .h(edge),
    )
    .child(
        resize_handle(ResizeEdge::Bottom, CursorStyle::ResizeUpDown)
            .bottom_0()
            .left(corner)
            .right(corner)
            .h(edge),
    )
    .child(
        resize_handle(ResizeEdge::Left, CursorStyle::ResizeLeftRight)
            .left_0()
            .top(corner)
            .bottom(corner)
            .w(edge),
    )
    .child(
        resize_handle(ResizeEdge::Right, CursorStyle::ResizeLeftRight)
            .right_0()
            .top(corner)
            .bottom(corner)
            .w(edge),
    )
    // L-shaped corners avoid dead pixels on the perimeter without overlapping the close button or interior controls.
    .child(
        resize_handle(ResizeEdge::TopLeft, CursorStyle::ResizeUpLeftDownRight)
            .top_0()
            .left_0()
            .w(corner)
            .h(edge),
    )
    .child(
        resize_handle(ResizeEdge::TopLeft, CursorStyle::ResizeUpLeftDownRight)
            .top(edge)
            .left_0()
            .w(edge)
            .h(stem),
    )
    .child(
        resize_handle(ResizeEdge::TopRight, CursorStyle::ResizeUpRightDownLeft)
            .top_0()
            .right_0()
            .w(corner)
            .h(edge),
    )
    .child(
        resize_handle(ResizeEdge::TopRight, CursorStyle::ResizeUpRightDownLeft)
            .top(edge)
            .right_0()
            .w(edge)
            .h(stem),
    )
    .child(
        resize_handle(ResizeEdge::BottomLeft, CursorStyle::ResizeUpRightDownLeft)
            .bottom_0()
            .left_0()
            .w(corner)
            .h(edge),
    )
    .child(
        resize_handle(ResizeEdge::BottomLeft, CursorStyle::ResizeUpRightDownLeft)
            .bottom(edge)
            .left_0()
            .w(edge)
            .h(stem),
    )
    .child(
        resize_handle(ResizeEdge::BottomRight, CursorStyle::ResizeUpLeftDownRight)
            .bottom_0()
            .right_0()
            .w(corner)
            .h(edge),
    )
    .child(
        resize_handle(ResizeEdge::BottomRight, CursorStyle::ResizeUpLeftDownRight)
            .bottom(edge)
            .right_0()
            .w(edge)
            .h(stem),
    )
}

/// Ubuntu 26.04+ GNOME Wayland lacks server-side decorations, so add a client-side
/// header bar with window controls, titlebar interactions, and edge resize handles.
fn frame_titled_window(
    title: &str,
    id_prefix: &'static str,
    content: Div,
    app_icon: Arc<Image>,
    theme: ThemeTokens,
    resizable_window: Option<&Window>,
) -> Div {
    let window_controls = resizable_window.map(Window::window_controls);
    let is_maximized = resizable_window.is_some_and(Window::is_maximized);
    let can_minimize = window_controls.is_some_and(|c| c.minimize);
    let can_maximize = window_controls.is_some_and(|c| c.maximize);
    let can_open_menu = window_controls.is_some_and(|c| c.window_menu);

    let drag_id = match id_prefix {
        "settings" => "settings-titlebar-drag",
        _ => "notice-titlebar-drag",
    };
    let minimize_id = "settings-minimize-btn";
    let maximize_id = "settings-maximize-btn";
    let close_id = match id_prefix {
        "settings" => "settings-close-btn",
        _ => "notice-close-btn",
    };

    let mut controls = div().flex().flex_shrink_0().items_center().gap(px(2.0));
    if can_minimize {
        controls = controls.child(window_control_button(
            minimize_id,
            icons::WINDOW_MINIMIZE,
            15.0,
            theme,
            |window| window.minimize_window(),
        ));
    }
    if can_maximize {
        let icon = if is_maximized {
            icons::WINDOW_RESTORE
        } else {
            icons::WINDOW_MAXIMIZE
        };
        controls = controls.child(window_control_button(
            maximize_id,
            icon,
            14.0,
            theme,
            |window| window.zoom_window(),
        ));
    }
    controls = controls.child(window_control_button(
        close_id,
        icons::CLOSE,
        15.0,
        theme,
        Window::remove_window,
    ));

    let mut title_drag_area = div()
        .id(drag_id)
        .flex()
        .flex_1()
        .h_full()
        .items_center()
        .gap(px(8.0))
        .on_mouse_down(MouseButton::Left, move |event, window, _| {
            if can_maximize && event.click_count == 2 {
                window.zoom_window();
            } else {
                window.start_window_move();
            }
        })
        .child(
            img(app_icon)
                .w(px(18.0))
                .h(px(18.0))
                .rounded(px(4.0))
                .object_fit(ObjectFit::Contain),
        )
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text_primary)
                .child(title.to_owned()),
        );

    if can_open_menu {
        title_drag_area =
            title_drag_area.on_mouse_down(MouseButton::Right, |event, window, _| {
                window.show_window_menu(event.position);
            });
    }

    let header = div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .h(px(40.0))
        .pl(px(12.0))
        .pr(px(6.0))
        .bg(theme.surface)
        .border_b_1()
        .border_color(theme.border)
        .child(title_drag_area)
        .child(controls);

    let mut shell = div()
        .flex()
        .flex_col()
        .size_full()
        .overflow_hidden()
        .bg(theme.background);
    if resizable_window.is_some() && !is_maximized {
        shell = shell.border_1().border_color(theme.border);
    }
    shell = shell
        .child(header)
        .child(div().flex_1().w_full().overflow_hidden().child(content));

    let root = div().relative().size_full().overflow_hidden().child(shell);
    if resizable_window.is_some() && !is_maximized {
        add_resize_handles(root)
    } else {
        root
    }
}

pub(super) fn frame_settings(
    content: Div,
    app_icon: Arc<Image>,
    theme: ThemeTokens,
    window: &Window,
) -> Div {
    frame_titled_window(settings_title(), "settings", content, app_icon, theme, Some(window))
}

pub(super) fn frame_notice(
    title: &'static str,
    content: Div,
    app_icon: Arc<Image>,
    theme: ThemeTokens,
) -> Div {
    frame_titled_window(title, "notice", content, app_icon, theme, None)
}

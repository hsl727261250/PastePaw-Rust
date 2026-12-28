use std::sync::Arc;

use gpui::{
    Anchor, AnyElement, App, Bounds, BoxShadow, Hsla, MouseButton, Pixels, Point, Size,
    anchored, deferred, div, point, prelude::*, px, size,
};

use crate::ui::history::demo::{ClipId, ClipKind};
use crate::ui::shared::theme::ThemeTokens;

pub const MENU_WIDTH: f32 = 152.0;
pub const SUBMENU_WIDTH: f32 = 128.0;
pub const MENU_ITEM_HEIGHT: f32 = 30.0;
pub const MENU_PADDING: f32 = 4.0;
pub const MENU_BORDER: f32 = 1.0;
pub const WINDOW_MARGIN: f32 = 8.0;

const MAIN_ITEM_COUNT: usize = 5;
const SUBMENU_ITEM_COUNT: usize = 3;
const AI_ANALYZE_INDEX: usize = 3;

pub const MAIN_MENU_HEIGHT: f32 =
    MENU_PADDING * 2.0 + MENU_BORDER * 2.0 + MAIN_ITEM_COUNT as f32 * MENU_ITEM_HEIGHT;
pub const SUBMENU_HEIGHT: f32 =
    MENU_PADDING * 2.0 + MENU_BORDER * 2.0 + SUBMENU_ITEM_COUNT as f32 * MENU_ITEM_HEIGHT;

const MENU_PRIORITY: usize = 10;

/// Preset entries under the `AI Analyze` submenu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiAnalyzePreset {
    Explain,
    Translate,
    More,
}

impl AiAnalyzePreset {
    pub const ALL: [Self; 3] = [Self::Explain, Self::Translate, Self::More];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Explain => "Explain",
            Self::Translate => "Translate",
            Self::More => "More",
        }
    }

    pub const fn prompt(self) -> &'static str {
        match self {
            Self::Explain => "Explain",
            Self::Translate => "Translate",
            Self::More => "",
        }
    }
}

/// Actions emitted by the clip card context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Copy,
    Edit,
    Pin,
    AiAnalyze(AiAnalyzePreset),
    Delete,
}

/// Open context menu state owned by `MainView`.
#[derive(Debug, Clone)]
pub struct ClipContextMenuState {
    pub clip_id: ClipId,
    pub clip_kind: ClipKind,
    pub position: Point<Pixels>,
    pub ai_submenu_open: bool,
}

impl ClipContextMenuState {
    pub fn new(clip_id: ClipId, clip_kind: ClipKind, position: Point<Pixels>) -> Self {
        Self {
            clip_id,
            clip_kind,
            position,
            ai_submenu_open: false,
        }
    }
}

/// Computed window-space coordinates for the main menu and its optional submenu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuLayout {
    pub main_bounds: Bounds<Pixels>,
    pub submenu_bounds: Bounds<Pixels>,
}

/// Compute clamped main menu and flipped/clamped submenu bounds within the panel viewport.
pub fn compute_menu_layout(cursor: Point<Pixels>, viewport: Size<Pixels>) -> MenuLayout {
    let vw = f32::from(viewport.width);
    let vh = f32::from(viewport.height);

    let max_x = (vw - WINDOW_MARGIN - MENU_WIDTH).max(WINDOW_MARGIN);
    let max_y = (vh - WINDOW_MARGIN - MAIN_MENU_HEIGHT).max(WINDOW_MARGIN);
    let origin_x = f32::from(cursor.x).clamp(WINDOW_MARGIN, max_x);
    let origin_y = f32::from(cursor.y).clamp(WINDOW_MARGIN, max_y);

    let right_space = vw - (origin_x + MENU_WIDTH) - WINDOW_MARGIN;
    let left_space = origin_x - WINDOW_MARGIN;
    let submenu_x = if right_space >= SUBMENU_WIDTH || right_space >= left_space {
        origin_x + MENU_WIDTH
    } else {
        (origin_x - SUBMENU_WIDTH).max(WINDOW_MARGIN)
    };

    let desired_submenu_y = origin_y + AI_ANALYZE_INDEX as f32 * MENU_ITEM_HEIGHT;
    let max_submenu_y = (vh - WINDOW_MARGIN - SUBMENU_HEIGHT).max(WINDOW_MARGIN);
    let submenu_y = desired_submenu_y.clamp(WINDOW_MARGIN, max_submenu_y);

    MenuLayout {
        main_bounds: Bounds::new(
            point(px(origin_x), px(origin_y)),
            size(px(MENU_WIDTH), px(MAIN_MENU_HEIGHT)),
        ),
        submenu_bounds: Bounds::new(
            point(px(submenu_x), px(submenu_y)),
            size(px(SUBMENU_WIDTH), px(SUBMENU_HEIGHT)),
        ),
    }
}

pub type MenuActionCallback = Arc<dyn Fn(MenuAction, &mut App) + 'static>;
pub type SubmenuToggleCallback = Arc<dyn Fn(bool, &mut App) + 'static>;
pub type MenuDismissCallback = Arc<dyn Fn(&mut App) + 'static>;

/// Minimal text-only floating context menu for clip cards (platform-agnostic GPUI overlay).
pub struct ClipContextMenu<'a> {
    pub state: &'a ClipContextMenuState,
    pub viewport: Size<Pixels>,
    pub on_action: MenuActionCallback,
    pub on_submenu_change: SubmenuToggleCallback,
    pub on_dismiss: MenuDismissCallback,
    pub theme: ThemeTokens,
}

struct MenuItemSpec {
    id: &'static str,
    label: &'static str,
    enabled: bool,
    danger: bool,
    has_submenu: bool,
    submenu_active: bool,
}

impl<'a> ClipContextMenu<'a> {
    fn render_item(
        &self,
        spec: MenuItemSpec,
        on_click: Option<impl Fn(&mut App) + 'static>,
        on_hover: impl Fn(bool, &mut App) + 'static,
    ) -> AnyElement {
        let hover_bg: Hsla = self.theme.surface.into();
        let text_color: Hsla = if !spec.enabled {
            self.theme.text_muted.into()
        } else if spec.danger {
            self.theme.danger.into()
        } else {
            self.theme.text_primary.into()
        };

        let mut row = div()
            .id(spec.id)
            .flex()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(MENU_ITEM_HEIGHT))
            .px(px(10.0))
            .rounded_md()
            .text_size(px(13.0))
            .whitespace_nowrap()
            .text_color(text_color)
            .child(spec.label);

        if spec.submenu_active {
            row = row.bg(hover_bg);
        }

        if spec.has_submenu {
            row = row.child(
                div()
                    .text_size(px(13.0))
                    .text_color(if spec.enabled {
                        Hsla::from(self.theme.text_muted)
                    } else {
                        Hsla::from(self.theme.text_muted).opacity(0.6)
                    })
                    .child("›"),
            );
        }

        if spec.enabled {
            row = row
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .on_hover(move |hovered, _window, cx| {
                    on_hover(*hovered, cx);
                });
            if let Some(on_click) = on_click {
                row = row.on_click(move |_event, _window, cx| {
                    on_click(cx);
                });
            }
        } else {
            row = row.cursor_default().opacity(0.55).on_hover(
                move |hovered, _window, cx| {
                    on_hover(*hovered, cx);
                },
            );
        }

        row.into_any_element()
    }

    fn menu_surface(&self, id: &'static str, width: f32) -> gpui::Stateful<gpui::Div> {
        let shadow_color: Hsla = self.theme.shadow_strong.into();
        div()
            .id(id)
            .flex()
            .flex_col()
            .w(px(width))
            .p(px(MENU_PADDING))
            .rounded_lg()
            .border_1()
            .border_color(self.theme.border)
            .bg(self.theme.card_bg)
            .shadow(vec![
                BoxShadow::new(px(0.0), px(8.0), shadow_color).blur_radius(px(20.0)),
            ])
            .cursor_default()
            .occlude()
            .on_mouse_down(MouseButton::Right, |_event, _window, cx| {
                cx.stop_propagation();
            })
    }

    pub fn render_element(self) -> AnyElement {
        let layout = compute_menu_layout(self.state.position, self.viewport);
        let text_enabled = self.state.clip_kind == ClipKind::Text;
        let submenu_open = text_enabled && self.state.ai_submenu_open;

        let close_submenu_on_hover = {
            let cb = self.on_submenu_change.clone();
            move |hovered: bool, cx: &mut App| {
                if hovered {
                    cb(false, cx);
                }
            }
        };

        let on_copy = self.on_action.clone();
        let on_edit = self.on_action.clone();
        let on_pin = self.on_action.clone();
        let on_delete = self.on_action.clone();

        let open_submenu_on_hover = self.on_submenu_change.clone();
        let toggle_submenu_on_click = self.on_submenu_change.clone();
        let was_open = submenu_open;

        let on_dismiss_left = self.on_dismiss.clone();
        let on_dismiss_right = self.on_dismiss.clone();
        let backdrop = div()
            .id("clip-context-menu-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, move |_event, _window, cx| {
                cx.stop_propagation();
                on_dismiss_left(cx);
            })
            .on_mouse_down(MouseButton::Right, move |_event, _window, cx| {
                cx.stop_propagation();
                on_dismiss_right(cx);
            });

        let main_menu = self
            .menu_surface("clip-context-menu", MENU_WIDTH)
            .child(self.render_item(
                MenuItemSpec {
                    id: "ctx-menu-copy",
                    label: "Copy",
                    enabled: true,
                    danger: false,
                    has_submenu: false,
                    submenu_active: false,
                },
                Some(move |cx: &mut App| on_copy(MenuAction::Copy, cx)),
                close_submenu_on_hover.clone(),
            ))
            .child(self.render_item(
                MenuItemSpec {
                    id: "ctx-menu-edit",
                    label: "Edit",
                    enabled: text_enabled,
                    danger: false,
                    has_submenu: false,
                    submenu_active: false,
                },
                Some(move |cx: &mut App| on_edit(MenuAction::Edit, cx)),
                close_submenu_on_hover.clone(),
            ))
            .child(self.render_item(
                MenuItemSpec {
                    id: "ctx-menu-pin",
                    label: "Pin",
                    enabled: true,
                    danger: false,
                    has_submenu: false,
                    submenu_active: false,
                },
                Some(move |cx: &mut App| on_pin(MenuAction::Pin, cx)),
                close_submenu_on_hover.clone(),
            ))
            .child(self.render_item(
                MenuItemSpec {
                    id: "ctx-menu-ai-analyze",
                    label: "AI Analyze",
                    enabled: text_enabled,
                    danger: false,
                    has_submenu: true,
                    submenu_active: submenu_open,
                },
                Some(move |cx: &mut App| toggle_submenu_on_click(!was_open, cx)),
                move |hovered, cx| {
                    if text_enabled && hovered {
                        open_submenu_on_hover(true, cx);
                    }
                },
            ))
            .child(self.render_item(
                MenuItemSpec {
                    id: "ctx-menu-delete",
                    label: "Delete",
                    enabled: true,
                    danger: true,
                    has_submenu: false,
                    submenu_active: false,
                },
                Some(move |cx: &mut App| on_delete(MenuAction::Delete, cx)),
                close_submenu_on_hover,
            ));

        let mut overlay = div().absolute().inset_0().child(backdrop).child(
            anchored()
                .anchor(Anchor::TopLeft)
                .position(layout.main_bounds.origin)
                .child(main_menu),
        );

        if submenu_open {
            let mut submenu = self.menu_surface("clip-context-submenu", SUBMENU_WIDTH);
            for (idx, preset) in AiAnalyzePreset::ALL.into_iter().enumerate() {
                let on_action = self.on_action.clone();
                let id = match idx {
                    0 => "ctx-menu-ai-explain",
                    1 => "ctx-menu-ai-translate",
                    _ => "ctx-menu-ai-more",
                };
                submenu = submenu.child(self.render_item(
                    MenuItemSpec {
                        id,
                        label: preset.label(),
                        enabled: true,
                        danger: false,
                        has_submenu: false,
                        submenu_active: false,
                    },
                    Some(move |cx: &mut App| on_action(MenuAction::AiAnalyze(preset), cx)),
                    |_hovered, _cx| {},
                ));
            }

            overlay = overlay.child(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .position(layout.submenu_bounds.origin)
                    .child(submenu),
            );
        }

        deferred(overlay)
            .with_priority(MENU_PRIORITY)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_clamps_inside_bottom_right_viewport_and_flips_submenu_left() {
        let viewport = size(px(1100.0), px(282.0));
        let layout = compute_menu_layout(point(px(1080.0), px(270.0)), viewport);

        assert!(f32::from(layout.main_bounds.right()) <= 1100.0 - WINDOW_MARGIN);
        assert!(f32::from(layout.main_bounds.bottom()) <= 282.0 - WINDOW_MARGIN);
        assert_eq!(
            f32::from(layout.submenu_bounds.right()),
            f32::from(layout.main_bounds.left())
        );
        assert!(f32::from(layout.submenu_bounds.top()) >= WINDOW_MARGIN);
        assert!(f32::from(layout.submenu_bounds.bottom()) <= 282.0 - WINDOW_MARGIN);
    }

    #[test]
    fn submenu_opens_right_when_space_allows_and_stays_flush() {
        let viewport = size(px(1100.0), px(282.0));
        let layout = compute_menu_layout(point(px(120.0), px(60.0)), viewport);

        assert_eq!(
            f32::from(layout.submenu_bounds.left()),
            f32::from(layout.main_bounds.right())
        );
        assert!(f32::from(layout.submenu_bounds.bottom()) <= 282.0 - WINDOW_MARGIN);
    }

    #[test]
    fn menu_clamps_top_left_margin() {
        let viewport = size(px(1100.0), px(282.0));
        let layout = compute_menu_layout(point(px(0.0), px(0.0)), viewport);

        assert_eq!(f32::from(layout.main_bounds.left()), WINDOW_MARGIN);
        assert_eq!(f32::from(layout.main_bounds.top()), WINDOW_MARGIN);
    }
}

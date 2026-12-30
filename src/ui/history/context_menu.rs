use std::sync::Arc;

use gpui::{
    Anchor, AnyElement, App, Bounds, BoxShadow, ElementId, Hsla, MouseButton, Pixels, Point,
    SharedString, Size, Window, anchored, deferred, div, point, prelude::*, px, size, svg,
};

use crate::core::{ClipId, ClipKind, FolderId};
use crate::ui::shared::icons;
use crate::ui::shared::theme::ThemeTokens;

pub const MENU_WIDTH: f32 = 152.0;
pub const FOLDER_MENU_WIDTH: f32 = 132.0;
pub const MOVE_SUBMENU_WIDTH: f32 = 160.0;
pub const SUBMENU_WIDTH: f32 = 128.0;
pub const MENU_ITEM_HEIGHT: f32 = 30.0;
pub const MENU_PADDING: f32 = 4.0;
pub const MENU_BORDER: f32 = 1.0;
pub const WINDOW_MARGIN: f32 = 8.0;

const MAIN_ITEM_COUNT: usize = 5;
const FOLDER_ITEM_COUNT: usize = 2;
const MOVE_TO_INDEX: usize = 2;
const AI_ANALYZE_INDEX: usize = 3;

pub const MAIN_MENU_HEIGHT: f32 =
    MENU_PADDING * 2.0 + MENU_BORDER * 2.0 + MAIN_ITEM_COUNT as f32 * MENU_ITEM_HEIGHT;
pub const FOLDER_MENU_HEIGHT: f32 =
    MENU_PADDING * 2.0 + MENU_BORDER * 2.0 + FOLDER_ITEM_COUNT as f32 * MENU_ITEM_HEIGHT;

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

    pub fn label(self) -> SharedString {
        let s = crate::ui::i18n::strings();
        match self {
            Self::Explain => s.history_menu_ai_explain.clone(),
            Self::Translate => s.history_menu_ai_translate.clone(),
            Self::More => s.history_menu_ai_more.clone(),
        }
    }

    pub fn prompt(self) -> String {
        let s = crate::ui::i18n::strings();
        match self {
            Self::Explain => s.history_menu_ai_explain.to_string(),
            Self::Translate => s.history_menu_ai_translate.to_string(),
            Self::More => String::new(),
        }
    }
}

/// Submenu entries that can open from the clip context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipSubmenu {
    MoveTo,
    AiAnalyze,
}

impl ClipSubmenu {
    const fn item_index(self) -> usize {
        match self {
            Self::MoveTo => MOVE_TO_INDEX,
            Self::AiAnalyze => AI_ANALYZE_INDEX,
        }
    }

    const fn width(self) -> f32 {
        match self {
            Self::MoveTo => MOVE_SUBMENU_WIDTH,
            Self::AiAnalyze => SUBMENU_WIDTH,
        }
    }
}

/// Actions emitted by the clip card context menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuAction {
    Copy,
    Pin,
    MoveTo(FolderId),
    AiAnalyze(AiAnalyzePreset),
    Delete,
}

/// Actions emitted by the custom folder pill context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderMenuAction {
    Rename,
    Delete,
}

/// Open clip context menu state owned by `MainView`.
#[derive(Debug, Clone)]
pub struct ClipContextMenuState {
    pub clip_id: ClipId,
    pub clip_kind: ClipKind,
    pub clip_pinned: bool,
    pub position: Point<Pixels>,
    pub open_submenu: Option<ClipSubmenu>,
}

impl ClipContextMenuState {
    pub fn new(
        clip_id: ClipId,
        clip_kind: ClipKind,
        clip_pinned: bool,
        position: Point<Pixels>,
    ) -> Self {
        Self {
            clip_id,
            clip_kind,
            clip_pinned,
            position,
            open_submenu: None,
        }
    }
}

/// Open folder pill context menu state owned by `MainView`.
#[derive(Debug, Clone)]
pub struct FolderContextMenuState {
    pub folder_id: FolderId,
    pub position: Point<Pixels>,
}

/// Computed window-space coordinates for the main menu and its optional submenu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MenuLayout {
    pub main_bounds: Bounds<Pixels>,
    pub submenu_bounds: Bounds<Pixels>,
}

fn clamped_origin(cursor: Point<Pixels>, viewport: Size<Pixels>, width: f32, height: f32) -> Point<Pixels> {
    let vw = f32::from(viewport.width);
    let vh = f32::from(viewport.height);
    let max_x = (vw - WINDOW_MARGIN - width).max(WINDOW_MARGIN);
    let max_y = (vh - WINDOW_MARGIN - height).max(WINDOW_MARGIN);
    point(
        px(f32::from(cursor.x).clamp(WINDOW_MARGIN, max_x)),
        px(f32::from(cursor.y).clamp(WINDOW_MARGIN, max_y)),
    )
}

fn submenu_chrome_height() -> f32 {
    MENU_PADDING * 2.0 + MENU_BORDER * 2.0
}

fn max_submenu_height(viewport: Size<Pixels>) -> f32 {
    (f32::from(viewport.height) - WINDOW_MARGIN * 2.0).max(submenu_chrome_height())
}

fn raw_submenu_height(item_count: usize) -> f32 {
    submenu_chrome_height() + item_count as f32 * MENU_ITEM_HEIGHT
}

/// Compute clamped main menu and flipped/clamped submenu bounds within the panel viewport.
pub fn compute_menu_layout(
    cursor: Point<Pixels>,
    viewport: Size<Pixels>,
    submenu: ClipSubmenu,
    submenu_item_count: usize,
) -> MenuLayout {
    let vw = f32::from(viewport.width);
    let vh = f32::from(viewport.height);

    let origin = clamped_origin(cursor, viewport, MENU_WIDTH, MAIN_MENU_HEIGHT);
    let origin_x = f32::from(origin.x);
    let origin_y = f32::from(origin.y);

    let submenu_width = submenu.width();
    let submenu_height = raw_submenu_height(submenu_item_count).min(max_submenu_height(viewport));

    let right_space = vw - (origin_x + MENU_WIDTH) - WINDOW_MARGIN;
    let left_space = origin_x - WINDOW_MARGIN;
    let submenu_x = if right_space >= submenu_width || right_space >= left_space {
        origin_x + MENU_WIDTH
    } else {
        (origin_x - submenu_width).max(WINDOW_MARGIN)
    };

    let desired_submenu_y = origin_y + submenu.item_index() as f32 * MENU_ITEM_HEIGHT;
    let max_submenu_y = (vh - WINDOW_MARGIN - submenu_height).max(WINDOW_MARGIN);
    let submenu_y = desired_submenu_y.clamp(WINDOW_MARGIN, max_submenu_y);

    MenuLayout {
        main_bounds: Bounds::new(origin, size(px(MENU_WIDTH), px(MAIN_MENU_HEIGHT))),
        submenu_bounds: Bounds::new(
            point(px(submenu_x), px(submenu_y)),
            size(px(submenu_width), px(submenu_height)),
        ),
    }
}

/// Mutually exclusive floating context menu state owned by `MainView`.
#[derive(Debug, Clone)]
pub enum ActiveMenu {
    Clip(ClipContextMenuState),
    Folder(FolderContextMenuState),
}

/// Events emitted by `ClipContextMenu`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipMenuEvent {
    Action(MenuAction),
    SubmenuOpen(Option<ClipSubmenu>),
    Dismiss,
}

/// Events emitted by `FolderContextMenu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderMenuEvent {
    Action(FolderMenuAction),
    Dismiss,
}

pub type ClipMenuEventCallback = Arc<dyn Fn(ClipMenuEvent, &mut Window, &mut App) + 'static>;
pub type FolderMenuEventCallback = Arc<dyn Fn(FolderMenuEvent, &mut Window, &mut App) + 'static>;

struct MenuItemSpec {
    id: ElementId,
    label: SharedString,
    enabled: bool,
    danger: bool,
    has_submenu: bool,
    submenu_active: bool,
}

fn render_menu_surface(
    id: &'static str,
    width: f32,
    theme: ThemeTokens,
) -> gpui::Stateful<gpui::Div> {
    let shadow_color: Hsla = theme.shadow_strong.into();
    div()
        .id(id)
        .flex()
        .flex_col()
        .w(px(width))
        .p(px(MENU_PADDING))
        .rounded_lg()
        .border_1()
        .border_color(theme.border)
        .bg(theme.card_bg)
        .shadow(vec![
            BoxShadow::new(px(0.0), px(8.0), shadow_color).blur_radius(px(20.0)),
        ])
        .cursor_default()
        .occlude()
        .on_mouse_down(MouseButton::Right, |_event, _window, cx| {
            cx.stop_propagation();
        })
}

fn render_menu_backdrop(
    id: &'static str,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> gpui::Stateful<gpui::Div> {
    let on_dismiss = Arc::new(on_dismiss);
    let on_dismiss_right = on_dismiss.clone();
    div()
        .id(id)
        .absolute()
        .inset_0()
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            on_dismiss(window, cx);
        })
        .on_mouse_down(MouseButton::Right, move |_event, window, cx| {
            cx.stop_propagation();
            on_dismiss_right(window, cx);
        })
}

fn render_menu_item(
    spec: MenuItemSpec,
    theme: ThemeTokens,
    on_click: Option<impl Fn(&mut Window, &mut App) + 'static>,
    on_hover: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let hover_bg: Hsla = theme.surface.into();
    let text_color: Hsla = if !spec.enabled {
        theme.text_muted.into()
    } else if spec.danger {
        theme.danger.into()
    } else {
        theme.text_primary.into()
    };

    let mut row = div()
        .id(spec.id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .w_full()
        .h(px(MENU_ITEM_HEIGHT))
        .px(px(10.0))
        .rounded_md()
        .text_size(px(13.0))
        .text_color(text_color)
        .child(
            div()
                .min_w_0()
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(spec.label),
        );

    if spec.submenu_active {
        row = row.bg(hover_bg);
    }

    if spec.has_submenu {
        row = row.child(
            svg()
                .data(icons::CHEVRON_RIGHT)
                .size(px(14.0))
                .flex_shrink_0()
                .text_color(if spec.enabled {
                    Hsla::from(theme.text_muted)
                } else {
                    Hsla::from(theme.text_muted).opacity(0.6)
                }),
        );
    }

    if spec.enabled {
        row = row
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_hover(move |hovered, window, cx| {
                on_hover(*hovered, window, cx);
            });
        if let Some(on_click) = on_click {
            row = row.on_click(move |_event, window, cx| {
                on_click(window, cx);
            });
        }
    } else {
        row = row
            .cursor_default()
            .opacity(0.55)
            .on_hover(move |hovered, window, cx| {
                on_hover(*hovered, window, cx);
            });
    }

    row.into_any_element()
}

/// Minimal text-only floating context menu for clip cards (platform-agnostic GPUI overlay).
pub struct ClipContextMenu<'a> {
    pub state: &'a ClipContextMenuState,
    pub move_folders: &'a [(FolderId, String)],
    pub viewport: Size<Pixels>,
    pub on_event: ClipMenuEventCallback,
    pub theme: ThemeTokens,
}

impl<'a> ClipContextMenu<'a> {
    pub fn render_element(self) -> AnyElement {
        let move_enabled = !self.move_folders.is_empty();
        let text_enabled = self.state.clip_kind == ClipKind::Text;
        let active_submenu = match self.state.open_submenu {
            Some(ClipSubmenu::MoveTo) if move_enabled => Some(ClipSubmenu::MoveTo),
            Some(ClipSubmenu::AiAnalyze) if text_enabled => Some(ClipSubmenu::AiAnalyze),
            _ => None,
        };
        let (layout_submenu, submenu_item_count) = match active_submenu {
            Some(ClipSubmenu::MoveTo) => (ClipSubmenu::MoveTo, self.move_folders.len()),
            Some(ClipSubmenu::AiAnalyze) => (ClipSubmenu::AiAnalyze, AiAnalyzePreset::ALL.len()),
            None => (ClipSubmenu::AiAnalyze, AiAnalyzePreset::ALL.len()),
        };
        let layout = compute_menu_layout(
            self.state.position,
            self.viewport,
            layout_submenu,
            submenu_item_count,
        );

        let close_submenu_on_hover = {
            let cb = self.on_event.clone();
            move |hovered: bool, window: &mut Window, cx: &mut App| {
                if hovered {
                    cb(ClipMenuEvent::SubmenuOpen(None), window, cx);
                }
            }
        };

        let on_copy = self.on_event.clone();
        let on_pin = self.on_event.clone();
        let on_delete = self.on_event.clone();

        let move_open = active_submenu == Some(ClipSubmenu::MoveTo);
        let open_move_on_hover = self.on_event.clone();
        let toggle_move_on_click = self.on_event.clone();

        let ai_open = active_submenu == Some(ClipSubmenu::AiAnalyze);
        let open_ai_on_hover = self.on_event.clone();
        let toggle_ai_on_click = self.on_event.clone();

        let on_dismiss = self.on_event.clone();
        let backdrop = render_menu_backdrop("clip-context-menu-backdrop", move |window, cx| {
            on_dismiss(ClipMenuEvent::Dismiss, window, cx);
        });

        let s = crate::ui::i18n::strings();
        let pin_label = if self.state.clip_pinned {
            s.history_menu_unpin.clone()
        } else {
            s.history_menu_pin.clone()
        };

        let main_menu = render_menu_surface("clip-context-menu", MENU_WIDTH, self.theme)
            .child(render_menu_item(
                MenuItemSpec {
                    id: "ctx-menu-copy".into(),
                    label: s.history_menu_copy.clone(),
                    enabled: true,
                    danger: false,
                    has_submenu: false,
                    submenu_active: false,
                },
                self.theme,
                Some(move |window: &mut Window, cx: &mut App| {
                    on_copy(ClipMenuEvent::Action(MenuAction::Copy), window, cx)
                }),
                close_submenu_on_hover.clone(),
            ))
            .child(render_menu_item(
                MenuItemSpec {
                    id: "ctx-menu-pin".into(),
                    label: pin_label,
                    enabled: true,
                    danger: false,
                    has_submenu: false,
                    submenu_active: false,
                },
                self.theme,
                Some(move |window: &mut Window, cx: &mut App| {
                    on_pin(ClipMenuEvent::Action(MenuAction::Pin), window, cx)
                }),
                close_submenu_on_hover.clone(),
            ))
            .child(render_menu_item(
                MenuItemSpec {
                    id: "ctx-menu-move-to".into(),
                    label: s.history_menu_move_to.clone(),
                    enabled: move_enabled,
                    danger: false,
                    has_submenu: true,
                    submenu_active: move_open,
                },
                self.theme,
                move_enabled.then_some(move |window: &mut Window, cx: &mut App| {
                    let next = (!move_open).then_some(ClipSubmenu::MoveTo);
                    toggle_move_on_click(ClipMenuEvent::SubmenuOpen(next), window, cx)
                }),
                move |hovered, window, cx| {
                    if hovered {
                        let next = move_enabled.then_some(ClipSubmenu::MoveTo);
                        open_move_on_hover(ClipMenuEvent::SubmenuOpen(next), window, cx);
                    }
                },
            ))
            .child(render_menu_item(
                MenuItemSpec {
                    id: "ctx-menu-ai-analyze".into(),
                    label: s.history_menu_ai_analyze.clone(),
                    enabled: text_enabled,
                    danger: false,
                    has_submenu: true,
                    submenu_active: ai_open,
                },
                self.theme,
                text_enabled.then_some(move |window: &mut Window, cx: &mut App| {
                    let next = (!ai_open).then_some(ClipSubmenu::AiAnalyze);
                    toggle_ai_on_click(ClipMenuEvent::SubmenuOpen(next), window, cx)
                }),
                move |hovered, window, cx| {
                    if hovered {
                        let next = text_enabled.then_some(ClipSubmenu::AiAnalyze);
                        open_ai_on_hover(ClipMenuEvent::SubmenuOpen(next), window, cx);
                    }
                },
            ))
            .child(render_menu_item(
                MenuItemSpec {
                    id: "ctx-menu-delete".into(),
                    label: s.history_menu_delete.clone(),
                    enabled: true,
                    danger: true,
                    has_submenu: false,
                    submenu_active: false,
                },
                self.theme,
                Some(move |window: &mut Window, cx: &mut App| {
                    on_delete(ClipMenuEvent::Action(MenuAction::Delete), window, cx)
                }),
                close_submenu_on_hover,
            ));

        let mut overlay = div().absolute().inset_0().child(backdrop).child(
            anchored()
                .anchor(Anchor::TopLeft)
                .position(layout.main_bounds.origin)
                .child(main_menu),
        );

        match active_submenu {
            Some(ClipSubmenu::MoveTo) => {
                let needs_scroll =
                    raw_submenu_height(self.move_folders.len()) > max_submenu_height(self.viewport);
                let mut submenu = render_menu_surface(
                    "clip-context-move-submenu",
                    MOVE_SUBMENU_WIDTH,
                    self.theme,
                );
                let mut list = div()
                    .id("clip-context-move-scroll")
                    .flex()
                    .flex_col()
                    .w_full();
                if needs_scroll {
                    submenu = submenu.h(layout.submenu_bounds.size.height);
                    list = list.flex_1().min_h_0().overflow_y_scroll();
                }

                for (idx, (folder_id, name)) in self.move_folders.iter().enumerate() {
                    let on_action = self.on_event.clone();
                    let folder_id = folder_id.clone();
                    list = list.child(render_menu_item(
                        MenuItemSpec {
                            id: ("ctx-menu-move-folder", idx).into(),
                            label: name.clone().into(),
                            enabled: true,
                            danger: false,
                            has_submenu: false,
                            submenu_active: false,
                        },
                        self.theme,
                        Some(move |window: &mut Window, cx: &mut App| {
                            on_action(
                                ClipMenuEvent::Action(MenuAction::MoveTo(folder_id.clone())),
                                window,
                                cx,
                            )
                        }),
                        |_hovered, _window, _cx| {},
                    ));
                }

                overlay = overlay.child(
                    anchored()
                        .anchor(Anchor::TopLeft)
                        .position(layout.submenu_bounds.origin)
                        .child(submenu.child(list)),
                );
            }
            Some(ClipSubmenu::AiAnalyze) => {
                let mut submenu =
                    render_menu_surface("clip-context-submenu", SUBMENU_WIDTH, self.theme);
                for (idx, preset) in AiAnalyzePreset::ALL.into_iter().enumerate() {
                    let on_action = self.on_event.clone();
                    let id = match idx {
                        0 => "ctx-menu-ai-explain",
                        1 => "ctx-menu-ai-translate",
                        _ => "ctx-menu-ai-more",
                    };
                    submenu = submenu.child(render_menu_item(
                        MenuItemSpec {
                            id: id.into(),
                            label: preset.label(),
                            enabled: true,
                            danger: false,
                            has_submenu: false,
                            submenu_active: false,
                        },
                        self.theme,
                        Some(move |window: &mut Window, cx: &mut App| {
                            on_action(
                                ClipMenuEvent::Action(MenuAction::AiAnalyze(preset)),
                                window,
                                cx,
                            )
                        }),
                        |_hovered, _window, _cx| {},
                    ));
                }

                overlay = overlay.child(
                    anchored()
                        .anchor(Anchor::TopLeft)
                        .position(layout.submenu_bounds.origin)
                        .child(submenu),
                );
            }
            None => {}
        }

        deferred(overlay)
            .with_priority(MENU_PRIORITY)
            .into_any_element()
    }
}

/// Floating context menu for custom folder pills (`Rename` / `Delete`).
pub struct FolderContextMenu<'a> {
    pub state: &'a FolderContextMenuState,
    pub viewport: Size<Pixels>,
    pub on_event: FolderMenuEventCallback,
    pub theme: ThemeTokens,
}

impl<'a> FolderContextMenu<'a> {
    pub fn render_element(self) -> AnyElement {
        let origin = clamped_origin(
            self.state.position,
            self.viewport,
            FOLDER_MENU_WIDTH,
            FOLDER_MENU_HEIGHT,
        );
        let on_dismiss = self.on_event.clone();
        let backdrop = render_menu_backdrop("folder-context-menu-backdrop", move |window, cx| {
            on_dismiss(FolderMenuEvent::Dismiss, window, cx);
        });
        let on_rename = self.on_event.clone();
        let on_delete = self.on_event;

        let s = crate::ui::i18n::strings();
        let menu = render_menu_surface("folder-context-menu", FOLDER_MENU_WIDTH, self.theme)
            .child(render_menu_item(
                MenuItemSpec {
                    id: "folder-ctx-rename".into(),
                    label: s.history_menu_rename.clone(),
                    enabled: true,
                    danger: false,
                    has_submenu: false,
                    submenu_active: false,
                },
                self.theme,
                Some(move |window: &mut Window, cx: &mut App| {
                    on_rename(FolderMenuEvent::Action(FolderMenuAction::Rename), window, cx)
                }),
                |_hovered, _window, _cx| {},
            ))
            .child(render_menu_item(
                MenuItemSpec {
                    id: "folder-ctx-delete".into(),
                    label: s.history_menu_delete.clone(),
                    enabled: true,
                    danger: true,
                    has_submenu: false,
                    submenu_active: false,
                },
                self.theme,
                Some(move |window: &mut Window, cx: &mut App| {
                    on_delete(FolderMenuEvent::Action(FolderMenuAction::Delete), window, cx)
                }),
                |_hovered, _window, _cx| {},
            ));

        let overlay = div().absolute().inset_0().child(backdrop).child(
            anchored()
                .anchor(Anchor::TopLeft)
                .position(origin)
                .child(menu),
        );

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
        let layout = compute_menu_layout(
            point(px(1080.0), px(270.0)),
            viewport,
            ClipSubmenu::AiAnalyze,
            AiAnalyzePreset::ALL.len(),
        );

        assert!(f32::from(layout.main_bounds.right()) <= 1100.0 - WINDOW_MARGIN);
        assert!(f32::from(layout.main_bounds.bottom()) <= 282.0 - WINDOW_MARGIN);
        assert_eq!(
            f32::from(layout.submenu_bounds.right()),
            f32::from(layout.main_bounds.left())
        );
        assert_eq!(f32::from(layout.submenu_bounds.size.width), SUBMENU_WIDTH);
        assert!(f32::from(layout.submenu_bounds.top()) >= WINDOW_MARGIN);
        assert!(f32::from(layout.submenu_bounds.bottom()) <= 282.0 - WINDOW_MARGIN);
    }

    #[test]
    fn submenu_opens_right_when_space_allows_and_stays_flush() {
        let viewport = size(px(1100.0), px(282.0));
        let layout = compute_menu_layout(
            point(px(120.0), px(60.0)),
            viewport,
            ClipSubmenu::AiAnalyze,
            AiAnalyzePreset::ALL.len(),
        );

        assert_eq!(
            f32::from(layout.submenu_bounds.left()),
            f32::from(layout.main_bounds.right())
        );
        assert!(f32::from(layout.submenu_bounds.bottom()) <= 282.0 - WINDOW_MARGIN);
    }

    #[test]
    fn move_submenu_uses_wider_width_aligns_to_move_row_and_clamps_height() {
        let viewport = size(px(1100.0), px(282.0));
        let compact = compute_menu_layout(
            point(px(120.0), px(20.0)),
            viewport,
            ClipSubmenu::MoveTo,
            3,
        );
        assert_eq!(
            f32::from(compact.submenu_bounds.size.width),
            MOVE_SUBMENU_WIDTH
        );
        assert_eq!(
            f32::from(compact.submenu_bounds.top()),
            f32::from(compact.main_bounds.top()) + MOVE_TO_INDEX as f32 * MENU_ITEM_HEIGHT
        );
        assert_eq!(
            f32::from(compact.submenu_bounds.size.height),
            raw_submenu_height(3)
        );

        let overflowing = compute_menu_layout(
            point(px(120.0), px(120.0)),
            viewport,
            ClipSubmenu::MoveTo,
            20,
        );
        assert_eq!(f32::from(overflowing.submenu_bounds.top()), WINDOW_MARGIN);
        assert_eq!(
            f32::from(overflowing.submenu_bounds.size.height),
            282.0 - WINDOW_MARGIN * 2.0
        );
    }

    #[test]
    fn menu_clamps_top_left_margin() {
        let viewport = size(px(1100.0), px(282.0));
        let layout = compute_menu_layout(
            point(px(0.0), px(0.0)),
            viewport,
            ClipSubmenu::AiAnalyze,
            AiAnalyzePreset::ALL.len(),
        );

        assert_eq!(f32::from(layout.main_bounds.left()), WINDOW_MARGIN);
        assert_eq!(f32::from(layout.main_bounds.top()), WINDOW_MARGIN);
    }
}

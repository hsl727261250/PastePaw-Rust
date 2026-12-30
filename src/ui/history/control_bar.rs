use std::sync::Arc;

use gpui::{
    AnimationExt, AnyElement, App, BoxShadow, Entity, FontWeight, Hsla, MouseButton, Pixels,
    Point, SpringAnimation, SpringConfig, Window, div, prelude::*, px, rgb, rgba, svg, white,
};

use crate::core::{FolderId, PartitionTarget};
use crate::ui::history::text_input::TextInput;
use crate::ui::shared::icons;
use crate::ui::shared::layout;
use crate::ui::shared::theme::{self, ThemeTokens};

const HOVER_SPRING: SpringConfig = SpringConfig::new(420.0, 32.0, 1.0);
const SEARCH_INPUT_WIDTH: f32 = 192.0;
const FOLDER_INPUT_WIDTH: f32 = 162.0;

/// Lifecycle state of the inline search box and its toggle button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    Closed,
    Editing,
    Confirmed,
}

/// Display model for a partition pill (`Default` or a custom `Folder`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderPill {
    pub target: PartitionTarget,
    pub name: String,
    pub color: Option<u32>,
    pub count: Option<usize>,
}

/// Identifies which interactive element in the control bar currently has pointer focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlHoverTarget {
    Search,
    Folder(PartitionTarget),
    AddFolder,
    More,
}

/// User interactions emitted by the control bar.
#[derive(Debug, Clone)]
pub enum ControlBarEvent {
    Hover(ControlHoverTarget, bool),
    SearchClick,
    FolderClick(PartitionTarget),
    FolderContextMenu(FolderId, Point<Pixels>),
    AddFolderClick,
    FolderInputConfirm,
}

pub type ControlBarEventCallback = Arc<dyn Fn(ControlBarEvent, &mut Window, &mut App) + 'static>;

/// Light-theme control bar: inline search, colored partition pills, and folder actions.
pub struct ControlBar<'a> {
    pub folders: &'a [FolderPill],
    pub selected_partition: &'a PartitionTarget,
    pub hovered: Option<&'a ControlHoverTarget>,
    pub search_mode: SearchMode,
    pub search_input: &'a Entity<TextInput>,
    pub create_folder_input: Option<&'a Entity<TextInput>>,
    pub inline_rename: Option<(&'a FolderId, &'a Entity<TextInput>)>,
    pub on_event: ControlBarEventCallback,
    pub theme: ThemeTokens,
}

impl<'a> ControlBar<'a> {
    #[allow(clippy::too_many_arguments)]
    fn render_icon_button(
        &self,
        id: &'static str,
        target: ControlHoverTarget,
        icon_bytes: &'static [u8],
        icon_color: Hsla,
        size_px: f32,
        stop_mouse_down: bool,
        click_event: Option<ControlBarEvent>,
    ) -> AnyElement {
        let is_hovered = self.hovered == Some(&target);
        let on_hover = self.on_event.clone();
        let hover_target = target.clone();
        let target_val = if is_hovered { 1.0_f32 } else { 0.0_f32 };
        let soft_shadow: Hsla = self.theme.shadow_soft.into();

        let mut btn = div()
            .id(id)
            .flex_shrink_0()
            .cursor_pointer()
            .on_hover(move |hovered, window, cx| {
                on_hover(
                    ControlBarEvent::Hover(hover_target.clone(), *hovered),
                    window,
                    cx,
                );
            });

        if stop_mouse_down {
            btn = btn.on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation();
            });
        }

        if let Some(event) = click_event {
            let on_click = self.on_event.clone();
            btn = btn.on_click(move |_event, window, cx| {
                cx.stop_propagation();
                on_click(event.clone(), window, cx);
            });
        }

        btn.child(
            div()
                .id(format!("{id}-visual"))
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .w(px(size_px))
                .h(px(size_px))
                .rounded_lg()
                .border_1()
                .active(|style| style.bg(icon_color.opacity(0.22)).top(px(0.5)))
                .child(
                    svg()
                        .data(icon_bytes)
                        .size(px(18.0))
                        .text_color(icon_color),
                )
                .with_spring(
                    format!("{id}-spring"),
                    SpringAnimation::new(HOVER_SPRING).to(target_val),
                    move |el, t| {
                        let t_clamped = t.clamp(0.0, 1.0);
                        el.top(px(-t))
                            .bg(icon_color.opacity(0.14 * t_clamped))
                            .border_color(icon_color.opacity(0.28 * t_clamped))
                            .shadow(vec![
                                BoxShadow::new(
                                    px(0.0),
                                    px(2.0 * t_clamped),
                                    soft_shadow.opacity(t_clamped),
                                )
                                .blur_radius(px(6.0 * t_clamped)),
                            ])
                    },
                ),
        )
        .into_any_element()
    }

    fn render_inline_input_box(
        &self,
        id: &'static str,
        width_px: f32,
        input: &Entity<TextInput>,
    ) -> AnyElement {
        div()
            .id(id)
            .flex()
            .flex_shrink_0()
            .items_center()
            .w(px(width_px))
            .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation();
            })
            .child(div().flex_1().min_w_0().child(input.clone()))
            .into_any_element()
    }

    pub fn render_element(self) -> AnyElement {
        let mut pills = div()
            .id("folder-pills-scroll")
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(0.0))
            .overflow_x_scroll()
            .overflow_y_hidden()
            .py(px(1.0))
            .px(px(2.0));

        let soft_shadow: Hsla = self.theme.shadow_soft.into();
        let strong_shadow: Hsla = self.theme.shadow_strong.into();

        for (index, pill) in self.folders.iter().enumerate() {
            let is_active = self.selected_partition == &pill.target;
            let inline_rename_input = match (&pill.target, self.inline_rename) {
                (PartitionTarget::Folder(id), Some((editing_id, input))) if id == editing_id => {
                    Some(input)
                }
                _ => None,
            };
            let is_editing = inline_rename_input.is_some();
            let target = ControlHoverTarget::Folder(pill.target.clone());
            let is_hovered = !is_editing && self.hovered == Some(&target);
            let target_val = if is_hovered { 1.0_f32 } else { 0.0_f32 };
            let on_hover = self.on_event.clone();
            let on_click = self.on_event.clone();
            let click_target = pill.target.clone();
            let is_default = matches!(pill.target, PartitionTarget::Default);

            let base_bg: Hsla = match pill.color {
                Some(hex) => rgb(hex).into(),
                None => self.theme.pill_all_active.into(),
            };
            let is_light_pill = !is_default && theme::is_light_background(base_bg);
            let pill_text_color = if is_light_pill {
                self.theme.header_ink
            } else {
                self.theme.pill_text
            };
            let count_color = if is_light_pill {
                rgba(0x00000099)
            } else {
                rgba(0xffffffbf)
            };
            let hover_bg = if is_light_pill {
                Hsla {
                    l: (base_bg.l - 0.06).max(0.08),
                    ..base_bg
                }
            } else {
                Hsla {
                    l: (base_bg.l + if is_default { 0.08 } else { 0.05 }).min(0.92),
                    ..base_bg
                }
            };
            let light_border = Hsla {
                l: (base_bg.l + 0.16).min(0.95),
                ..base_bg
            };
            let base_border: Hsla = if is_active {
                white()
            } else if is_editing {
                if is_light_pill {
                    self.theme.header_ink.opacity(0.45).into()
                } else {
                    white().opacity(0.85)
                }
            } else if is_default {
                self.theme.pill_all_ring.into()
            } else {
                white().opacity(0.0)
            };
            let hover_border = if is_active {
                white()
            } else if is_default {
                light_border
            } else {
                white().opacity(0.85)
            };

            let mut button = div()
                .id(("folder-pill-visual", index))
                .relative()
                .flex()
                .items_center()
                .gap(px(6.0))
                .pl(px(20.0))
                .pr(px(if is_editing { 10.0 } else { 20.0 }))
                .py(px(5.0))
                .rounded_full()
                .border(px(if is_active { 2.0 } else { 1.0 }))
                .whitespace_nowrap()
                .text_size(px(13.0))
                .line_height(px(18.0))
                .text_color(pill_text_color)
                .font_weight(if is_active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                });

            if let Some(rename_input) = inline_rename_input {
                let focus_input = rename_input.clone();
                let on_confirm = self.on_event.clone();
                let confirm_hover_bg = if is_light_pill {
                    rgba(0x0000001a)
                } else {
                    rgba(0xffffff2e)
                };
                let confirm_active_bg = if is_light_pill {
                    rgba(0x00000029)
                } else {
                    rgba(0xffffff42)
                };
                button = button
                    .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        focus_input.update(cx, |input, cx| {
                            input.focus(window, cx);
                        });
                    })
                    .child(rename_input.clone())
                    .child(
                        div()
                            .id("btn-inline-rename-confirm")
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .justify_center()
                            .w(px(18.0))
                            .h(px(18.0))
                            .rounded_full()
                            .cursor_pointer()
                            .hover(move |style| style.bg(confirm_hover_bg))
                            .active(move |style| style.bg(confirm_active_bg))
                            .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                                cx.stop_propagation();
                            })
                            .on_click(move |_event, window, cx| {
                                cx.stop_propagation();
                                on_confirm(ControlBarEvent::FolderInputConfirm, window, cx);
                            })
                            .child(
                                svg()
                                    .data(icons::CHECK)
                                    .size(px(14.0))
                                    .text_color(pill_text_color),
                            ),
                    );
            } else {
                button = button
                    .active(|style| style.top(px(0.5)).opacity(0.92))
                    .child(pill.name.clone());

                if let Some(count) = pill.count {
                    button = button.child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(count_color)
                            .child(count.to_string()),
                    );
                }
            }

            let animated_button = button.with_spring(
                ("folder-pill-spring", index),
                SpringAnimation::new(HOVER_SPRING).to(target_val),
                move |el, t| {
                    let t_clamped = t.clamp(0.0, 1.0);
                    let shadow_color = theme::lerp_hsla(soft_shadow, strong_shadow, t_clamped);
                    el.top(px(-1.5 * t))
                        .bg(theme::lerp_hsla(base_bg, hover_bg, t_clamped))
                        .border_color(theme::lerp_hsla(base_border, hover_border, t_clamped))
                        .shadow(vec![
                            BoxShadow::new(px(0.0), px(1.0 + 3.0 * t_clamped), shadow_color)
                                .blur_radius(px(3.0 + 7.0 * t_clamped)),
                            BoxShadow::new(
                                px(0.0),
                                px(0.0),
                                base_bg.opacity(0.32 * t_clamped),
                            )
                            .blur_radius(px(6.0 * t_clamped)),
                        ])
                },
            );

            let mut slot = div()
                .id(("folder-pill-slot", index))
                .relative()
                .flex_shrink_0()
                .px(px(9.0))
                .py(px(4.0))
                .on_hover(move |hovered, window, cx| {
                    on_hover(ControlBarEvent::Hover(target.clone(), *hovered), window, cx);
                });

            if !is_editing {
                slot = slot.cursor_pointer().on_click(move |_event, window, cx| {
                    cx.stop_propagation();
                    on_click(ControlBarEvent::FolderClick(click_target.clone()), window, cx);
                });
            }

            if is_active {
                let indicator_color = Hsla {
                    l: (base_bg.l - if is_light_pill { 0.18 } else { 0.08 }).max(0.08),
                    ..base_bg
                };
                slot = slot.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left(px(17.0))
                        .right(px(17.0))
                        .h(px(2.0))
                        .rounded_t(px(2.0))
                        .bg(indicator_color),
                );
            }

            if let PartitionTarget::Folder(folder_id) = &pill.target {
                let on_context_menu = self.on_event.clone();
                let ctx_folder_id = folder_id.clone();
                slot = slot.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                    cx.stop_propagation();
                    on_context_menu(
                        ControlBarEvent::FolderContextMenu(ctx_folder_id.clone(), event.position),
                        window,
                        cx,
                    );
                });
            }

            pills = pills.child(slot.child(animated_button));
        }

        let search_icon = match self.search_mode {
            SearchMode::Closed => icons::SEARCH,
            SearchMode::Editing => icons::CHECK,
            SearchMode::Confirmed => icons::CLOSE,
        };
        let is_search_editing = self.search_mode == SearchMode::Editing;
        let is_creating_folder = self.create_folder_input.is_some();

        let icon_color: Hsla = self.theme.text_primary.into();
        let search_btn = self.render_icon_button(
            "btn-search",
            ControlHoverTarget::Search,
            search_icon,
            icon_color,
            34.0,
            is_search_editing,
            Some(ControlBarEvent::SearchClick),
        );
        let add_btn = self.render_icon_button(
            "btn-add-folder",
            ControlHoverTarget::AddFolder,
            if is_creating_folder {
                icons::CHECK
            } else {
                icons::PLUS
            },
            icon_color,
            32.0,
            is_creating_folder,
            Some(ControlBarEvent::AddFolderClick),
        );
        let more_btn = self.render_icon_button(
            "btn-more",
            ControlHoverTarget::More,
            icons::MORE_HORIZONTAL,
            icon_color,
            32.0,
            false,
            None,
        );

        let mut bar = div()
            .flex()
            .size_full()
            .items_center()
            .gap(px(10.0))
            .px(px(layout::SIDE_PADDING))
            .child(search_btn);

        if self.search_mode != SearchMode::Closed {
            bar = bar.child(self.render_inline_input_box(
                "search-input-box",
                SEARCH_INPUT_WIDTH,
                self.search_input,
            ));
        }

        bar = bar.child(pills);

        if let Some(folder_input) = self.create_folder_input {
            bar = bar.child(self.render_inline_input_box(
                "folder-input-box",
                FOLDER_INPUT_WIDTH,
                folder_input,
            ));
        }

        bar.child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(px(4.0))
                .child(add_btn)
                .child(more_btn),
        )
        .into_any_element()
    }
}

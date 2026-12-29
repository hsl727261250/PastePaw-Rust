use std::sync::Arc;

use gpui::{
    AnimationExt, AnyElement, App, BoxShadow, Entity, FontWeight, Hsla, MouseButton, Pixels,
    Point, SpringAnimation, SpringConfig, Window, div, linear_color_stop, linear_gradient,
    prelude::*, px, rgba, svg, white,
};

use crate::core::{FolderId, PartitionTarget};
use crate::ui::history::text_input::TextInput;
use crate::ui::shared::icons;
use crate::ui::shared::layout;
use crate::ui::shared::theme::{self, ThemeTokens};

const HOVER_SPRING: SpringConfig = SpringConfig::new(420.0, 32.0, 1.0);

/// Display model for a partition pill (`Default` or a custom `Folder`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderPill {
    pub target: PartitionTarget,
    pub name: String,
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
    SearchConfirm,
    SearchClose,
    FolderClick(PartitionTarget),
    FolderContextMenu(FolderId, Point<Pixels>),
    AddFolderClick,
    FolderInputConfirm,
    FolderInputClose,
}

pub type ControlBarEventCallback = Arc<dyn Fn(ControlBarEvent, &mut Window, &mut App) + 'static>;

/// Light-theme control bar: inline search, colored partition pills, and folder actions.
pub struct ControlBar<'a> {
    pub folders: &'a [FolderPill],
    pub selected_partition: &'a PartitionTarget,
    pub hovered: Option<&'a ControlHoverTarget>,
    pub search_input: Option<&'a Entity<TextInput>>,
    pub folder_input: Option<&'a Entity<TextInput>>,
    pub on_event: ControlBarEventCallback,
    pub theme: ThemeTokens,
}

impl<'a> ControlBar<'a> {
    fn render_icon_button(
        &self,
        id: &'static str,
        target: ControlHoverTarget,
        icon_bytes: &'static [u8],
        icon_color: Hsla,
        size_px: f32,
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

    #[allow(clippy::too_many_arguments)]
    fn render_inline_input_box(
        &self,
        id: &'static str,
        confirm_id: &'static str,
        close_id: &'static str,
        width_px: f32,
        confirm_color: Hsla,
        input: &Entity<TextInput>,
        confirm_event: ControlBarEvent,
        close_event: ControlBarEvent,
    ) -> AnyElement {
        let hover_bg: Hsla = self.theme.border.into();
        let on_confirm = self.on_event.clone();
        let on_close = self.on_event.clone();
        div()
            .id(id)
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(4.0))
            .w(px(width_px))
            .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation();
            })
            .child(div().flex_1().min_w_0().child(input.clone()))
            .child(
                div()
                    .id(confirm_id)
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded_md()
                    .cursor_pointer()
                    .hover(move |style| style.bg(confirm_color.opacity(0.14)))
                    .active(move |style| style.bg(confirm_color.opacity(0.24)))
                    .on_click(move |_event, window, cx| {
                        cx.stop_propagation();
                        on_confirm(confirm_event.clone(), window, cx);
                    })
                    .child(
                        svg()
                            .data(icons::CHECK)
                            .size(px(14.0))
                            .text_color(confirm_color),
                    ),
            )
            .child(
                div()
                    .id(close_id)
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_center()
                    .w(px(24.0))
                    .h(px(24.0))
                    .rounded_md()
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover_bg))
                    .on_click(move |_event, window, cx| {
                        cx.stop_propagation();
                        on_close(close_event.clone(), window, cx);
                    })
                    .child(
                        svg()
                            .data(icons::CLOSE)
                            .size(px(14.0))
                            .text_color(self.theme.text_muted),
                    ),
            )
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
            let target = ControlHoverTarget::Folder(pill.target.clone());
            let is_hovered = self.hovered == Some(&target);
            let target_val = if is_hovered { 1.0_f32 } else { 0.0_f32 };
            let on_hover = self.on_event.clone();
            let on_click = self.on_event.clone();
            let click_target = pill.target.clone();
            let is_default = matches!(pill.target, PartitionTarget::Default);

            let base_bg: Hsla = if is_default {
                self.theme.pill_all_active.into()
            } else {
                theme::folder_pill_color(&pill.name).into()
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
                white().opacity(0.95)
            } else if is_default {
                self.theme.pill_all_ring.into()
            } else {
                white().opacity(0.0)
            };
            let hover_border = if is_active {
                white().opacity(0.99)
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
                .px(px(20.0))
                .py(px(5.0))
                .rounded_full()
                .border(px(if is_active { 1.5 } else { 1.0 }))
                .whitespace_nowrap()
                .text_size(px(13.0))
                .text_color(pill_text_color)
                .font_weight(if is_active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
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

            let animated_button = button.with_spring(
                ("folder-pill-spring", index),
                SpringAnimation::new(HOVER_SPRING).to(target_val),
                move |el, t| {
                    let t_clamped = t.clamp(0.0, 1.0);
                    let shadow_color = theme::lerp_hsla(soft_shadow, strong_shadow, t_clamped);
                    let active_glow: f32 = if is_active { 0.55 } else { 0.0 };
                    el.top(px(-1.5 * t))
                        .bg(theme::lerp_hsla(base_bg, hover_bg, t_clamped))
                        .border_color(theme::lerp_hsla(base_border, hover_border, t_clamped))
                        .shadow(vec![
                            BoxShadow::new(px(0.0), px(1.0 + 3.0 * t_clamped), shadow_color)
                                .blur_radius(px(3.0 + 7.0 * t_clamped)),
                            BoxShadow::new(
                                px(0.0),
                                px(0.0),
                                base_bg.opacity(active_glow.max(0.32 * t_clamped)),
                            )
                            .blur_radius(px(if is_active { 10.0 } else { 6.0 * t_clamped })),
                        ])
                },
            );

            let mut slot = div()
                .id(("folder-pill-slot", index))
                .relative()
                .flex_shrink_0()
                .px(px(9.0))
                .py(px(7.0))
                .rounded_xl()
                .overflow_hidden()
                .cursor_pointer()
                .on_hover(move |hovered, window, cx| {
                    on_hover(ControlBarEvent::Hover(target.clone(), *hovered), window, cx);
                })
                .on_click(move |_event, window, cx| {
                    cx.stop_propagation();
                    on_click(ControlBarEvent::FolderClick(click_target.clone()), window, cx);
                });

            if is_active {
                let edge_transparent = white().opacity(0.0);
                let edge_white = white();
                slot = slot
                    .bg(base_bg.opacity(0.28))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .right_0()
                            .h(px(13.0))
                            .bg(linear_gradient(
                                0.0,
                                linear_color_stop(edge_transparent, 0.0),
                                linear_color_stop(edge_white, 1.0),
                            )),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .h(px(13.0))
                            .bg(linear_gradient(
                                180.0,
                                linear_color_stop(edge_transparent, 0.0),
                                linear_color_stop(edge_white, 1.0),
                            )),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left_0()
                            .w(px(16.0))
                            .bg(linear_gradient(
                                270.0,
                                linear_color_stop(edge_transparent, 0.0),
                                linear_color_stop(edge_white, 1.0),
                            )),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .right_0()
                            .w(px(16.0))
                            .bg(linear_gradient(
                                90.0,
                                linear_color_stop(edge_transparent, 0.0),
                                linear_color_stop(edge_white, 1.0),
                            )),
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

        let search_btn = self.render_icon_button(
            "btn-search",
            ControlHoverTarget::Search,
            icons::SEARCH,
            self.theme.search_icon.into(),
            34.0,
            Some(ControlBarEvent::SearchClick),
        );
        let add_btn = self.render_icon_button(
            "btn-add-folder",
            ControlHoverTarget::AddFolder,
            icons::PLUS,
            self.theme.action_add.into(),
            32.0,
            Some(ControlBarEvent::AddFolderClick),
        );
        let more_btn = self.render_icon_button(
            "btn-more",
            ControlHoverTarget::More,
            icons::MORE_HORIZONTAL,
            self.theme.action_more.into(),
            32.0,
            None,
        );

        let mut bar = div()
            .flex()
            .size_full()
            .items_center()
            .gap(px(10.0))
            .px(px(layout::SIDE_PADDING))
            .child(search_btn);

        if let Some(search_input) = self.search_input {
            bar = bar.child(self.render_inline_input_box(
                "search-input-box",
                "btn-search-confirm",
                "btn-search-close",
                248.0,
                self.theme.search_icon.into(),
                search_input,
                ControlBarEvent::SearchConfirm,
                ControlBarEvent::SearchClose,
            ));
        }

        bar = bar.child(pills);

        if let Some(folder_input) = self.folder_input {
            bar = bar.child(self.render_inline_input_box(
                "folder-input-box",
                "btn-folder-input-confirm",
                "btn-folder-input-close",
                218.0,
                self.theme.action_add.into(),
                folder_input,
                ControlBarEvent::FolderInputConfirm,
                ControlBarEvent::FolderInputClose,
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

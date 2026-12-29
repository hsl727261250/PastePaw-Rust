use std::sync::Arc;

use gpui::{
    AnimationExt, AnyElement, App, BoxShadow, Entity, FontWeight, Hsla, MouseButton, Pixels,
    Point, SpringAnimation, SpringConfig, Window, div, prelude::*, px, rgba, svg, white,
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

pub type ControlHoverCallback = Arc<dyn Fn(ControlHoverTarget, bool, &mut App) + 'static>;
pub type SimpleActionCallback = Arc<dyn Fn(&mut Window, &mut App) + 'static>;
pub type FolderClickCallback = Arc<dyn Fn(PartitionTarget, &mut Window, &mut App) + 'static>;
pub type FolderContextMenuCallback =
    Arc<dyn Fn(FolderId, Point<Pixels>, &mut Window, &mut App) + 'static>;

/// Light-theme control bar: inline search, colored partition pills, and folder actions.
pub struct ControlBar<'a> {
    pub folders: &'a [FolderPill],
    pub selected_partition: &'a PartitionTarget,
    pub hovered: Option<&'a ControlHoverTarget>,
    pub search_input: Option<&'a Entity<TextInput>>,
    pub folder_input: Option<&'a Entity<TextInput>>,
    pub on_hover: ControlHoverCallback,
    pub on_search_click: SimpleActionCallback,
    pub on_search_confirm: SimpleActionCallback,
    pub on_search_close: SimpleActionCallback,
    pub on_folder_click: FolderClickCallback,
    pub on_folder_context_menu: FolderContextMenuCallback,
    pub on_add_folder_click: SimpleActionCallback,
    pub on_folder_input_confirm: SimpleActionCallback,
    pub on_folder_input_close: SimpleActionCallback,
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
        on_click: Option<SimpleActionCallback>,
    ) -> AnyElement {
        let is_hovered = self.hovered == Some(&target);
        let on_hover = self.on_hover.clone();
        let hover_target = target.clone();
        let target_val = if is_hovered { 1.0_f32 } else { 0.0_f32 };
        let soft_shadow: Hsla = self.theme.shadow_soft.into();

        let mut btn = div()
            .id(id)
            .flex_shrink_0()
            .cursor_pointer()
            .on_hover(move |hovered, _window, cx| {
                on_hover(hover_target.clone(), *hovered, cx);
            });

        if let Some(on_click) = on_click {
            btn = btn.on_click(move |_event, window, cx| {
                cx.stop_propagation();
                on_click(window, cx);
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
        on_confirm: SimpleActionCallback,
        on_close: SimpleActionCallback,
    ) -> AnyElement {
        let hover_bg: Hsla = self.theme.border.into();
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
                        on_confirm(window, cx);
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
                        on_close(window, cx);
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
            .gap(px(8.0))
            .overflow_x_scroll()
            .overflow_y_hidden()
            .py(px(5.0))
            .px(px(2.0));

        let soft_shadow: Hsla = self.theme.shadow_soft.into();
        let strong_shadow: Hsla = self.theme.shadow_strong.into();

        for (index, pill) in self.folders.iter().enumerate() {
            let is_active = self.selected_partition == &pill.target;
            let target = ControlHoverTarget::Folder(pill.target.clone());
            let is_hovered = self.hovered == Some(&target);
            let target_val = if is_hovered { 1.0_f32 } else { 0.0_f32 };
            let on_hover = self.on_hover.clone();
            let on_click = self.on_folder_click.clone();
            let click_target = pill.target.clone();
            let is_default = matches!(pill.target, PartitionTarget::Default);

            let base_bg: Hsla = if is_default {
                self.theme.pill_all_active.into()
            } else {
                theme::folder_pill_color(&pill.name).into()
            };
            let hover_bg = Hsla {
                l: (base_bg.l + if is_default { 0.08 } else { 0.05 }).min(0.92),
                ..base_bg
            };
            let base_border: Hsla = if is_active {
                white().opacity(0.92)
            } else if is_default {
                self.theme.pill_all_ring.into()
            } else {
                white().opacity(0.0)
            };
            let hover_border = if is_active {
                white().opacity(0.98)
            } else if is_default {
                base_bg.opacity(0.9)
            } else {
                white().opacity(0.75)
            };

            let mut button = div()
                .id(("folder-pill-visual", index))
                .relative()
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(15.0))
                .py(px(5.0))
                .rounded_full()
                .border(px(if is_active { 1.5 } else { 1.0 }))
                .whitespace_nowrap()
                .text_size(px(13.0))
                .text_color(self.theme.pill_text)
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
                        .text_color(rgba(0xffffffbf))
                        .child(count.to_string()),
                );
            }

            let animated_button = button.with_spring(
                ("folder-pill-spring", index),
                SpringAnimation::new(HOVER_SPRING).to(target_val),
                move |el, t| {
                    let t_clamped = t.clamp(0.0, 1.0);
                    let shadow_color = theme::lerp_hsla(soft_shadow, strong_shadow, t_clamped);
                    let active_glow: f32 = if is_active { 0.35 } else { 0.0 };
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
                            .blur_radius(px(if is_active { 7.0 } else { 6.0 * t_clamped })),
                        ])
                },
            );

            let mut slot = div()
                .id(("folder-pill-slot", index))
                .flex_shrink_0()
                .cursor_pointer()
                .on_hover(move |hovered, _window, cx| {
                    on_hover(target.clone(), *hovered, cx);
                })
                .on_click(move |_event, window, cx| {
                    cx.stop_propagation();
                    on_click(click_target.clone(), window, cx);
                });

            if let PartitionTarget::Folder(folder_id) = &pill.target {
                let on_context_menu = self.on_folder_context_menu.clone();
                let ctx_folder_id = folder_id.clone();
                slot = slot.on_mouse_down(MouseButton::Right, move |event, window, cx| {
                    cx.stop_propagation();
                    on_context_menu(ctx_folder_id.clone(), event.position, window, cx);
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
            Some(self.on_search_click.clone()),
        );
        let add_btn = self.render_icon_button(
            "btn-add-folder",
            ControlHoverTarget::AddFolder,
            icons::PLUS,
            self.theme.action_add.into(),
            32.0,
            Some(self.on_add_folder_click.clone()),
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
                self.on_search_confirm.clone(),
                self.on_search_close.clone(),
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
                self.on_folder_input_confirm.clone(),
                self.on_folder_input_close.clone(),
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

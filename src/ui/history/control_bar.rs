use std::sync::Arc;

use gpui::{
    AnimationExt, AnyElement, App, BoxShadow, FontWeight, Hsla, SpringAnimation, SpringConfig,
    div, prelude::*, px, rgba, svg, white,
};

use crate::ui::history::demo::FolderPill;
use crate::ui::shared::icons;
use crate::ui::shared::layout;
use crate::ui::shared::theme::{self, ThemeTokens};

const HOVER_SPRING: SpringConfig = SpringConfig::new(420.0, 32.0, 1.0);

/// Identifies which interactive element in the panel currently has pointer focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlHoverTarget {
    Search,
    Folder(Option<&'static str>),
    AddFolder,
    More,
}

pub type ControlHoverCallback = Arc<dyn Fn(ControlHoverTarget, bool, &mut App) + 'static>;

/// Light-theme control bar aligned with PastePaw: search icon, colored folder pills, and actions.
/// Includes spring hover/focus and press feedback; buttons do not perform actions yet.
pub struct ControlBar<'a> {
    pub folders: &'a [FolderPill],
    pub selected_folder: Option<&'a str>,
    pub hovered: Option<&'a ControlHoverTarget>,
    pub on_hover: ControlHoverCallback,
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
    ) -> AnyElement {
        let is_hovered = self.hovered == Some(&target);
        let on_hover = self.on_hover.clone();
        let hover_target = target.clone();
        let target_val = if is_hovered { 1.0_f32 } else { 0.0_f32 };
        let soft_shadow: Hsla = self.theme.shadow_soft.into();

        div()
            .id(id)
            .flex_shrink_0()
            .cursor_pointer()
            .on_hover(move |hovered, _window, cx| {
                on_hover(hover_target.clone(), *hovered, cx);
            })
            .child(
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

    pub fn render_element(self) -> AnyElement {
        let mut pills = div()
            .flex_1()
            .flex()
            .items_center()
            .gap(px(8.0))
            .overflow_hidden()
            .py(px(5.0))
            .px(px(2.0));

        let soft_shadow: Hsla = self.theme.shadow_soft.into();
        let strong_shadow: Hsla = self.theme.shadow_strong.into();

        for (index, pill) in self.folders.iter().enumerate() {
            let is_active = self.selected_folder == pill.id;
            let target = ControlHoverTarget::Folder(pill.id);
            let is_hovered = self.hovered == Some(&target);
            let target_val = if is_hovered { 1.0_f32 } else { 0.0_f32 };
            let on_hover = self.on_hover.clone();
            let is_all = pill.id.is_none();

            let base_bg: Hsla = if is_all {
                self.theme.pill_all_active.into()
            } else {
                theme::folder_pill_color(pill.name).into()
            };
            let hover_bg = Hsla {
                l: (base_bg.l + if is_all { 0.08 } else { 0.05 }).min(0.92),
                ..base_bg
            };
            let base_border: Hsla = if is_all {
                self.theme.pill_all_ring.into()
            } else {
                white().opacity(0.0)
            };
            let hover_border = if is_all {
                base_bg.opacity(0.85)
            } else {
                white().opacity(0.65)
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
                .border_1()
                .whitespace_nowrap()
                .text_size(px(13.0))
                .text_color(self.theme.pill_text)
                .font_weight(if is_active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .active(|style| style.top(px(0.5)).opacity(0.92))
                .child(pill.name);

            if let Some(count) = pill.count.filter(|&c| c > 0) {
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

            pills = pills.child(
                div()
                    .id(("folder-pill-slot", index))
                    .flex_shrink_0()
                    .cursor_pointer()
                    .on_hover(move |hovered, _window, cx| {
                        on_hover(target.clone(), *hovered, cx);
                    })
                    .child(animated_button),
            );
        }

        let search_btn = self.render_icon_button(
            "btn-search",
            ControlHoverTarget::Search,
            icons::SEARCH,
            self.theme.search_icon.into(),
            34.0,
        );
        let add_btn = self.render_icon_button(
            "btn-add-folder",
            ControlHoverTarget::AddFolder,
            icons::PLUS,
            self.theme.action_add.into(),
            32.0,
        );
        let more_btn = self.render_icon_button(
            "btn-more",
            ControlHoverTarget::More,
            icons::MORE_HORIZONTAL,
            self.theme.action_more.into(),
            32.0,
        );

        div()
            .flex()
            .size_full()
            .items_center()
            .gap(px(14.0))
            .px(px(layout::SIDE_PADDING))
            .child(search_btn)
            .child(pills)
            .child(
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

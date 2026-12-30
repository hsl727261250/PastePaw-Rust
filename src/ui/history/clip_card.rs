use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AnimationExt, AnyElement, App, BoxShadow, ElementId, FontWeight, Hsla, MouseButton, ObjectFit,
    Pixels, Point, SharedString, SpringAnimation, SpringConfig, Window, div, img,
    linear_color_stop, linear_gradient, prelude::*, px, rgba, svg,
};

use crate::core::{Clip, ClipId, ClipKind};
use crate::ui::shared::icons::{self, AppIcon};
use crate::ui::shared::layout;
use crate::ui::shared::theme::{self, ThemeTokens};

const CARD_HOVER_SPRING: SpringConfig = SpringConfig::new(400.0, 30.0, 1.0);
const DEFAULT_SOURCE_LABEL: &str = "CLIPBOARD";

/// View snapshot pairing a core `Clip` with its resolved on-disk image path and header icon.
#[derive(Debug, Clone)]
pub struct ClipEntry {
    pub clip: Clip,
    pub image_file: Option<PathBuf>,
    pub app_icon: AppIcon,
}

impl ClipEntry {
    /// Canonical source label used for deterministic header color hashing across locales.
    pub fn raw_source_label(&self) -> &str {
        let trimmed = self.clip.source_app.trim();
        if trimmed.is_empty() {
            DEFAULT_SOURCE_LABEL
        } else {
            trimmed
        }
    }

    pub fn display_source_label(&self) -> String {
        let trimmed = self.clip.source_app.trim();
        if trimmed.is_empty() {
            crate::ui::i18n::strings()
                .history_card_default_source
                .to_string()
        } else {
            trimmed.to_owned()
        }
    }
}

/// User interactions emitted by a clip card.
#[derive(Debug, Clone)]
pub enum ClipCardEvent {
    Hover(ClipId, bool),
    Click(ClipId),
    TogglePin(ClipId),
    Copy(ClipId),
    ContextMenu(ClipId, ClipKind, Point<Pixels>),
}

pub type ClipCardEventCallback = Arc<dyn Fn(ClipCardEvent, &mut Window, &mut App) + 'static>;

/// PastePaw-style light clip card with exact inner corner radii and spring hover animation.
pub struct ClipCard<'a> {
    pub entry: &'a ClipEntry,
    pub is_selected: bool,
    pub is_hovered: bool,
    pub is_copied: bool,
    pub on_event: ClipCardEventCallback,
    pub theme: ThemeTokens,
}

impl<'a> ClipCard<'a> {
    pub fn render_element(self) -> AnyElement {
        let clip = &self.entry.clip;
        let raw_source = self.entry.raw_source_label();
        let header_color = theme::app_header_color(raw_source);
        let is_light_header = theme::is_light_background(header_color);
        let header_ink = if is_light_header {
            self.theme.header_ink
        } else {
            self.theme.pill_text
        };
        let header_hover_bg = if is_light_header {
            rgba(0x0000001a)
        } else {
            rgba(0xffffff2e)
        };
        let app_title = self.entry.display_source_label().to_uppercase();
        let border_width = if self.is_selected { 2.0 } else { 1.0 };
        let inner_radius = layout::CARD_RADIUS - border_width;
        let target_val = if self.is_hovered { 1.0_f32 } else { 0.0_f32 };

        let s = crate::ui::i18n::strings();
        let footer = match clip.kind {
            ClipKind::Text => s.history_card_text_stats(clip.content_len),
            ClipKind::Image => {
                let kb = clip.image_size_bytes.unwrap_or(0) / 1024;
                s.history_card_image_stats(kb)
            }
        };

        let content: AnyElement = match clip.kind {
            ClipKind::Image => {
                if let Some(path) = self.entry.image_file.as_ref().filter(|p| p.is_file()) {
                    div()
                        .flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .p(px(6.0))
                        .child(
                            img(path.clone())
                                .size_full()
                                .object_fit(ObjectFit::Contain),
                        )
                        .into_any_element()
                } else {
                    div()
                        .flex()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .text_xs()
                        .text_color(self.theme.text_muted)
                        .child(s.history_card_image_fallback.clone())
                        .into_any_element()
                }
            }
            ClipKind::Text => {
                let preview: String = clip
                    .content
                    .chars()
                    .take(layout::PREVIEW_CHAR_LIMIT)
                    .collect();

                div()
                    .size_full()
                    .overflow_hidden()
                    .px(px(10.0))
                    .pt(px(10.0))
                    .font_family("monospace")
                    .text_size(px(12.5))
                    .line_height(px(17.0))
                    .text_color(self.theme.text_primary)
                    .whitespace_normal()
                    .child(preview)
                    .into_any_element()
            }
        };

        let is_copied = self.is_copied;
        let actions_visible = self.is_hovered || is_copied;
        let pin_icon = if clip.pinned {
            icons::KEEP_OFF
        } else {
            icons::KEEP
        };
        let copy_icon = if is_copied {
            icons::CHECK
        } else {
            icons::COPY
        };

        let pin_button = header_action_button(
            "clip-pin-btn",
            pin_icon,
            header_ink,
            header_hover_bg,
            actions_visible,
            clip.id.clone(),
            self.on_event.clone(),
            ClipCardEvent::TogglePin,
        );
        let copy_button = header_action_button(
            "clip-copy-btn",
            copy_icon,
            header_ink,
            header_hover_bg,
            actions_visible,
            clip.id.clone(),
            self.on_event.clone(),
            ClipCardEvent::Copy,
        );

        let header_actions = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(2.0))
            .child(pin_button)
            .child(copy_button)
            .with_spring(
                "clip-actions-spring",
                SpringAnimation::new(CARD_HOVER_SPRING).to(if is_copied { 1.0 } else { target_val }),
                move |el, t| {
                    let opacity = if is_copied { 1.0 } else { t.clamp(0.0, 1.0) };
                    el.opacity(opacity)
                },
            );

        let header = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(6.0))
            .px(px(10.0))
            .py(px(5.0))
            .rounded_t(px(inner_radius))
            .bg(header_color)
            .child(
                svg()
                    .data(icons::app_icon_svg(self.entry.app_icon))
                    .size(px(14.0))
                    .flex_shrink_0()
                    .text_color(header_ink),
            )
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(11.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(header_ink)
                    .child(app_title),
            )
            .child(header_actions);

        let card_bg = if clip.pinned {
            self.theme.pinned_card_bg
        } else {
            self.theme.card_bg
        };
        let card_fade_top = if clip.pinned {
            self.theme.pinned_card_fade_top
        } else {
            self.theme.card_fade_top
        };
        let card_fade_bottom = if clip.pinned {
            self.theme.pinned_card_fade_bottom
        } else {
            self.theme.card_fade_bottom
        };

        let mut footer_row = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(4.0))
            .px(px(12.0))
            .py(px(6.0))
            .rounded_b(px(inner_radius))
            .bg(card_bg)
            .text_size(px(11.0))
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.theme.text_subtle);

        if clip.pinned {
            footer_row = footer_row.child(
                svg()
                    .data(icons::KEEP)
                    .size(px(13.0))
                    .flex_shrink_0()
                    .text_color(self.theme.pinned_accent),
            );
        }

        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .overflow_hidden()
            .rounded_b(px(inner_radius))
            .bg(card_bg)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .overflow_hidden()
                    .child(content)
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .right_0()
                            .h(px(layout::FOOTER_FADE_HEIGHT))
                            .bg(linear_gradient(
                                180.0,
                                linear_color_stop(card_fade_top, 0.0),
                                linear_color_stop(card_fade_bottom, 1.0),
                            )),
                    ),
            )
            .child(footer_row.child(footer));

        let base_border: Hsla = if self.is_selected {
            header_color
        } else if clip.pinned {
            self.theme.pinned_border.into()
        } else {
            self.theme.border.into()
        };
        let hover_border = if self.is_selected {
            header_color
        } else if clip.pinned {
            self.theme.pinned_accent.into()
        } else {
            header_color.opacity(0.9)
        };
        let soft_shadow: Hsla = self.theme.shadow_soft.into();
        let strong_shadow: Hsla = self.theme.shadow_strong.into();
        let is_selected = self.is_selected;

        let card_visual = div()
            .id("clip-card-visual")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .rounded(px(layout::CARD_RADIUS))
            .bg(card_bg)
            .border(px(border_width))
            .active(|style| style.top(px(0.5)).opacity(0.96))
            .child(header)
            .child(body)
            .with_spring(
                "clip-card-spring",
                SpringAnimation::new(CARD_HOVER_SPRING).to(target_val),
                move |el, t| {
                    let t_clamped = t.clamp(0.0, 1.0);
                    let lift = if is_selected {
                        -2.0 - 2.0 * t
                    } else {
                        -4.0 * t
                    };
                    let drop_y = if is_selected {
                        6.0 + 3.0 * t_clamped
                    } else {
                        2.0 + 6.0 * t_clamped
                    };
                    let drop_blur = if is_selected {
                        14.0 + 6.0 * t_clamped
                    } else {
                        8.0 + 10.0 * t_clamped
                    };
                    let drop_color = if is_selected {
                        strong_shadow
                    } else {
                        theme::lerp_hsla(soft_shadow, strong_shadow, t_clamped)
                    };
                    let glow_alpha = if is_selected {
                        0.35 + 0.25 * t_clamped
                    } else {
                        0.28 * t_clamped
                    };

                    el.top(px(lift))
                        .border_color(theme::lerp_hsla(base_border, hover_border, t_clamped))
                        .shadow(vec![
                            BoxShadow::new(px(0.0), px(drop_y), drop_color)
                                .blur_radius(px(drop_blur)),
                            BoxShadow::new(px(0.0), px(0.0), header_color.opacity(glow_alpha))
                                .blur_radius(px(6.0 + 4.0 * t_clamped)),
                        ])
                },
            );

        let clip_id = clip.id.clone();
        let click_clip_id = clip_id.clone();
        let context_clip_id = clip_id.clone();
        let clip_kind = clip.kind;
        let on_hover = self.on_event.clone();
        let on_click = self.on_event.clone();
        let on_context_menu = self.on_event;

        // Key the slot by clip ID (not list index) so GPUI re-evaluates hover state
        // when reordering or shifting swaps a different clip under a stationary pointer.
        let slot_id = (
            ElementId::from("clip-card-slot"),
            SharedString::from(clip_id.0.clone()),
        );
        // Keep the hover hitbox stationary so lifting the inner card never flickers at the bottom edge.
        div()
            .id(slot_id)
            .w(px(layout::CARD_WIDTH))
            .h_full()
            .flex_shrink_0()
            .cursor_pointer()
            .on_hover(move |hovered, window, cx| {
                on_hover(ClipCardEvent::Hover(clip_id.clone(), *hovered), window, cx);
            })
            .on_click(move |_event, window, cx| {
                on_click(ClipCardEvent::Click(click_clip_id.clone()), window, cx);
            })
            .on_mouse_down(MouseButton::Right, move |event, window, cx| {
                cx.stop_propagation();
                on_context_menu(
                    ClipCardEvent::ContextMenu(
                        context_clip_id.clone(),
                        clip_kind,
                        event.position,
                    ),
                    window,
                    cx,
                );
            })
            .child(card_visual)
            .into_any_element()
    }
}

#[allow(clippy::too_many_arguments)]
fn header_action_button(
    id: &'static str,
    icon: &'static [u8],
    ink: gpui::Rgba,
    hover_bg: gpui::Rgba,
    interactive: bool,
    clip_id: ClipId,
    on_event: ClipCardEventCallback,
    event_fn: fn(ClipId) -> ClipCardEvent,
) -> AnyElement {
    let mut btn = div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .w(px(20.0))
        .h(px(20.0))
        .rounded_md()
        .child(svg().data(icon).size(px(13.0)).text_color(ink));

    // Only intercept clicks while visible so hidden slots pass through as card paste clicks.
    if interactive {
        btn = btn
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                cx.stop_propagation();
            })
            .on_click(move |_event, window, cx| {
                cx.stop_propagation();
                on_event(event_fn(clip_id.clone()), window, cx);
            });
    }

    btn.into_any_element()
}

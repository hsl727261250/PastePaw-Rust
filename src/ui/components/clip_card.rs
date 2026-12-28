use gpui::{AnyElement, div, prelude::*, px};

use crate::domain::clip::{ClipKind, ClipSummary};
use crate::ui::layout;
use crate::ui::theme::ThemeTokens;

/// Minimal clip card: type badge (Text / Image), preview, footer stats, and action hints.
pub struct ClipCard<'a> {
    pub clip: &'a ClipSummary,
    pub is_selected: bool,
    pub theme: ThemeTokens,
}

impl<'a> ClipCard<'a> {
    pub fn render_element(self) -> AnyElement {
        let kind_label = match self.clip.kind {
            ClipKind::Text => "TEXT",
            ClipKind::Image => "IMAGE",
        };
        let footer = match self.clip.kind {
            ClipKind::Text => format!("{} chars", self.clip.content_len),
            ClipKind::Image => {
                let kb = self.clip.image_size_bytes.unwrap_or(0) / 1024;
                format!("{kb} KB")
            }
        };

        div()
            .flex()
            .flex_col()
            .w(px(layout::CARD_WIDTH))
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .rounded_lg()
            .border_1()
            .border_color(if self.is_selected {
                self.theme.accent
            } else {
                self.theme.border
            })
            .bg(self.theme.surface)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(10.0))
                    .py(px(6.0))
                    .border_b_1()
                    .border_color(self.theme.border)
                    .child(
                        div()
                            .text_xs()
                            .text_color(self.theme.text_muted)
                            .child(kind_label),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(self.theme.text_muted)
                            .child("Paste · AI · Del"),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .p(px(10.0))
                    .overflow_hidden()
                    .text_sm()
                    .text_color(self.theme.text_primary)
                    .child(self.clip.preview.clone()),
            )
            .child(
                div()
                    .px(px(10.0))
                    .py(px(6.0))
                    .text_xs()
                    .text_color(self.theme.text_muted)
                    .child(footer),
            )
            .into_any_element()
    }
}

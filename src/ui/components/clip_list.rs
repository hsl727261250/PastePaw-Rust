use gpui::{AnyElement, div, prelude::*, px};

use crate::domain::clip::{ClipId, ClipSummary};
use crate::ui::components::clip_card::ClipCard;
use crate::ui::layout;
use crate::ui::theme::ThemeTokens;

/// Horizontal scrollable clip strip with loading and empty states.
pub struct ClipList<'a> {
    pub clips: &'a [ClipSummary],
    pub selected_clip_id: Option<&'a ClipId>,
    pub is_loading: bool,
    pub theme: ThemeTokens,
}

impl<'a> ClipList<'a> {
    pub fn render_element(self) -> AnyElement {
        if self.is_loading && self.clips.is_empty() {
            return div()
                .flex()
                .size_full()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(self.theme.text_muted)
                .child("Loading clips...")
                .into_any_element();
        }

        if self.clips.is_empty() {
            return div()
                .flex()
                .flex_col()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .child(
                    div()
                        .text_base()
                        .text_color(self.theme.text_primary)
                        .child("No clipboard history yet"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(self.theme.text_muted)
                        .child("Copy text or images to start capturing."),
                )
                .into_any_element();
        }

        let mut row = div()
            .flex()
            .size_full()
            .items_center()
            .gap(px(layout::CARD_GAP))
            .px(px(layout::SIDE_PADDING))
            .py(px(layout::CARD_VERTICAL_PADDING));

        for clip in self.clips {
            let is_selected = self.selected_clip_id == Some(&clip.id);
            row = row.child(
                ClipCard {
                    clip,
                    is_selected,
                    theme: self.theme,
                }
                .render_element(),
            );
        }

        row.into_any_element()
    }
}

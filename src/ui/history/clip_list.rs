use gpui::{AnyElement, ScrollHandle, div, prelude::*, px};

use crate::ui::history::clip_card::{
    ClipCard, ClipClickCallback, ClipContextMenuCallback, ClipCopyCallback, ClipHoverCallback,
};
use crate::ui::history::demo::{ClipId, DisplayClip};
use crate::ui::shared::layout;
use crate::ui::shared::theme::ThemeTokens;

/// Horizontal scrollable clip strip with loading and empty states.
pub struct ClipList<'a> {
    pub clips: &'a [DisplayClip],
    pub selected_clip_id: Option<&'a ClipId>,
    pub hovered_clip_id: Option<&'a ClipId>,
    pub copied_clip_id: Option<&'a ClipId>,
    pub on_hover: ClipHoverCallback,
    pub on_click: ClipClickCallback,
    pub on_copy: ClipCopyCallback,
    pub on_context_menu: ClipContextMenuCallback,
    pub is_loading: bool,
    pub scroll_handle: &'a ScrollHandle,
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
                        .child("No clips yet"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(self.theme.text_muted)
                        .child("Copy something to your clipboard and it will appear here."),
                )
                .into_any_element();
        }

        let mut row = div()
            .id("clip-list-scroll")
            .flex()
            .size_full()
            .items_center()
            .overflow_x_scroll()
            .overflow_y_hidden()
            .track_scroll(self.scroll_handle)
            .gap(px(layout::CARD_GAP))
            .px(px(layout::SIDE_PADDING))
            .pt(px(layout::CARD_VERTICAL_PADDING + 2.0))
            .pb(px(layout::CARD_VERTICAL_PADDING + 4.0));

        for (index, clip) in self.clips.iter().enumerate() {
            let is_selected = self.selected_clip_id == Some(&clip.summary.id);
            let is_hovered = self.hovered_clip_id == Some(&clip.summary.id);
            let is_copied = self.copied_clip_id == Some(&clip.summary.id);
            row = row.child(
                ClipCard {
                    index,
                    clip,
                    is_selected,
                    is_hovered,
                    is_copied,
                    on_hover: self.on_hover.clone(),
                    on_click: self.on_click.clone(),
                    on_copy: self.on_copy.clone(),
                    on_context_menu: self.on_context_menu.clone(),
                    theme: self.theme,
                }
                .render_element(),
            );
        }

        row.into_any_element()
    }
}

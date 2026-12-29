use gpui::{AnyElement, ScrollHandle, div, prelude::*, px};

use crate::core::ClipId;
use crate::ui::history::clip_card::{
    ClipCard, ClipClickCallback, ClipContextMenuCallback, ClipCopyCallback, ClipEntry,
    ClipHoverCallback,
};
use crate::ui::shared::layout;
use crate::ui::shared::theme::ThemeTokens;

/// Contextual message shown when the clip strip has no items to render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyState {
    Default,
    Folder,
    Search,
    LoadError,
}

impl EmptyState {
    fn copy(self) -> (&'static str, &'static str) {
        match self {
            Self::Default => (
                "No clips yet",
                "Copy something to your clipboard and it will appear here.",
            ),
            Self::Folder => (
                "No clips in this folder",
                "This folder currently has no saved clips.",
            ),
            Self::Search => ("No matching clips", "Try a different search query."),
            Self::LoadError => (
                "Failed to load folder",
                "Check stderr logs for details.",
            ),
        }
    }
}

/// Horizontal scrollable clip strip with empty and error states.
pub struct ClipList<'a> {
    pub clips: &'a [ClipEntry],
    pub selected_clip_id: Option<&'a ClipId>,
    pub hovered_clip_id: Option<&'a ClipId>,
    pub copied_clip_id: Option<&'a ClipId>,
    pub on_hover: ClipHoverCallback,
    pub on_click: ClipClickCallback,
    pub on_copy: ClipCopyCallback,
    pub on_context_menu: ClipContextMenuCallback,
    pub empty_state: EmptyState,
    pub scroll_handle: &'a ScrollHandle,
    pub theme: ThemeTokens,
}

impl<'a> ClipList<'a> {
    pub fn render_element(self) -> AnyElement {
        if self.clips.is_empty() {
            let (heading, subtitle) = self.empty_state.copy();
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
                        .child(heading),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(self.theme.text_muted)
                        .child(subtitle),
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

        for (index, entry) in self.clips.iter().enumerate() {
            let is_selected = self.selected_clip_id == Some(&entry.clip.id);
            let is_hovered = self.hovered_clip_id == Some(&entry.clip.id);
            let is_copied = self.copied_clip_id == Some(&entry.clip.id);
            row = row.child(
                ClipCard {
                    index,
                    entry,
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

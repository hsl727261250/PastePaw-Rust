use gpui::{AnyElement, ScrollEvent, ScrollHandle, div, point, prelude::*, px};

use crate::core::ClipId;
use crate::ui::history::clip_card::{ClipCard, ClipCardEventCallback, ClipEntry};
use crate::ui::shared::layout;
use crate::ui::shared::theme::ThemeTokens;

/// Compute the next selected clip index when moving left/right without wrapping.
fn clamped_selection_index(current: Option<usize>, delta: isize, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = len - 1;
    let next = match current {
        Some(idx) => (idx as isize + delta).clamp(0, last as isize) as usize,
        None if delta >= 0 => 0,
        None => last,
    };
    Some(next)
}

/// Choose the fallback clip ID after removing the item at `removed_index`.
fn selection_after_removal(entries: &[ClipEntry], removed_index: usize) -> Option<ClipId> {
    if entries.is_empty() {
        return None;
    }
    let idx = removed_index.min(entries.len() - 1);
    Some(entries[idx].clip.id.clone())
}

/// Contextual message shown when the clip strip has no items to render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyState {
    Default,
    Folder,
    Search,
    LoadError,
}

impl EmptyState {
    fn copy(self) -> (gpui::SharedString, gpui::SharedString) {
        let s = crate::ui::i18n::strings();
        match self {
            Self::Default => (
                s.history_empty_default_heading.clone(),
                s.history_empty_default_subtitle.clone(),
            ),
            Self::Folder => (
                s.history_empty_folder_heading.clone(),
                s.history_empty_folder_subtitle.clone(),
            ),
            Self::Search => (
                s.history_empty_search_heading.clone(),
                s.history_empty_search_subtitle.clone(),
            ),
            Self::LoadError => (
                s.history_empty_load_error_heading.clone(),
                s.history_empty_load_error_subtitle.clone(),
            ),
        }
    }
}

/// Selection, horizontal scroll, and display snapshot state for the clip strip.
pub struct ClipListState {
    pub clips: Vec<ClipEntry>,
    pub selected_clip_id: Option<ClipId>,
    empty_state: EmptyState,
    scroll_handle: ScrollHandle,
}

impl ClipListState {
    pub fn new() -> Self {
        Self {
            clips: Vec::new(),
            selected_clip_id: None,
            empty_state: EmptyState::Default,
            scroll_handle: ScrollHandle::new(),
        }
    }

    pub fn set_clips(
        &mut self,
        clips: Vec<ClipEntry>,
        empty_state: EmptyState,
        preferred_index: Option<usize>,
    ) {
        self.clips = clips;
        self.empty_state = empty_state;

        if let Some(index) = preferred_index {
            self.selected_clip_id = selection_after_removal(&self.clips, index);
        } else if self
            .selected_clip_id
            .as_ref()
            .is_some_and(|id| self.clips.iter().any(|entry| &entry.clip.id == id))
        {
            // Keep existing selection.
        } else {
            self.selected_clip_id = self.clips.first().map(|entry| entry.clip.id.clone());
        }
    }

    pub fn find(&self, clip_id: &ClipId) -> Option<&ClipEntry> {
        self.clips.iter().find(|entry| &entry.clip.id == clip_id)
    }

    pub fn index_of(&self, clip_id: &ClipId) -> Option<usize> {
        self.clips.iter().position(|entry| &entry.clip.id == clip_id)
    }

    pub fn clear_selection(&mut self) {
        self.selected_clip_id = None;
    }

    pub fn reset_scroll(&self) {
        self.scroll_handle.set_offset(point(px(0.0), px(0.0)));
    }

    fn scroll_clip_into_view(&self, index: usize) {
        let max_x = self.scroll_handle.max_offset().x;
        if max_x <= px(0.0) {
            return;
        }
        let Some(item_bounds) = self.scroll_handle.bounds_for_item(index) else {
            self.scroll_handle.scroll_to_item(index);
            return;
        };
        let view_bounds = self.scroll_handle.bounds();
        let pad = px(layout::SIDE_PADDING);
        let current = self.scroll_handle.offset();
        let screen_left = item_bounds.left() + current.x;
        let screen_right = item_bounds.right() + current.x;
        let next_x = if screen_left < view_bounds.left() + pad {
            current.x + (view_bounds.left() + pad - screen_left)
        } else if screen_right > view_bounds.right() - pad {
            current.x - (screen_right - (view_bounds.right() - pad))
        } else {
            current.x
        }
        .clamp(-max_x, px(0.0));
        if next_x != current.x {
            self.scroll_handle.set_offset(point(next_x, current.y));
        }
    }

    /// Move selection left/right without wrapping and scroll the chosen card into view.
    /// Returns `true` if `selected_clip_id` changed.
    pub fn move_selection(&mut self, delta: isize) -> bool {
        let current = self
            .selected_clip_id
            .as_ref()
            .and_then(|selected| self.index_of(selected));
        let Some(next_index) = clamped_selection_index(current, delta, self.clips.len()) else {
            return false;
        };
        let next_id = self.clips[next_index].clip.id.clone();
        let changed = self.selected_clip_id.as_ref() != Some(&next_id);
        if changed {
            self.selected_clip_id = Some(next_id);
        }
        self.scroll_clip_into_view(next_index);
        changed
    }

    /// Translate vertical mouse-wheel deltas into horizontal clip-strip scrolling.
    /// Returns `true` if the scroll offset changed.
    pub fn handle_scroll_wheel(&self, event: &ScrollEvent) -> bool {
        let delta = event.delta.pixel_delta(px(layout::SCROLL_WHEEL_LINE_PX));
        // Let GPUI's native horizontal overflow scrolling handle trackpad horizontal swipes.
        if delta.y.abs() <= delta.x.abs() || delta.y == px(0.0) {
            return false;
        }

        let max_x = self.scroll_handle.max_offset().x;
        if max_x <= px(0.0) {
            return false;
        }

        let current = self.scroll_handle.offset();
        let next_x = (current.x + delta.y).clamp(-max_x, px(0.0));
        if next_x != current.x {
            self.scroll_handle.set_offset(point(next_x, current.y));
            true
        } else {
            false
        }
    }
}

impl Default for ClipListState {
    fn default() -> Self {
        Self::new()
    }
}

/// Horizontal scrollable clip strip with empty and error states.
pub struct ClipList<'a> {
    pub state: &'a ClipListState,
    pub hovered_clip_id: Option<&'a ClipId>,
    pub copied_clip_id: Option<&'a ClipId>,
    pub on_event: ClipCardEventCallback,
    pub theme: ThemeTokens,
}

impl<'a> ClipList<'a> {
    pub fn render_element(self) -> AnyElement {
        if self.state.clips.is_empty() {
            let (heading, subtitle) = self.state.empty_state.copy();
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
            .track_scroll(&self.state.scroll_handle)
            .gap(px(layout::CARD_GAP))
            .px(px(layout::SIDE_PADDING))
            .pt(px(layout::CARD_VERTICAL_PADDING + 2.0))
            .pb(px(layout::CARD_VERTICAL_PADDING + 4.0));

        for (index, entry) in self.state.clips.iter().enumerate() {
            let is_selected = self.state.selected_clip_id.as_ref() == Some(&entry.clip.id);
            let is_hovered = self.hovered_clip_id == Some(&entry.clip.id);
            let is_copied = self.copied_clip_id == Some(&entry.clip.id);
            row = row.child(
                ClipCard {
                    index,
                    entry,
                    is_selected,
                    is_hovered,
                    is_copied,
                    on_event: self.on_event.clone(),
                    theme: self.theme,
                }
                .render_element(),
            );
        }

        row.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Clip, TimestampMs};
    use crate::ui::shared::icons;

    fn test_entry(text: &str) -> ClipEntry {
        ClipEntry {
            clip: Clip::new_text(text.to_string(), "Code".to_string(), TimestampMs(1)),
            image_file: None,
            app_icon: icons::AppIcon::Code,
        }
    }

    #[test]
    fn clamped_selection_index_stops_at_boundaries() {
        assert_eq!(clamped_selection_index(Some(0), -1, 3), Some(0));
        assert_eq!(clamped_selection_index(Some(0), 1, 3), Some(1));
        assert_eq!(clamped_selection_index(Some(2), 1, 3), Some(2));
        assert_eq!(clamped_selection_index(Some(2), -1, 3), Some(1));
        assert_eq!(clamped_selection_index(None, 1, 3), Some(0));
        assert_eq!(clamped_selection_index(None, -1, 3), Some(2));
        assert_eq!(clamped_selection_index(Some(0), 1, 0), None);
    }

    #[test]
    fn selection_after_removal_picks_neighbor_or_none() {
        let entries = vec![test_entry("a"), test_entry("b")];
        assert_eq!(
            selection_after_removal(&entries, 0),
            Some(entries[0].clip.id.clone())
        );
        assert_eq!(
            selection_after_removal(&entries, 5),
            Some(entries[1].clip.id.clone())
        );
        assert_eq!(selection_after_removal(&[], 0), None);
    }
}

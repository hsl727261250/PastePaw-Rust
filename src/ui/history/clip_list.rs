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

fn card_stride() -> f32 {
    layout::CARD_WIDTH + layout::CARD_GAP
}

fn content_width(len: usize) -> f32 {
    if len == 0 {
        0.0
    } else {
        layout::SIDE_PADDING * 2.0 + len as f32 * card_stride() - layout::CARD_GAP
    }
}

/// Compute the 3-screen page-aligned render window (`prev + current + next`).
/// Keeping the rendered range aligned to `per_screen` buckets avoids rebuilding
/// elements while scrolling within a single screen.
fn visible_range(len: usize, scroll_x: f32, viewport_width: f32) -> std::ops::Range<usize> {
    if len == 0 {
        return 0..0;
    }
    let stride = card_stride();
    let per_screen = ((viewport_width.max(0.0) + layout::CARD_GAP) / stride)
        .ceil()
        .max(1.0) as usize
        + 1;
    let first_visible = (((scroll_x.max(0.0) - layout::SIDE_PADDING) / stride)
        .floor()
        .max(0.0) as usize)
        .min(len - 1);
    let page = first_visible / per_screen;
    let start = page.saturating_sub(1).saturating_mul(per_screen);
    let end = page.saturating_add(2).saturating_mul(per_screen).min(len);
    start..end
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
    Group,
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
            Self::Group => (
                s.history_empty_group_heading.clone(),
                s.history_empty_group_subtitle.clone(),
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
        let view_width = f32::from(self.scroll_handle.bounds().size.width);
        if view_width <= 0.0 || self.clips.is_empty() {
            return;
        }
        let max_x = (content_width(self.clips.len()) - view_width).max(0.0);
        if max_x <= 0.0 {
            return;
        }
        let pad = layout::SIDE_PADDING;
        let item_left = pad + index as f32 * card_stride();
        let item_right = item_left + layout::CARD_WIDTH;
        let current = self.scroll_handle.offset();
        let current_x = f32::from(current.x);
        let screen_left = item_left + current_x;
        let screen_right = item_right + current_x;
        let next_x = if screen_left < pad {
            current_x + (pad - screen_left)
        } else if screen_right > view_width - pad {
            current_x - (screen_right - (view_width - pad))
        } else {
            current_x
        }
        .clamp(-max_x, 0.0);
        if next_x != current_x {
            self.scroll_handle.set_offset(point(px(next_x), current.y));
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
    pub viewport_width: f32,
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

        let len = self.state.clips.len();
        let bounds_width = f32::from(self.state.scroll_handle.bounds().size.width);
        let viewport_width = if bounds_width > 0.0 {
            bounds_width
        } else {
            self.viewport_width
        };
        let scroll_x = (-f32::from(self.state.scroll_handle.offset().x)).max(0.0);
        let range = visible_range(len, scroll_x, viewport_width);
        let stride = card_stride();
        let left_spacer_width = range.start as f32 * stride;
        let right_spacer_width = (len - range.end) as f32 * stride;

        let mut visible_row = div()
            .flex()
            .h_full()
            .items_center()
            .flex_shrink_0()
            .gap(px(layout::CARD_GAP));

        for index in range.clone() {
            let entry = &self.state.clips[index];
            let is_selected = self.state.selected_clip_id.as_ref() == Some(&entry.clip.id);
            let is_hovered = self.hovered_clip_id == Some(&entry.clip.id);
            let is_copied = self.copied_clip_id == Some(&entry.clip.id);
            visible_row = visible_row.child(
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

        let mut track = div()
            .id("clip-list-scroll")
            .flex()
            .size_full()
            .items_center()
            .overflow_x_scroll()
            .overflow_y_hidden()
            .track_scroll(&self.state.scroll_handle)
            .px(px(layout::SIDE_PADDING))
            .pt(px(layout::CARD_VERTICAL_PADDING + 2.0))
            .pb(px(layout::CARD_VERTICAL_PADDING + 4.0));

        if left_spacer_width > 0.0 {
            track = track.child(div().w(px(left_spacer_width)).h_full().flex_shrink_0());
        }
        track = track.child(visible_row);
        if right_spacer_width > 0.0 {
            track = track.child(div().w(px(right_spacer_width)).h_full().flex_shrink_0());
        }

        track.into_any_element()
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

    #[test]
    fn visible_range_uses_three_screen_buckets() {
        // 1991px viewport -> per_screen = ceil((1991 + 16) / 226) + 1 = 10
        assert_eq!(visible_range(0, 0.0, 1991.0), 0..0);
        assert_eq!(visible_range(5, 0.0, 1991.0), 0..5);

        // Page 0 renders current + next screen (0..20) and stays stable within the page.
        assert_eq!(visible_range(1000, 0.0, 1991.0), 0..20);
        assert_eq!(
            visible_range(1000, layout::SIDE_PADDING + 9.0 * card_stride(), 1991.0),
            0..20
        );

        // Page 1 renders prev + current + next (0..30); Page 3 renders 20..50.
        assert_eq!(
            visible_range(1000, layout::SIDE_PADDING + 10.0 * card_stride(), 1991.0),
            0..30
        );
        assert_eq!(
            visible_range(1000, layout::SIDE_PADDING + 35.0 * card_stride(), 1991.0),
            20..50
        );

        // Tail and overshoot offsets stay clamped inside len.
        assert_eq!(
            visible_range(1000, layout::SIDE_PADDING + 995.0 * card_stride(), 1991.0),
            980..1000
        );
        assert_eq!(visible_range(1000, 999_999.0, 1991.0), 980..1000);
    }

    #[test]
    fn content_width_matches_spacer_plus_visible_row() {
        let len = 1000;
        let stride = card_stride();
        let range = visible_range(len, layout::SIDE_PADDING + 35.0 * stride, 1991.0);
        let left = range.start as f32 * stride;
        let visible = (range.end - range.start) as f32 * stride - layout::CARD_GAP;
        let right = (len - range.end) as f32 * stride;
        assert_eq!(
            layout::SIDE_PADDING * 2.0 + left + visible + right,
            content_width(len)
        );
        assert_eq!(content_width(0), 0.0);
    }
}

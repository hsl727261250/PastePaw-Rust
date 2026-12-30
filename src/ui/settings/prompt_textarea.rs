//! Minimal reusable multi-line textarea with soft wrapping, scrolling, and UTF-16 IME support.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, GlobalElementId, Hsla, KeyDownEvent, LayoutId,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    ScrollEvent, SharedString, Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle,
    Window, WrappedLine, div, fill, point, prelude::*, px, relative, size,
};

use crate::core::clipboard::{self, ReadOutcome, WriteOutcome};
use crate::ui::shared::theme::ThemeTokens;

const LINE_HEIGHT_PX: f32 = 19.0;
const SCROLL_WHEEL_LINE_PX: f32 = 24.0;

struct LineLayoutEntry {
    byte_start: usize,
    y_offset: Pixels,
    height: Pixels,
    wrapped: WrappedLine,
}

/// Multi-line prompt input with soft wrapping, vertical scroll, and IME support.
pub struct PromptTextarea {
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_lines: Vec<LineLayoutEntry>,
    last_bounds: Option<Bounds<Pixels>>,
    last_content_height: Pixels,
    scroll_y: Pixels,
    is_selecting: bool,
    theme: ThemeTokens,
}

impl PromptTextarea {
    pub fn new(
        placeholder: impl Into<SharedString>,
        theme: ThemeTokens,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            content: "".into(),
            placeholder: placeholder.into(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_lines: Vec::new(),
            last_bounds: None,
            last_content_height: px(LINE_HEIGHT_PX),
            scroll_y: px(0.0),
            is_selecting: false,
            theme,
        }
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.placeholder = placeholder.into();
        cx.notify();
    }

    pub fn set_theme(&mut self, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        let clamped = offset.min(self.content.len());
        self.selected_range = clamped..clamped;
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        let clamped = offset.min(self.content.len());
        if self.selection_reversed {
            self.selected_range.start = clamped;
        } else {
            self.selected_range.end = clamped;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_all_text(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = 0..self.content.len();
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .char_indices()
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .char_indices()
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn caret_position_in_content(&self, offset: usize) -> Point<Pixels> {
        let line_height = px(LINE_HEIGHT_PX);
        for entry in &self.last_lines {
            let line_end = entry.byte_start + entry.wrapped.len();
            if offset >= entry.byte_start && offset <= line_end {
                let local = offset - entry.byte_start;
                let pos = entry
                    .wrapped
                    .position_for_index(local, line_height)
                    .unwrap_or(point(px(0.0), px(0.0)));
                return point(pos.x, entry.y_offset + pos.y);
            }
        }
        point(px(0.0), px(0.0))
    }

    fn index_for_local_point(&self, local: Point<Pixels>) -> usize {
        if self.content.is_empty() || self.last_lines.is_empty() {
            return 0;
        }
        let line_height = px(LINE_HEIGHT_PX);
        let y = local.y + self.scroll_y;
        if y < px(0.0) {
            return 0;
        }
        for entry in &self.last_lines {
            if y < entry.y_offset + entry.height {
                let line_pos = point(local.x.max(px(0.0)), (y - entry.y_offset).max(px(0.0)));
                let local_idx = match entry
                    .wrapped
                    .closest_index_for_position(line_pos, line_height)
                {
                    Ok(idx) | Err(idx) => idx,
                };
                return (entry.byte_start + local_idx).min(self.content.len());
            }
        }
        self.content.len()
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        let Some(bounds) = self.last_bounds.as_ref() else {
            return 0;
        };
        let local = point(position.x - bounds.left(), position.y - bounds.top());
        self.index_for_local_point(local)
    }

    fn move_vertical(&mut self, delta_rows: i32, select: bool, window: &Window, cx: &mut Context<Self>) {
        if self.last_lines.is_empty() {
            return;
        }
        let line_height = px(LINE_HEIGHT_PX);
        let current = self.caret_position_in_content(self.cursor_offset());
        let target_y = (current.y + line_height * delta_rows as f32 + px(2.0)).max(px(0.0));
        let target_idx = self.index_for_local_point(point(current.x, target_y - self.scroll_y));
        if select {
            self.select_to(target_idx, window, cx);
        } else {
            self.move_to(target_idx, window, cx);
        }
    }

    fn line_start_for(&self, offset: usize) -> usize {
        self.content[..offset]
            .rfind('\n')
            .map(|idx| idx + 1)
            .unwrap_or(0)
    }

    fn line_end_for(&self, offset: usize) -> usize {
        self.content[offset..]
            .find('\n')
            .map(|rel| offset + rel)
            .unwrap_or(self.content.len())
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        self.focus_handle.focus(window, cx);
        self.is_selecting = true;
        window.request_virtual_keyboard();
        let idx = self.index_for_mouse_position(event.position);
        if event.modifiers.shift {
            self.select_to(idx, window, cx);
        } else {
            self.move_to(idx, window, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _cx: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            let idx = self.index_for_mouse_position(event.position);
            self.select_to(idx, window, cx);
        }
    }

    fn on_scroll(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(bounds) = self.last_bounds else {
            return;
        };
        let max_scroll = (self.last_content_height - bounds.size.height).max(px(0.0));
        if max_scroll <= px(0.0) {
            return;
        }
        let delta_y = event.delta.pixel_delta(px(SCROLL_WHEEL_LINE_PX)).y;
        let next = (self.scroll_y - delta_y).clamp(px(0.0), max_scroll);
        if next != self.scroll_y {
            self.scroll_y = next;
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;

        if self.marked_range.is_some()
            && matches!(
                key,
                "enter" | "escape" | "backspace" | "delete" | "left" | "right" | "up" | "down"
            )
        {
            return;
        }

        if modifiers.control || modifiers.platform {
            match key {
                "a" => {
                    self.select_all_text(window, cx);
                    cx.stop_propagation();
                }
                "c" => {
                    if !self.selected_range.is_empty() {
                        let text = self.content[self.selected_range.clone()].to_string();
                        if matches!(clipboard::write_text(&text), WriteOutcome::UseGpui) {
                            clipboard::mark_self_write_text(&text);
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                        }
                    }
                    cx.stop_propagation();
                }
                "x" => {
                    if !self.selected_range.is_empty() {
                        let text = self.content[self.selected_range.clone()].to_string();
                        let copied = match clipboard::write_text(&text) {
                            WriteOutcome::Handled(ok) => ok,
                            WriteOutcome::UseGpui => {
                                clipboard::mark_self_write_text(&text);
                                cx.write_to_clipboard(ClipboardItem::new_string(text));
                                true
                            }
                        };
                        if copied {
                            self.replace_text_in_range(None, "", window, cx);
                        }
                    }
                    cx.stop_propagation();
                }
                "v" => {
                    let text = match clipboard::read_text() {
                        ReadOutcome::Handled(text) => text,
                        ReadOutcome::UseGpui => {
                            cx.read_from_clipboard().and_then(|item| item.text())
                        }
                    };
                    if let Some(text) = text {
                        self.replace_text_in_range(None, &text, window, cx);
                    }
                    cx.stop_propagation();
                }
                _ => {}
            }
            return;
        }

        match key {
            "enter" => {
                self.replace_text_in_range(None, "\n", window, cx);
                cx.stop_propagation();
            }
            "backspace" => {
                if self.selected_range.is_empty() {
                    let prev = self.previous_boundary(self.cursor_offset());
                    if prev != self.cursor_offset() {
                        self.select_to(prev, window, cx);
                        self.replace_text_in_range(None, "", window, cx);
                    }
                } else {
                    self.replace_text_in_range(None, "", window, cx);
                }
                cx.stop_propagation();
            }
            "delete" => {
                if self.selected_range.is_empty() {
                    let next = self.next_boundary(self.cursor_offset());
                    if next != self.cursor_offset() {
                        self.select_to(next, window, cx);
                        self.replace_text_in_range(None, "", window, cx);
                    }
                } else {
                    self.replace_text_in_range(None, "", window, cx);
                }
                cx.stop_propagation();
            }
            "left" => {
                if modifiers.shift {
                    self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
                } else if self.selected_range.is_empty() {
                    self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
                } else {
                    self.move_to(self.selected_range.start, window, cx);
                }
                cx.stop_propagation();
            }
            "right" => {
                if modifiers.shift {
                    self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
                } else if self.selected_range.is_empty() {
                    self.move_to(self.next_boundary(self.cursor_offset()), window, cx);
                } else {
                    self.move_to(self.selected_range.end, window, cx);
                }
                cx.stop_propagation();
            }
            "up" => {
                self.move_vertical(-1, modifiers.shift, window, cx);
                cx.stop_propagation();
            }
            "down" => {
                self.move_vertical(1, modifiers.shift, window, cx);
                cx.stop_propagation();
            }
            "home" => {
                let start = self.line_start_for(self.cursor_offset());
                if modifiers.shift {
                    self.select_to(start, window, cx);
                } else {
                    self.move_to(start, window, cx);
                }
                cx.stop_propagation();
            }
            "end" => {
                let end = self.line_end_for(self.cursor_offset());
                if modifiers.shift {
                    self.select_to(end, window, cx);
                } else {
                    self.move_to(end, window, cx);
                }
                cx.stop_propagation();
            }
            _ => {}
        }
    }
}

fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

impl EntityInputHandler for PromptTextarea {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = item.text() {
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cleaned = normalize_newlines(new_text);
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());

        self.content =
            (self.content[..range.start].to_owned() + &cleaned + &self.content[range.end..]).into();
        let caret = range.start + cleaned.len();
        self.selected_range = caret..caret;
        self.selection_reversed = false;
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cleaned = normalize_newlines(new_text);
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());

        self.content =
            (self.content[..range.start].to_owned() + &cleaned + &self.content[range.end..]).into();
        self.marked_range = if cleaned.is_empty() {
            None
        } else {
            Some(range.start..range.start + cleaned.len())
        };
        let insert_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_len_utf16 = cleaned.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|sel| {
                self.range_from_utf16(
                    &(insert_start_utf16 + sel.start.min(inserted_len_utf16)
                        ..insert_start_utf16 + sel.end.min(inserted_len_utf16)),
                )
            })
            .unwrap_or_else(|| {
                let end = range.start + cleaned.len();
                end..end
            });
        self.selection_reversed = false;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let line_height = px(LINE_HEIGHT_PX);
        let start = self.caret_position_in_content(range.start);
        let end = self.caret_position_in_content(range.end);
        Some(Bounds::from_corners(
            point(bounds.left() + start.x, bounds.top() + start.y - self.scroll_y),
            point(
                bounds.left() + end.x,
                bounds.top() + end.y + line_height - self.scroll_y,
            ),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        pt: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let local = self.last_bounds?.localize(&pt)?;
        let utf8_index = self.index_for_local_point(local);
        Some(self.offset_to_utf16(utf8_index))
    }
}

struct TextareaElement {
    input: Entity<PromptTextarea>,
}

struct PrepaintState {
    lines: Vec<LineLayoutEntry>,
    cursor: Option<PaintQuad>,
    selections: Vec<PaintQuad>,
    scroll_y: Pixels,
    content_height: Pixels,
}

impl Element for TextareaElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.input.read(cx);
        let content = input.content.clone();
        let is_empty = content.is_empty();
        let selected_range = input.selected_range.clone();
        let cursor = input.cursor_offset();
        let marked_range = input.marked_range.clone();
        let prev_scroll_y = input.scroll_y;
        let theme = input.theme;
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height = px(LINE_HEIGHT_PX);
        let wrap_width = Some((bounds.size.width - px(2.0)).max(px(40.0)));

        let (display_text, text_color): (SharedString, Hsla) = if is_empty {
            (input.placeholder.clone(), theme.text_muted.into())
        } else {
            (content.clone(), style.color)
        };

        let base_run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if !is_empty
            && let Some(marked) = marked_range
        {
            vec![
                TextRun {
                    len: marked.start,
                    ..base_run.clone()
                },
                TextRun {
                    len: marked.end - marked.start,
                    underline: Some(UnderlineStyle {
                        color: Some(base_run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..base_run.clone()
                },
                TextRun {
                    len: display_text.len() - marked.end,
                    ..base_run
                },
            ]
            .into_iter()
            .filter(|r| r.len > 0)
            .collect()
        } else {
            vec![base_run]
        };

        let wrapped_lines = window
            .text_system()
            .shape_text(display_text.clone(), font_size, &runs, wrap_width, None)
            .unwrap_or_default();

        let mut lines = Vec::with_capacity(wrapped_lines.len());
        let mut y_offset = px(0.0);
        let mut byte_start = 0usize;
        for wrapped in wrapped_lines {
            let line_len = wrapped.len();
            let height = wrapped.size(line_height).height.max(line_height);
            lines.push(LineLayoutEntry {
                byte_start,
                y_offset,
                height,
                wrapped,
            });
            y_offset += height;
            byte_start += line_len + 1;
        }
        let content_height = y_offset.max(line_height);

        let caret_pos = if is_empty {
            point(px(0.0), px(0.0))
        } else {
            lines
                .iter()
                .find(|entry| {
                    cursor >= entry.byte_start && cursor <= entry.byte_start + entry.wrapped.len()
                })
                .map(|entry| {
                    let local = cursor - entry.byte_start;
                    let pos = entry
                        .wrapped
                        .position_for_index(local, line_height)
                        .unwrap_or(point(px(0.0), px(0.0)));
                    point(pos.x, entry.y_offset + pos.y)
                })
                .unwrap_or(point(px(0.0), px(0.0)))
        };

        let max_scroll = (content_height - bounds.size.height).max(px(0.0));
        let mut scroll_y = prev_scroll_y.clamp(px(0.0), max_scroll);
        if caret_pos.y < scroll_y {
            scroll_y = caret_pos.y;
        } else if caret_pos.y + line_height > scroll_y + bounds.size.height {
            scroll_y = (caret_pos.y + line_height - bounds.size.height).clamp(px(0.0), max_scroll);
        }

        let accent: Hsla = theme.accent.into();
        let mut selections = Vec::new();
        let cursor_quad = if selected_range.is_empty() {
            Some(fill(
                Bounds::new(
                    point(
                        bounds.left() + caret_pos.x,
                        bounds.top() + caret_pos.y - scroll_y + px(1.0),
                    ),
                    size(px(1.5), (line_height - px(2.0)).max(px(0.0))),
                ),
                accent,
            ))
        } else if !is_empty {
            let sel_bg = accent.opacity(0.22);
            for entry in &lines {
                let line_end = entry.byte_start + entry.wrapped.len();
                let ov_start = selected_range.start.max(entry.byte_start);
                let ov_end = selected_range.end.min(line_end);
                if ov_start >= ov_end && !(selected_range.start <= entry.byte_start && selected_range.end > line_end) {
                    continue;
                }
                let local_start = ov_start.saturating_sub(entry.byte_start).min(entry.wrapped.len());
                let local_end = ov_end.saturating_sub(entry.byte_start).min(entry.wrapped.len());
                let start_pos = entry
                    .wrapped
                    .position_for_index(local_start, line_height)
                    .unwrap_or(point(px(0.0), px(0.0)));
                let end_pos = entry
                    .wrapped
                    .position_for_index(local_end, line_height)
                    .unwrap_or(start_pos);

                let start_row = (start_pos.y / line_height).round() as usize;
                let end_row = (end_pos.y / line_height).round() as usize;
                for row in start_row..=end_row {
                    let row_y = bounds.top() + entry.y_offset + line_height * row as f32 - scroll_y;
                    let left_x = if row == start_row {
                        bounds.left() + start_pos.x
                    } else {
                        bounds.left()
                    };
                    let right_x = if row == end_row {
                        if ov_start == ov_end {
                            left_x + px(4.0)
                        } else {
                            bounds.left() + end_pos.x
                        }
                    } else {
                        bounds.right()
                    };
                    if right_x > left_x {
                        selections.push(fill(
                            Bounds::from_corners(
                                point(left_x, row_y + px(1.0)),
                                point(right_x, row_y + line_height - px(1.0)),
                            ),
                            sel_bg,
                        ));
                    }
                }
            }
            None
        } else {
            None
        };

        PrepaintState {
            lines,
            cursor: cursor_quad,
            selections,
            scroll_y,
            content_height,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.input.read(cx).focus_handle.clone();
        let line_height = px(LINE_HEIGHT_PX);
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );

        for quad in prepaint.selections.drain(..) {
            window.paint_quad(quad);
        }

        for entry in &prepaint.lines {
            let origin = point(bounds.left(), bounds.top() + entry.y_offset - prepaint.scroll_y);
            let _ = entry
                .wrapped
                .paint(origin, line_height, TextAlign::Left, Some(bounds), window, cx);
        }

        if focus_handle.is_focused(window)
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }

        let lines = std::mem::take(&mut prepaint.lines);
        let scroll_y = prepaint.scroll_y;
        let content_height = prepaint.content_height;
        self.input.update(cx, |input, _cx| {
            input.last_lines = lines;
            input.last_bounds = Some(bounds);
            input.scroll_y = scroll_y;
            input.last_content_height = content_height;
        });
    }
}

impl Focusable for PromptTextarea {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for PromptTextarea {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .overflow_hidden()
            .text_size(px(13.0))
            .line_height(px(LINE_HEIGHT_PX))
            .text_color(self.theme.text_primary)
            .cursor(CursorStyle::IBeam)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll))
            .child(TextareaElement { input: cx.entity() })
    }
}

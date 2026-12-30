//! Minimal reusable single-line text input with UTF-16 IME support (`EntityInputHandler`).

use std::ops::Range;
use std::sync::Arc;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementId, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, FontWeight, GlobalElementId, Hsla, KeyDownEvent,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels,
    Point, ShapedLine, SharedString, Style, TextAlign, TextRun, UTF16Selection, UnderlineStyle,
    Window, div, fill, point, prelude::*, px, relative, size,
};

use crate::core::clipboard::{self, ReadOutcome, WriteOutcome};
use crate::ui::shared::theme::ThemeTokens;

pub type InputTextCallback = Arc<dyn Fn(&str, &mut Window, &mut App) + 'static>;
pub type InputCancelCallback = Arc<dyn Fn(&mut Window, &mut App) + 'static>;

const MASK_CHAR: char = '•';
const MASK_CHAR_LEN: usize = MASK_CHAR.len_utf8();

/// Single-line text input reused by inline search, folder controls, and settings fields.
pub struct TextInput {
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    scroll_x: Pixels,
    is_selecting: bool,
    masked: bool,
    borderless: bool,
    text_color: Option<Hsla>,
    font_weight: Option<FontWeight>,
    auto_width: Option<(Pixels, Pixels)>,
    theme: ThemeTokens,
    on_change: Option<InputTextCallback>,
    on_submit: Option<InputTextCallback>,
    on_cancel: Option<InputCancelCallback>,
}

impl TextInput {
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
            last_layout: None,
            last_bounds: None,
            scroll_x: px(0.0),
            is_selecting: false,
            masked: false,
            borderless: false,
            text_color: None,
            font_weight: None,
            auto_width: None,
            theme,
            on_change: None,
            on_submit: None,
            on_cancel: None,
        }
    }

    pub fn set_callbacks(
        &mut self,
        on_change: Option<InputTextCallback>,
        on_submit: Option<InputTextCallback>,
        on_cancel: Option<InputCancelCallback>,
    ) {
        self.on_change = on_change;
        self.on_submit = on_submit;
        self.on_cancel = on_cancel;
    }

    pub fn set_masked(&mut self, masked: bool, cx: &mut Context<Self>) {
        if self.masked != masked {
            self.masked = masked;
            cx.notify();
        }
    }

    pub fn set_borderless(&mut self, borderless: bool) {
        self.borderless = borderless;
    }

    pub fn set_text_color(&mut self, color: Option<Hsla>) {
        self.text_color = color;
    }

    pub fn set_theme(&mut self, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn set_font_weight(&mut self, weight: Option<FontWeight>) {
        self.font_weight = weight;
    }

    /// Size the input width to its current text (or placeholder), clamped to `(min, max)`.
    pub fn set_auto_width(&mut self, bounds: Option<(Pixels, Pixels)>) {
        self.auto_width = bounds;
    }

    pub fn is_masked(&self) -> bool {
        self.masked
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.placeholder = placeholder.into();
        cx.notify();
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    pub fn set_text(
        &mut self,
        text: impl Into<SharedString>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.into();
        let len = text.len();
        self.content = text;
        self.selected_range = len..len;
        self.selection_reversed = false;
        self.marked_range = None;
        self.scroll_x = px(0.0);
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    pub fn clear(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.set_text("", window, cx);
    }

    pub fn select_all_text(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = 0..self.content.len();
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_handle.focus(window, cx);
    }

    fn emit_change(&self, window: &Window, cx: &mut Context<Self>) {
        if let Some(cb) = self.on_change.clone() {
            let text = self.content.to_string();
            window.defer(cx, move |window, cx| {
                cb(&text, window, cx);
            });
        }
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset;
        } else {
            self.selected_range.end = offset;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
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

    fn content_to_display_offset(&self, offset: usize) -> usize {
        if !self.masked {
            return offset;
        }
        let clamped = offset.min(self.content.len());
        self.content[..clamped].chars().count() * MASK_CHAR_LEN
    }

    fn display_to_content_offset(&self, display_offset: usize) -> usize {
        if !self.masked {
            return display_offset.min(self.content.len());
        }
        let char_idx = display_offset / MASK_CHAR_LEN;
        self.content
            .char_indices()
            .nth(char_idx)
            .map(|(idx, _)| idx)
            .unwrap_or(self.content.len())
    }

    fn display_string(&self) -> SharedString {
        if !self.masked {
            return self.content.clone();
        }
        std::iter::repeat_n(MASK_CHAR, self.content.chars().count())
            .collect::<String>()
            .into()
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return 0;
        };
        if position.y < bounds.top() {
            return 0;
        }
        if position.y > bounds.bottom() {
            return self.content.len();
        }
        let display_idx = line.closest_index_for_x(position.x - bounds.left() + self.scroll_x);
        self.display_to_content_offset(display_idx)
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

    fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;

        // While an IME composition is active, let the input method handle navigation/confirm keys.
        if self.marked_range.is_some()
            && matches!(key, "enter" | "escape" | "backspace" | "delete" | "left" | "right")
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
                    if !self.masked && !self.selected_range.is_empty() {
                        let text = self.content[self.selected_range.clone()].to_string();
                        if matches!(clipboard::write_text(&text), WriteOutcome::UseGpui) {
                            clipboard::mark_self_write_text(&text);
                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                        }
                    }
                    cx.stop_propagation();
                }
                "x" => {
                    if !self.masked && !self.selected_range.is_empty() {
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
                        let single_line = sanitize_single_line(&text);
                        self.replace_text_in_range(None, &single_line, window, cx);
                    }
                    cx.stop_propagation();
                }
                _ => {}
            }
            return;
        }

        match key {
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
            "home" => {
                if modifiers.shift {
                    self.select_to(0, window, cx);
                } else {
                    self.move_to(0, window, cx);
                }
                cx.stop_propagation();
            }
            "end" => {
                let end = self.content.len();
                if modifiers.shift {
                    self.select_to(end, window, cx);
                } else {
                    self.move_to(end, window, cx);
                }
                cx.stop_propagation();
            }
            "enter" => {
                // Defer callback so handlers can safely update this `TextInput` without re-entrancy.
                if let Some(cb) = self.on_submit.clone() {
                    let text = self.content.to_string();
                    window.defer(cx, move |window, cx| {
                        cb(&text, window, cx);
                    });
                }
                cx.stop_propagation();
            }
            "escape" => {
                if let Some(cb) = self.on_cancel.clone() {
                    window.defer(cx, move |window, cx| {
                        cb(window, cx);
                    });
                }
                cx.stop_propagation();
            }
            _ => {}
        }
    }
}

fn sanitize_single_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

impl EntityInputHandler for TextInput {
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
            let single_line = sanitize_single_line(&text);
            self.replace_text_in_range(None, &single_line, window, cx);
        }
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cleaned = sanitize_single_line(new_text);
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
        self.emit_change(window, cx);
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
        let cleaned = sanitize_single_line(new_text);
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
        self.emit_change(window, cx);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let last_layout = self.last_layout.as_ref()?;
        let range = self.range_from_utf16(&range_utf16);
        let disp_start = self.content_to_display_offset(range.start);
        let disp_end = self.content_to_display_offset(range.end);
        if disp_end > last_layout.text.len() {
            return None;
        }
        Some(Bounds::from_corners(
            point(
                bounds.left() + last_layout.x_for_index(disp_start) - self.scroll_x,
                bounds.top(),
            ),
            point(
                bounds.left() + last_layout.x_for_index(disp_end) - self.scroll_x,
                bounds.bottom(),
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
        let line_point = self.last_bounds?.localize(&pt)?;
        let last_layout = self.last_layout.as_ref()?;
        let display_idx = last_layout.closest_index_for_x(line_point.x + self.scroll_x);
        let utf8_index = self.display_to_content_offset(display_idx);
        Some(self.offset_to_utf16(utf8_index))
    }
}

struct TextElement {
    input: Entity<TextInput>,
}

struct PrepaintState {
    line: Option<ShapedLine>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
    scroll_x: Pixels,
}

impl Element for TextElement {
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
        if let Some((min_w, max_w)) = self.input.read(cx).auto_width {
            let input = self.input.read(cx);
            let display_text = if input.content.is_empty() {
                input.placeholder.clone()
            } else {
                input.display_string()
            };
            let text_style = window.text_style();
            let font_size = text_style.font_size.to_pixels(window.rem_size());
            let run = TextRun {
                len: display_text.len(),
                font: text_style.font(),
                color: text_style.color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let width = window
                .text_system()
                .shape_line(display_text, font_size, &[run], None)
                .width;
            style.size.width = (width + px(2.0)).clamp(min_w, max_w).into();
        } else {
            style.size.width = relative(1.0).into();
        }
        style.size.height = window.line_height().into();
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
        let has_content = !input.content.is_empty();
        let display_content = input.display_string();
        let disp_sel_start = input.content_to_display_offset(input.selected_range.start);
        let disp_sel_end = input.content_to_display_offset(input.selected_range.end);
        let disp_cursor = input.content_to_display_offset(input.cursor_offset());
        let disp_marked = input.marked_range.as_ref().map(|r| {
            input.content_to_display_offset(r.start)..input.content_to_display_offset(r.end)
        });
        let prev_scroll = input.scroll_x;
        let theme = input.theme;
        let style = window.text_style();

        let custom_color = input.text_color;
        let (display_text, text_color): (SharedString, Hsla) = if !has_content {
            (
                input.placeholder.clone(),
                custom_color
                    .map(|c| c.opacity(0.62))
                    .unwrap_or_else(|| theme.text_muted.into()),
            )
        } else {
            (display_content, style.color)
        };

        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if has_content
            && let Some(marked_range) = disp_marked
        {
            vec![
                TextRun {
                    len: marked_range.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked_range.end - marked_range.start,
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: display_text.len() - marked_range.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|r| r.len > 0)
            .collect()
        } else {
            vec![run]
        };

        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(display_text, font_size, &runs, None);

        let visible_width = bounds.size.width;
        let max_scroll = (line.width - visible_width + px(2.0)).max(px(0.0));
        let cursor_pos = if !has_content {
            px(0.0)
        } else {
            line.x_for_index(disp_cursor)
        };

        let mut scroll_x = prev_scroll.clamp(px(0.0), max_scroll);
        if cursor_pos < scroll_x {
            scroll_x = cursor_pos;
        } else if cursor_pos > scroll_x + visible_width - px(2.0) {
            scroll_x = (cursor_pos - visible_width + px(2.0)).clamp(px(0.0), max_scroll);
        }

        let (accent, selection_bg): (Hsla, Hsla) = match custom_color {
            Some(c) => (c, c.opacity(0.28)),
            None => {
                let accent: Hsla = theme.accent.into();
                (accent, accent.opacity(0.22))
            }
        };
        let (selection, cursor_quad) = if disp_sel_start == disp_sel_end {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(bounds.left() + cursor_pos - scroll_x, bounds.top() + px(1.0)),
                        size(px(1.5), (bounds.size.height - px(2.0)).max(px(0.0))),
                    ),
                    accent,
                )),
            )
        } else {
            (
                Some(fill(
                    Bounds::from_corners(
                        point(
                            bounds.left() + line.x_for_index(disp_sel_start) - scroll_x,
                            bounds.top() + px(1.0),
                        ),
                        point(
                            bounds.left() + line.x_for_index(disp_sel_end) - scroll_x,
                            bounds.bottom() - px(1.0),
                        ),
                    ),
                    selection_bg,
                )),
                None,
            )
        };

        PrepaintState {
            line: Some(line),
            cursor: cursor_quad,
            selection,
            scroll_x,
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
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        if let Some(selection) = prepaint.selection.take() {
            window.paint_quad(selection);
        }
        let line = prepaint.line.take().unwrap();
        let origin = point(bounds.left() - prepaint.scroll_x, bounds.top());
        let _ = line.paint(
            origin,
            window.line_height(),
            TextAlign::Left,
            None,
            window,
            cx,
        );

        if focus_handle.is_focused(window)
            && let Some(cursor) = prepaint.cursor.take()
        {
            window.paint_quad(cursor);
        }

        let scroll_x = prepaint.scroll_x;
        self.input.update(cx, |input, _cx| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
            input.scroll_x = scroll_x;
        });
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text_color = self
            .text_color
            .unwrap_or_else(|| self.theme.text_primary.into());
        let mut base = div()
            .flex()
            .items_center()
            .text_size(px(13.0))
            .line_height(px(18.0))
            .text_color(text_color)
            .overflow_hidden()
            .cursor(CursorStyle::IBeam)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(TextElement { input: cx.entity() });

        if self.auto_width.is_none() {
            base = base.w_full();
        }
        if let Some(weight) = self.font_weight {
            base = base.font_weight(weight);
        }

        if self.borderless {
            base.h_full()
        } else {
            let border_color: Hsla = self.theme.accent.into();
            base.h(px(30.0))
                .px(px(10.0))
                .rounded_md()
                .border_1()
                .border_color(border_color.opacity(0.65))
                .bg(self.theme.card_bg)
        }
    }
}

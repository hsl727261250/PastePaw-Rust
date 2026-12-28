use gpui::{AnyElement, div, prelude::*, px};

use crate::ui::theme::ThemeTokens;

/// Minimal Phase 1 control bar: search input, clip count, clear action, and AI settings entry.
pub struct ControlBar<'a> {
    pub total_count: usize,
    pub search_query: &'a str,
    pub theme: ThemeTokens,
}

impl<'a> ControlBar<'a> {
    pub fn render_element(self) -> AnyElement {
        let search_label = if self.search_query.is_empty() {
            "Search history...".to_string()
        } else {
            self.search_query.to_string()
        };

        div()
            .flex()
            .size_full()
            .items_center()
            .gap(px(12.0))
            .px(px(16.0))
            .border_b_1()
            .border_color(self.theme.border)
            .child(
                div()
                    .flex_1()
                    .px(px(12.0))
                    .py(px(6.0))
                    .rounded_md()
                    .bg(self.theme.surface)
                    .text_sm()
                    .text_color(self.theme.text_muted)
                    .child(search_label),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(self.theme.text_muted)
                    .child(format!("{} items", self.total_count)),
            )
            .child(
                div()
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded_md()
                    .bg(self.theme.surface)
                    .text_xs()
                    .text_color(self.theme.text_primary)
                    .child("AI Settings"),
            )
            .child(
                div()
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded_md()
                    .bg(self.theme.surface)
                    .text_xs()
                    .text_color(self.theme.danger)
                    .child("Clear"),
            )
            .into_any_element()
    }
}

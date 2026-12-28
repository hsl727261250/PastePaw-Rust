use gpui::{AnyElement, div, prelude::*, px};

use crate::ui::shared::theme::ThemeTokens;

/// Overlay panel for asking AI about the currently selected text clip.
pub struct AiPanel<'a> {
    pub prompt: &'a str,
    pub answer: Option<&'a str>,
    pub is_loading: bool,
    pub theme: ThemeTokens,
}

impl<'a> AiPanel<'a> {
    pub fn render_element(self) -> AnyElement {
        let body = if self.is_loading {
            "Thinking...".to_string()
        } else {
            self.answer
                .unwrap_or("Enter a question or pick a quick prompt.")
                .to_string()
        };

        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(16.0))
            .bg(self.theme.background)
            .border_t_1()
            .border_color(self.theme.border)
            .child(
                div()
                    .text_sm()
                    .text_color(self.theme.text_primary)
                    .child(format!("Ask AI: {}", self.prompt)),
            )
            .child(
                div()
                    .flex_1()
                    .p(px(10.0))
                    .rounded_md()
                    .bg(self.theme.surface)
                    .text_sm()
                    .text_color(self.theme.text_muted)
                    .child(body),
            )
            .into_any_element()
    }
}

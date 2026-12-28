use std::sync::Arc;

use gpui::{AnyElement, App, Hsla, div, prelude::*, px, svg};

use crate::ui::shared::icons;
use crate::ui::shared::theme::ThemeTokens;

pub type AiPanelCloseCallback = Arc<dyn Fn(&mut App) + 'static>;

/// Overlay panel for asking AI about the currently selected text clip.
pub struct AiPanel<'a> {
    pub prompt: &'a str,
    pub answer: Option<&'a str>,
    pub is_loading: bool,
    pub on_close: AiPanelCloseCallback,
    pub theme: ThemeTokens,
}

impl<'a> AiPanel<'a> {
    pub fn render_element(self) -> AnyElement {
        let title = if self.prompt.is_empty() {
            "Ask AI".to_string()
        } else {
            format!("Ask AI: {}", self.prompt)
        };
        let body = if self.is_loading {
            "Thinking...".to_string()
        } else {
            self.answer
                .unwrap_or("Enter a question or pick a quick prompt.")
                .to_string()
        };

        let hover_bg: Hsla = self.theme.border.into();
        let active_bg: Hsla = self.theme.text_muted.into();
        let on_close = self.on_close;
        let close_button = div()
            .id("ai-panel-close-btn")
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .w(px(28.0))
            .h(px(28.0))
            .rounded_md()
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .active(move |style| style.bg(active_bg.opacity(0.22)))
            .on_click(move |_event, _window, cx| {
                on_close(cx);
            })
            .child(
                svg()
                    .data(icons::CLOSE)
                    .size(px(15.0))
                    .text_color(self.theme.text_muted),
            );

        div()
            .id("ai-panel-overlay")
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(16.0))
            .bg(self.theme.background)
            .border_t_1()
            .border_color(self.theme.border)
            .occlude()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .text_sm()
                            .text_color(self.theme.text_primary)
                            .child(title),
                    )
                    .child(close_button),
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

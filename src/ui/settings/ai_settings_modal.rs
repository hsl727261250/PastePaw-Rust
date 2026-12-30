use gpui::{AnyElement, div, prelude::*, px};

use crate::ui::shared::theme::ThemeTokens;

/// Compact modal for configuring the OpenAI-compatible AI endpoint (`base_url`, `api_key`, `model`).
pub struct AiSettingsModal<'a> {
    pub base_url: &'a str,
    pub model: &'a str,
    pub has_api_key: bool,
    pub theme: ThemeTokens,
}

impl<'a> AiSettingsModal<'a> {
    pub fn render_element(self) -> AnyElement {
        let s = crate::ui::i18n::strings();
        let key_status = if self.has_api_key {
            s.settings_ai_key_configured.as_ref()
        } else {
            s.settings_ai_key_not_set.as_ref()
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
                    .child(s.settings_ai_modal_title.clone()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(self.theme.text_muted)
                    .child(s.settings_ai_modal_summary(self.base_url, self.model, key_status)),
            )
            .into_any_element()
    }
}

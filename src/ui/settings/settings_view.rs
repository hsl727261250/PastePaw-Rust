use std::sync::Arc;

use gpui::{Context, Image, ImageFormat, ObjectFit, Window, div, img, prelude::*, px};

use crate::ui::shared::icons;
use crate::ui::shared::theme::ThemeTokens;
use crate::ui::window_shell;

/// Minimal standalone placeholder window for application settings.
pub struct SettingsView {
    app_icon: Arc<Image>,
    theme: ThemeTokens,
}

impl Default for SettingsView {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsView {
    pub fn new() -> Self {
        let app_icon = Arc::new(Image::from_bytes(
            ImageFormat::Png,
            icons::APP_ICON_PNG.to_vec(),
        ));

        Self {
            app_icon,
            theme: ThemeTokens::default(),
        }
    }
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let content = div()
            .flex()
            .flex_col()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(14.0))
            .p(px(28.0))
            .bg(self.theme.background)
            .text_color(self.theme.text_primary)
            .child(
                img(self.app_icon.clone())
                    .w(px(72.0))
                    .h(px(72.0))
                    .object_fit(ObjectFit::Contain),
            )
            .child(
                div()
                    .text_xl()
                    .text_color(self.theme.text_primary)
                    .child("PastePaw Settings"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(self.theme.text_muted)
                    .child("Settings will be available here in a future update."),
            );

        window_shell::frame_settings(content, self.theme)
    }
}

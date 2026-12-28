use std::sync::Arc;

use gpui::{Context, Window, div, prelude::*, px};

use crate::app::ai_service::AiService;
use crate::app::clip_service::ClipService;
use crate::app::settings_service::SettingsService;
use crate::domain::clip::{ClipId, ClipSummary};
use crate::ui::components::ai_panel::AiPanel;
use crate::ui::components::ai_settings_modal::AiSettingsModal;
use crate::ui::components::clip_list::ClipList;
use crate::ui::components::control_bar::ControlBar;
use crate::ui::layout;
use crate::ui::theme::ThemeTokens;

/// Ephemeral overlay shown above the main clip list.
#[derive(Debug, Clone, Default)]
pub enum ActiveOverlay {
    #[default]
    None,
    AskAi {
        clip_id: ClipId,
        prompt: String,
        answer: Option<String>,
        is_loading: bool,
    },
    AiSettings,
}

/// Root GPUI view for Phase 1: history strip, auto-paste, and Ask AI.
pub struct MainView {
    pub clip_service: Arc<ClipService>,
    pub ai_service: Arc<AiService>,
    pub settings_service: Arc<SettingsService>,

    // UI-only state
    pub clips: Vec<ClipSummary>,
    pub selected_clip_id: Option<ClipId>,
    pub search_query: String,
    pub is_loading: bool,
    pub overlay: ActiveOverlay,
    pub theme: ThemeTokens,
}

impl MainView {
    pub fn new(
        clip_service: Arc<ClipService>,
        ai_service: Arc<AiService>,
        settings_service: Arc<SettingsService>,
    ) -> Self {
        Self {
            clip_service,
            ai_service,
            settings_service,
            clips: Vec::new(),
            selected_clip_id: None,
            search_query: String::new(),
            is_loading: false,
            overlay: ActiveOverlay::None,
            theme: ThemeTokens::default(),
        }
    }
}

impl Render for MainView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let control_bar = ControlBar {
            total_count: self.clips.len(),
            search_query: &self.search_query,
            theme: self.theme,
        };
        let clip_list = ClipList {
            clips: &self.clips,
            selected_clip_id: self.selected_clip_id.as_ref(),
            is_loading: self.is_loading,
            theme: self.theme,
        };

        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(self.theme.background)
            .text_color(self.theme.text_primary)
            .child(
                div()
                    .h(px(layout::CONTROL_BAR_HEIGHT))
                    .flex_shrink_0()
                    .child(control_bar.render_element()),
            )
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .child(clip_list.render_element()),
            );

        match &self.overlay {
            ActiveOverlay::None => {}
            ActiveOverlay::AskAi {
                prompt,
                answer,
                is_loading,
                ..
            } => {
                root = root.child(
                    AiPanel {
                        prompt,
                        answer: answer.as_deref(),
                        is_loading: *is_loading,
                        theme: self.theme,
                    }
                    .render_element(),
                );
            }
            ActiveOverlay::AiSettings => {
                let ai = self.settings_service.get().ai;
                root = root.child(
                    AiSettingsModal {
                        base_url: &ai.base_url,
                        model: &ai.model,
                        has_api_key: !ai.api_key.is_empty(),
                        theme: self.theme,
                    }
                    .render_element(),
                );
            }
        }

        root
    }
}

use std::sync::Arc;

use gpui::{Context, ScrollEvent, ScrollHandle, Window, div, point, prelude::*, px};

use crate::app::ai_service::AiService;
use crate::app::clip_service::ClipService;
use crate::app::settings_service::SettingsService;
use crate::domain::clip::ClipId;
use crate::ui::components::ai_panel::AiPanel;
use crate::ui::components::ai_settings_modal::AiSettingsModal;
use crate::ui::components::clip_list::ClipList;
use crate::ui::components::control_bar::{ControlBar, ControlHoverTarget};
use crate::ui::demo::{self, DisplayClip, FolderPill};
use crate::ui::layout;
use crate::ui::theme::ThemeTokens;
use crate::ui::window_shell;

/// Tracks which interactive item currently holds pointer hover focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoveredTarget {
    Control(ControlHoverTarget),
    Clip(ClipId),
}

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

/// Root GPUI view for Phase 1 UI preview: light horizontal strip with demo clips.
pub struct MainView {
    pub clip_service: Arc<ClipService>,
    pub ai_service: Arc<AiService>,
    pub settings_service: Arc<SettingsService>,

    // UI-only display state
    pub clips: Vec<DisplayClip>,
    pub folders: Vec<FolderPill>,
    pub selected_folder: Option<&'static str>,
    pub selected_clip_id: Option<ClipId>,
    pub hovered_target: Option<HoveredTarget>,
    pub is_loading: bool,
    pub overlay: ActiveOverlay,
    pub theme: ThemeTokens,
    scroll_handle: ScrollHandle,
}

impl MainView {
    pub fn new(
        clip_service: Arc<ClipService>,
        ai_service: Arc<AiService>,
        settings_service: Arc<SettingsService>,
    ) -> Self {
        let clips = demo::demo_clips();
        let folders = demo::demo_folders(clips.len());
        let selected_clip_id = clips.first().map(|clip| clip.summary.id.clone());

        Self {
            clip_service,
            ai_service,
            settings_service,
            clips,
            folders,
            selected_folder: None,
            selected_clip_id,
            hovered_target: None,
            is_loading: false,
            overlay: ActiveOverlay::None,
            theme: ThemeTokens::default(),
            scroll_handle: ScrollHandle::new(),
        }
    }

    fn set_hovered(&mut self, target: HoveredTarget, is_hovered: bool, cx: &mut Context<Self>) {
        if is_hovered {
            if self.hovered_target.as_ref() != Some(&target) {
                self.hovered_target = Some(target);
                cx.notify();
            }
        } else if self.hovered_target.as_ref() == Some(&target) {
            self.hovered_target = None;
            cx.notify();
        }
    }

    fn handle_scroll_wheel(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta = event.delta.pixel_delta(px(layout::SCROLL_WHEEL_LINE_PX));
        // Let GPUI's native horizontal overflow scrolling handle trackpad horizontal swipes.
        if delta.y.abs() <= delta.x.abs() || delta.y == px(0.0) {
            return;
        }

        let max_x = self.scroll_handle.max_offset().x;
        if max_x <= px(0.0) {
            return;
        }

        let current = self.scroll_handle.offset();
        let next_x = (current.x + delta.y).clamp(-max_x, px(0.0));
        if next_x != current.x {
            self.scroll_handle.set_offset(point(next_x, current.y));
            cx.notify();
        }
    }
}

impl Render for MainView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hovered_control = match &self.hovered_target {
            Some(HoveredTarget::Control(target)) => Some(target),
            _ => None,
        };
        let hovered_clip_id = match &self.hovered_target {
            Some(HoveredTarget::Clip(id)) => Some(id),
            _ => None,
        };

        let weak_control = cx.weak_entity();
        let on_control_hover = Arc::new(move |target: ControlHoverTarget, hovered: bool, cx: &mut gpui::App| {
            let _ = weak_control.update(cx, |this, cx| {
                this.set_hovered(HoveredTarget::Control(target), hovered, cx);
            });
        });

        let weak_clip = cx.weak_entity();
        let on_clip_hover = Arc::new(move |clip_id: ClipId, hovered: bool, cx: &mut gpui::App| {
            let _ = weak_clip.update(cx, |this, cx| {
                this.set_hovered(HoveredTarget::Clip(clip_id), hovered, cx);
            });
        });

        let control_bar = ControlBar {
            folders: &self.folders,
            selected_folder: self.selected_folder,
            hovered: hovered_control,
            on_hover: on_control_hover,
            theme: self.theme,
        };
        let clip_list = ClipList {
            clips: &self.clips,
            selected_clip_id: self.selected_clip_id.as_ref(),
            hovered_clip_id,
            on_hover: on_clip_hover,
            is_loading: self.is_loading,
            scroll_handle: &self.scroll_handle,
            theme: self.theme,
        };

        let mut panel = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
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
                    .on_scroll(cx.listener(Self::handle_scroll_wheel))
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
                panel = panel.child(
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
                panel = panel.child(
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

        window_shell::frame_panel(panel, self.theme)
    }
}

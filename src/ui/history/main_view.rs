use std::sync::Arc;

use gpui::{
    Context, FocusHandle, KeyDownEvent, Pixels, Point, ScrollEvent, ScrollHandle, Subscription,
    Window, div, point, prelude::*, px,
};

use crate::ui::ai::AiPanel;
use crate::ui::history::clip_list::ClipList;
use crate::ui::history::context_menu::{
    ClipContextMenu, ClipContextMenuState, MenuAction,
};
use crate::ui::history::control_bar::{ControlBar, ControlHoverTarget};
use crate::ui::history::demo::{self, ClipId, ClipKind, DisplayClip, FolderPill};
use crate::ui::shared::layout;
use crate::ui::shared::theme::ThemeTokens;
use crate::ui::window_shell;

/// Tracks which interactive item currently holds pointer hover focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoveredTarget {
    Control(ControlHoverTarget),
    Clip(ClipId),
}

/// Ephemeral overlay shown above the history clip strip.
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
}

/// Root GPUI view for the bottom clipboard history panel (demo data, UI-only stage).
pub struct MainView {
    pub clips: Vec<DisplayClip>,
    pub folders: Vec<FolderPill>,
    pub selected_folder: Option<&'static str>,
    pub selected_clip_id: Option<ClipId>,
    pub hovered_target: Option<HoveredTarget>,
    pub context_menu: Option<ClipContextMenuState>,
    pub is_loading: bool,
    pub overlay: ActiveOverlay,
    pub theme: ThemeTokens,
    focus_handle: FocusHandle,
    scroll_handle: ScrollHandle,
    was_active: bool,
    _activation_subscription: Subscription,
}

impl MainView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let clips = demo::demo_clips();
        let folders = demo::demo_folders(clips.len());
        let selected_clip_id = clips.first().map(|clip| clip.summary.id.clone());
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        let was_active = window.is_window_active();
        let activation_subscription =
            cx.observe_window_activation(window, |this, window, _cx| {
                let is_active = window.is_window_active();
                if is_active {
                    this.was_active = true;
                } else if this.was_active {
                    this.was_active = false;
                    window.remove_window();
                }
            });

        Self {
            clips,
            folders,
            selected_folder: None,
            selected_clip_id,
            hovered_target: None,
            context_menu: None,
            is_loading: false,
            overlay: ActiveOverlay::None,
            theme: ThemeTokens::default(),
            focus_handle,
            scroll_handle: ScrollHandle::new(),
            was_active,
            _activation_subscription: activation_subscription,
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

    fn open_context_menu(
        &mut self,
        clip_id: ClipId,
        clip_kind: ClipKind,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_clip_id = Some(clip_id.clone());
        self.context_menu = Some(ClipContextMenuState::new(clip_id, clip_kind, position));
        self.focus_handle.focus(window, cx);
        cx.notify();
    }

    fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.context_menu.take().is_some() {
            cx.notify();
        }
    }

    fn set_ai_submenu_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if let Some(menu) = self.context_menu.as_mut()
            && menu.clip_kind == ClipKind::Text
            && menu.ai_submenu_open != open
        {
            menu.ai_submenu_open = open;
            cx.notify();
        }
    }

    fn handle_menu_action(&mut self, action: MenuAction, cx: &mut Context<Self>) {
        let Some(menu) = self.context_menu.take() else {
            return;
        };

        if let MenuAction::AiAnalyze(preset) = action {
            self.overlay = ActiveOverlay::AskAi {
                clip_id: menu.clip_id,
                prompt: preset.prompt().to_string(),
                answer: None,
                is_loading: false,
            };
        }

        cx.notify();
    }

    fn close_overlay(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.overlay, ActiveOverlay::None) {
            self.overlay = ActiveOverlay::None;
            cx.notify();
        }
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key != "escape" {
            return;
        }

        if self.context_menu.take().is_some() {
            cx.stop_propagation();
            cx.notify();
        } else if !matches!(self.overlay, ActiveOverlay::None) {
            self.overlay = ActiveOverlay::None;
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn handle_scroll_wheel(
        &mut self,
        event: &ScrollEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let closed_menu = self.context_menu.take().is_some();
        let delta = event.delta.pixel_delta(px(layout::SCROLL_WHEEL_LINE_PX));
        // Let GPUI's native horizontal overflow scrolling handle trackpad horizontal swipes.
        if delta.y.abs() <= delta.x.abs() || delta.y == px(0.0) {
            if closed_menu {
                cx.notify();
            }
            return;
        }

        let max_x = self.scroll_handle.max_offset().x;
        if max_x <= px(0.0) {
            if closed_menu {
                cx.notify();
            }
            return;
        }

        let current = self.scroll_handle.offset();
        let next_x = (current.x + delta.y).clamp(-max_x, px(0.0));
        if next_x != current.x {
            self.scroll_handle.set_offset(point(next_x, current.y));
            cx.notify();
        } else if closed_menu {
            cx.notify();
        }
    }
}

impl Render for MainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hovered_control = match &self.hovered_target {
            Some(HoveredTarget::Control(target)) => Some(target),
            _ => None,
        };
        let hovered_clip_id = match &self.hovered_target {
            Some(HoveredTarget::Clip(id)) => Some(id),
            _ => None,
        };

        let weak_control = cx.weak_entity();
        let on_control_hover =
            Arc::new(move |target: ControlHoverTarget, hovered: bool, cx: &mut gpui::App| {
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

        let weak_menu_open = cx.weak_entity();
        let on_context_menu = Arc::new(
            move |clip_id: ClipId,
                  clip_kind: ClipKind,
                  position: Point<Pixels>,
                  window: &mut Window,
                  cx: &mut gpui::App| {
                let _ = weak_menu_open.update(cx, |this, cx| {
                    this.open_context_menu(clip_id, clip_kind, position, window, cx);
                });
            },
        );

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
            on_context_menu,
            is_loading: self.is_loading,
            scroll_handle: &self.scroll_handle,
            theme: self.theme,
        };

        let mut panel = div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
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
                let weak_close_ai = cx.weak_entity();
                let on_close = Arc::new(move |cx: &mut gpui::App| {
                    let _ = weak_close_ai.update(cx, |this, cx| {
                        this.close_overlay(cx);
                    });
                });
                panel = panel.child(
                    AiPanel {
                        prompt,
                        answer: answer.as_deref(),
                        is_loading: *is_loading,
                        on_close,
                        theme: self.theme,
                    }
                    .render_element(),
                );
            }
        }

        if let Some(menu_state) = &self.context_menu {
            let weak_action = cx.weak_entity();
            let on_action = Arc::new(move |action: MenuAction, cx: &mut gpui::App| {
                let _ = weak_action.update(cx, |this, cx| {
                    this.handle_menu_action(action, cx);
                });
            });

            let weak_submenu = cx.weak_entity();
            let on_submenu_change = Arc::new(move |open: bool, cx: &mut gpui::App| {
                let _ = weak_submenu.update(cx, |this, cx| {
                    this.set_ai_submenu_open(open, cx);
                });
            });

            let weak_dismiss = cx.weak_entity();
            let on_dismiss = Arc::new(move |cx: &mut gpui::App| {
                let _ = weak_dismiss.update(cx, |this, cx| {
                    this.close_context_menu(cx);
                });
            });

            panel = panel.child(
                ClipContextMenu {
                    state: menu_state,
                    viewport: window.viewport_size(),
                    on_action,
                    on_submenu_change,
                    on_dismiss,
                    theme: self.theme,
                }
                .render_element(),
            );
        }

        window_shell::frame_panel(panel, self.theme)
    }
}

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, ClipboardItem, Context, Entity, Focusable, FontWeight, Hsla, Image, ImageFormat,
    SharedString, Subscription, Window, div, prelude::*, px, rgb, svg,
};

use crate::core::clipboard::{self, WriteOutcome};
use crate::ui::history::text_input::TextInput;
use crate::ui::hotkey::{self, HotkeyHandle, HotkeyStatus};
use crate::ui::i18n::{self, AppLocale};
use crate::ui::platform_info::{self, PlatformInfo};
use crate::ui::settings::prompt_textarea::PromptTextarea;
use crate::ui::shared::icons;
use crate::ui::shared::theme::{self, ThemeMode, ThemeTokens, TrayIconMode};
use crate::ui::window_shell;

const COPY_FEEDBACK_DURATION: Duration = Duration::from_secs(1);

fn theme_mode_id(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::Light => "settings-theme-light",
        ThemeMode::Dark => "settings-theme-dark",
        ThemeMode::System => "settings-theme-system",
    }
}

fn theme_mode_label(mode: ThemeMode) -> SharedString {
    let s = i18n::strings();
    match mode {
        ThemeMode::Light => s.settings_theme_light.clone(),
        ThemeMode::Dark => s.settings_theme_dark.clone(),
        ThemeMode::System => s.settings_theme_system.clone(),
    }
}

fn tray_icon_mode_id(mode: TrayIconMode) -> &'static str {
    match mode {
        TrayIconMode::Light => "settings-tray-icon-light",
        TrayIconMode::Dark => "settings-tray-icon-dark",
        TrayIconMode::FollowTheme => "settings-tray-icon-follow-theme",
    }
}

fn tray_icon_mode_label(mode: TrayIconMode) -> SharedString {
    let s = i18n::strings();
    match mode {
        TrayIconMode::Light => s.settings_tray_icon_light.clone(),
        TrayIconMode::Dark => s.settings_tray_icon_dark.clone(),
        TrayIconMode::FollowTheme => s.settings_tray_icon_follow_theme.clone(),
    }
}

struct TooltipLabel {
    text: SharedString,
    theme: ThemeTokens,
}

impl Render for TooltipLabel {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.0))
            .py(px(4.0))
            .rounded_md()
            .bg(self.theme.card_bg)
            .border_1()
            .border_color(self.theme.border)
            .text_xs()
            .text_color(self.theme.text_primary)
            .shadow_sm()
            .child(self.text.clone())
    }
}

fn locale_option_id(locale: AppLocale) -> &'static str {
    match locale {
        AppLocale::ZhCn => "settings-lang-zh",
        AppLocale::En => "settings-lang-en",
    }
}

pub type SettingsAppliedCallback = Arc<dyn Fn() + 'static>;

/// Single-panel standalone Settings window (AI remains UI-only preview state; theme, tray icon, language, and hotkey are live).
pub struct SettingsView {
    app_icon: Arc<Image>,
    theme: ThemeTokens,
    selected_theme: ThemeMode,
    selected_tray_icon: TrayIconMode,
    selected_language: AppLocale,
    ai_enabled: bool,
    api_key_visible: bool,
    endpoint_input: Entity<TextInput>,
    api_key_input: Entity<TextInput>,
    model_input: Entity<TextInput>,
    prompt_input: Entity<PromptTextarea>,
    hotkey_handle: HotkeyHandle,
    hotkey_status: HotkeyStatus,
    on_settings_applied: SettingsAppliedCallback,
    footer_feedback: Option<SharedString>,
    platform_info: &'static PlatformInfo,
    platform_copied: bool,
    platform_copy_generation: u64,
    _appearance_subscription: Subscription,
}

impl SettingsView {
    pub fn new(
        hotkey_handle: HotkeyHandle,
        on_settings_applied: SettingsAppliedCallback,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let app_icon = Arc::new(Image::from_bytes(
            ImageFormat::Png,
            icons::APP_ICON_PNG.to_vec(),
        ));
        let theme = theme::tokens(window.appearance());
        let hotkey_status = hotkey_handle.status();
        hotkey_handle.refresh_status();

        let endpoint_input = cx.new(|cx| {
            let mut input = TextInput::new("https://api.openai.com/v1", theme, cx);
            input.set_borderless(true);
            input
        });
        let api_key_input = cx.new(|cx| {
            let mut input = TextInput::new("sk-...", theme, cx);
            input.set_borderless(true);
            input.set_masked(true, cx);
            input
        });
        let model_input = cx.new(|cx| {
            let mut input = TextInput::new("gpt-4o-mini", theme, cx);
            input.set_borderless(true);
            input
        });
        let prompt_placeholder = i18n::strings().settings_ai_prompt_placeholder.clone();
        let prompt_input = cx.new(|cx| PromptTextarea::new(prompt_placeholder, theme, cx));

        let _appearance_subscription =
            cx.observe_window_appearance(window, |this, window, cx| {
                this.refresh_theme(window, cx);
            });

        Self {
            app_icon,
            theme,
            selected_theme: theme::theme_mode(),
            selected_tray_icon: theme::tray_icon_mode(),
            selected_language: i18n::current(),
            ai_enabled: false,
            api_key_visible: false,
            endpoint_input,
            api_key_input,
            model_input,
            prompt_input,
            hotkey_handle,
            hotkey_status,
            on_settings_applied,
            footer_feedback: None,
            platform_info: platform_info::current(),
            platform_copied: false,
            platform_copy_generation: 0,
            _appearance_subscription,
        }
    }

    pub fn refresh_theme(&mut self, window: &Window, cx: &mut Context<Self>) {
        let next = theme::tokens(window.appearance());
        self.theme = next;
        self.endpoint_input.update(cx, |input, cx| {
            input.set_theme(next, cx);
        });
        self.api_key_input.update(cx, |input, cx| {
            input.set_theme(next, cx);
        });
        self.model_input.update(cx, |input, cx| {
            input.set_theme(next, cx);
        });
        self.prompt_input.update(cx, |input, cx| {
            input.set_theme(next, cx);
        });
        cx.notify();
    }

    pub fn set_hotkey_status(&mut self, status: HotkeyStatus, cx: &mut Context<Self>) {
        if self.hotkey_status != status {
            self.hotkey_status = status;
            cx.notify();
        }
    }

    fn toggle_api_key_visibility(&mut self, cx: &mut Context<Self>) {
        self.api_key_visible = !self.api_key_visible;
        let masked = !self.api_key_visible;
        self.api_key_input.update(cx, |input, cx| {
            input.set_masked(masked, cx);
        });
        cx.notify();
    }

    fn render_section_card(
        &self,
        title: impl Into<SharedString>,
        body: impl IntoElement,
    ) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(8.0))
            .child(
                div()
                    .px(px(4.0))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(self.theme.text_muted)
                    .child(title.into()),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .rounded_xl()
                    .border_1()
                    .border_color(self.theme.border)
                    .bg(self.theme.card_bg)
                    .overflow_hidden()
                    .child(body),
            )
    }

    fn render_divider(&self) -> impl IntoElement {
        div().w_full().h(px(1.0)).bg(self.theme.border)
    }

    fn render_setting_row(
        &self,
        label: impl Into<SharedString>,
        description: impl Into<SharedString>,
        control: AnyElement,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .w_full()
            .px(px(16.0))
            .py(px(14.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(self.theme.text_primary)
                            .child(label.into()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(self.theme.text_muted)
                            .child(description.into()),
                    ),
            )
            .child(div().flex_shrink_0().child(control))
    }

    fn render_segmented_control<T: Copy + PartialEq + 'static>(
        &self,
        options: &[(T, &'static str, SharedString)],
        selected: T,
        on_select: impl Fn(T, &mut Self, &mut Context<Self>) + Copy + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let track_bg = self.theme.surface;
        let border = self.theme.border;
        let active_bg = self.theme.card_bg;
        let active_text = self.theme.text_primary;
        let inactive_text = self.theme.text_muted;
        let hover_bg: Hsla = self.theme.card_bg.into();

        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .p(px(3.0))
            .rounded_lg()
            .bg(track_bg)
            .border_1()
            .border_color(border)
            .children(options.iter().map(|(value, id, label)| {
                let value = *value;
                let is_selected = value == selected;
                let mut btn = div()
                    .id(*id)
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(10.0))
                    .h(px(26.0))
                    .rounded_md()
                    .text_xs()
                    .cursor_pointer()
                    .on_click(cx.listener(move |view, _, _, cx| {
                        on_select(value, view, cx);
                    }))
                    .child(label.clone());

                if is_selected {
                    btn = btn
                        .bg(active_bg)
                        .border_1()
                        .border_color(border)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(active_text);
                } else {
                    btn = btn
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .text_color(inactive_text)
                        .hover(move |style| style.bg(hover_bg.opacity(0.6)).text_color(active_text));
                }

                btn
            }))
            .into_any_element()
    }

    fn render_switch(&self, enabled: bool, cx: &mut Context<Self>) -> AnyElement {
        let track_color = if enabled {
            self.theme.accent
        } else {
            self.theme.switch_track_off
        };
        let knob_color = if enabled {
            self.theme.text_on_accent
        } else {
            rgb(0xffffff)
        };

        let mut track = div()
            .id("settings-ai-switch")
            .flex()
            .items_center()
            .w(px(40.0))
            .h(px(22.0))
            .p(px(2.0))
            .rounded_full()
            .bg(track_color)
            .cursor_pointer()
            .on_click(cx.listener(|view, _, _, cx| {
                view.ai_enabled = !view.ai_enabled;
                view.footer_feedback = None;
                cx.notify();
            }));

        if enabled {
            track = track.justify_end();
        } else {
            track = track.justify_start();
        }

        track
            .child(div().w(px(18.0)).h(px(18.0)).rounded_full().bg(knob_color))
            .into_any_element()
    }

    fn render_hotkey_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let hover_bg = self.theme.surface;
        let active_bg: Hsla = self.theme.border.into();
        let theme = self.theme;
        let is_busy = self.hotkey_status.is_busy();

        let badge = div()
            .flex()
            .items_center()
            .justify_center()
            .h(px(28.0))
            .px(px(10.0))
            .rounded_md()
            .bg(self.theme.surface)
            .border_1()
            .border_color(self.theme.border)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.theme.text_primary)
            .child(hotkey::HOTKEY_LABEL);

        let s = i18n::strings();
        let repair_tooltip = s.settings_hotkey_repair_tooltip.clone();
        let mut repair_btn = div()
            .id("settings-repair-hotkey-btn")
            .flex()
            .items_center()
            .justify_center()
            .w(px(28.0))
            .h(px(28.0))
            .rounded_md()
            .bg(self.theme.card_bg)
            .border_1()
            .border_color(self.theme.border)
            .tooltip(move |_, cx| {
                let text = repair_tooltip.clone();
                cx.new(move |_| TooltipLabel { text, theme }).into()
            })
            .child(
                svg()
                    .data(icons::BUILD)
                    .size(px(14.0))
                    .text_color(self.theme.text_muted),
            );

        if is_busy {
            repair_btn = repair_btn.opacity(0.5);
        } else {
            repair_btn = repair_btn
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .active(move |style| style.bg(active_bg))
                .on_click(cx.listener(|view, _, _, _| {
                    tracing::info!("repair hotkey requested from settings");
                    view.hotkey_handle.repair();
                }));
        }

        let (status_color, status_text) = match self.hotkey_status {
            HotkeyStatus::Bound => (self.theme.success, s.settings_hotkey_status_bound.clone()),
            HotkeyStatus::Checking => (
                self.theme.text_muted,
                s.settings_hotkey_status_checking.clone(),
            ),
            HotkeyStatus::Repairing => (
                self.theme.accent,
                s.settings_hotkey_status_repairing.clone(),
            ),
            HotkeyStatus::Occupied => (
                self.theme.pinned_accent,
                s.settings_hotkey_status_occupied.clone(),
            ),
            HotkeyStatus::Failed => (self.theme.danger, s.settings_hotkey_status_failed.clone()),
        };

        let status_indicator = div()
            .flex()
            .items_center()
            .gap(px(5.0))
            .child(
                div()
                    .w(px(6.0))
                    .h(px(6.0))
                    .rounded_full()
                    .bg(status_color),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(status_color)
                    .child(status_text),
            );

        let badge_with_status = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .child(badge)
            .child(status_indicator);

        let right_controls = div()
            .flex()
            .items_start()
            .gap(px(8.0))
            .child(badge_with_status)
            .child(repair_btn)
            .into_any_element();

        self.render_setting_row(
            s.settings_hotkey_title.clone(),
            s.settings_hotkey_description.clone(),
            right_controls,
        )
    }

    fn render_field_label(&self, label: impl Into<SharedString>) -> impl IntoElement {
        div()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.theme.text_primary)
            .child(label.into())
    }

    fn render_text_field(
        &self,
        label: impl Into<SharedString>,
        input: &Entity<TextInput>,
        trailing: Option<AnyElement>,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let is_focused = input.read(cx).focus_handle(cx).is_focused(window);
        let border_color: Hsla = if is_focused {
            self.theme.accent.into()
        } else {
            self.theme.border.into()
        };

        let mut box_el = div()
            .flex()
            .items_center()
            .w_full()
            .h(px(34.0))
            .pl(px(10.0))
            .pr(if trailing.is_some() { px(4.0) } else { px(10.0) })
            .gap(px(6.0))
            .rounded_lg()
            .border_1()
            .border_color(border_color)
            .bg(self.theme.background)
            .child(div().flex_1().min_w_0().h_full().child(input.clone()));

        if let Some(trailing) = trailing {
            box_el = box_el.child(trailing);
        }

        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(6.0))
            .child(self.render_field_label(label))
            .child(box_el)
    }

    fn render_ai_fields(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hover_bg = self.theme.surface;
        let eye_icon = if self.api_key_visible {
            icons::VISIBILITY_OFF
        } else {
            icons::VISIBILITY
        };
        let eye_button = div()
            .id("settings-apikey-toggle")
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .w(px(26.0))
            .h(px(26.0))
            .rounded_md()
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .on_click(cx.listener(|view, _, _, cx| {
                view.toggle_api_key_visibility(cx);
            }))
            .child(
                svg()
                    .data(eye_icon)
                    .size(px(16.0))
                    .text_color(self.theme.text_muted),
            )
            .into_any_element();

        let prompt_focused = self.prompt_input.read(cx).focus_handle(cx).is_focused(window);
        let prompt_border: Hsla = if prompt_focused {
            self.theme.accent.into()
        } else {
            self.theme.border.into()
        };

        let s = i18n::strings();
        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(12.0))
            .p(px(16.0))
            .child(self.render_text_field(
                s.settings_ai_endpoint.clone(),
                &self.endpoint_input,
                None,
                window,
                cx,
            ))
            .child(self.render_text_field(
                s.settings_ai_api_key.clone(),
                &self.api_key_input,
                Some(eye_button),
                window,
                cx,
            ))
            .child(self.render_text_field(
                s.settings_ai_model.clone(),
                &self.model_input,
                None,
                window,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap(px(6.0))
                    .child(self.render_field_label(s.settings_ai_prompt.clone()))
                    .child(
                        div()
                            .w_full()
                            .h(px(110.0))
                            .p(px(10.0))
                            .rounded_lg()
                            .border_1()
                            .border_color(prompt_border)
                            .bg(self.theme.background)
                            .overflow_hidden()
                            .child(self.prompt_input.clone()),
                    ),
            )
    }

    fn copy_platform_info(&mut self, cx: &mut Context<Self>) {
        let text = self
            .platform_info
            .diagnostics_text(platform_info::APP_VERSION);
        let copied = match clipboard::write_text(&text) {
            WriteOutcome::Handled(ok) => ok,
            WriteOutcome::UseGpui => {
                clipboard::mark_self_write_text(&text);
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                true
            }
        };
        if !copied {
            return;
        }

        self.platform_copy_generation = self.platform_copy_generation.wrapping_add(1);
        let generation = self.platform_copy_generation;
        self.platform_copied = true;
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(COPY_FEEDBACK_DURATION)
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.platform_copy_generation == generation {
                    view.platform_copied = false;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn render_about_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let hover_bg = self.theme.surface;
        let active_bg: Hsla = self.theme.border.into();

        let version_value = div()
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.theme.text_muted)
            .child(format!("v{}", platform_info::APP_VERSION))
            .into_any_element();

        let s = i18n::strings();
        let (os_line, detail_line) = self.platform_info.summary_lines();
        let mut platform_details = div()
            .flex()
            .flex_col()
            .min_w_0()
            .gap(px(2.0))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(self.theme.text_primary)
                    .child(s.settings_about_platform_title.clone()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(self.theme.text_muted)
                    .child(os_line),
            );
        if let Some(detail) = detail_line {
            platform_details = platform_details.child(
                div()
                    .text_xs()
                    .text_color(self.theme.text_muted)
                    .child(detail),
            );
        }

        let copy_icon = if self.platform_copied {
            icons::CHECK
        } else {
            icons::COPY
        };
        let copy_label = if self.platform_copied {
            s.settings_about_copied.clone()
        } else {
            s.settings_about_copy.clone()
        };
        let copy_fg = if self.platform_copied {
            self.theme.accent
        } else {
            self.theme.text_primary
        };
        let copy_icon_color = if self.platform_copied {
            self.theme.accent
        } else {
            self.theme.text_muted
        };

        let copy_btn = div()
            .id("settings-copy-platform-btn")
            .flex()
            .items_center()
            .gap(px(5.0))
            .h(px(28.0))
            .px(px(10.0))
            .rounded_md()
            .bg(self.theme.card_bg)
            .border_1()
            .border_color(self.theme.border)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(copy_fg)
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .active(move |style| style.bg(active_bg))
            .on_click(cx.listener(|view, _, _, cx| {
                view.copy_platform_info(cx);
            }))
            .child(svg().data(copy_icon).size(px(13.0)).text_color(copy_icon_color))
            .child(copy_label);

        let platform_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .w_full()
            .px(px(16.0))
            .py(px(14.0))
            .child(platform_details)
            .child(div().flex_shrink_0().child(copy_btn));

        let feedback_btn = div()
            .id("settings-feedback-github-btn")
            .flex()
            .items_center()
            .gap(px(5.0))
            .h(px(28.0))
            .px(px(10.0))
            .rounded_md()
            .bg(self.theme.card_bg)
            .border_1()
            .border_color(self.theme.border)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.theme.text_primary)
            .cursor_pointer()
            .hover(move |style| style.bg(hover_bg))
            .active(move |style| style.bg(active_bg))
            .on_click(|_, _, cx| {
                cx.open_url(platform_info::REPOSITORY_URL);
            })
            .child("GitHub")
            .child(
                svg()
                    .data(icons::OPEN_IN_NEW)
                    .size(px(13.0))
                    .text_color(self.theme.text_muted),
            )
            .into_any_element();

        div()
            .flex()
            .flex_col()
            .w_full()
            .child(self.render_setting_row(
                s.settings_about_version_title.clone(),
                s.settings_about_version_description.clone(),
                version_value,
            ))
            .child(self.render_divider())
            .child(platform_row)
            .child(self.render_divider())
            .child(self.render_setting_row(
                s.settings_about_feedback_title.clone(),
                platform_info::repository_display_url(),
                feedback_btn,
            ))
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let s = i18n::strings();
        let close_hover = self.theme.surface;
        let close_active: Hsla = self.theme.border.into();
        let accent: Hsla = self.theme.accent.into();

        let status = self.footer_feedback.clone().unwrap_or_default();

        let close_btn = div()
            .id("settings-footer-close")
            .flex()
            .items_center()
            .justify_center()
            .h(px(32.0))
            .px(px(16.0))
            .rounded_lg()
            .border_1()
            .border_color(self.theme.border)
            .bg(self.theme.card_bg)
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.theme.text_primary)
            .cursor_pointer()
            .hover(move |style| style.bg(close_hover))
            .active(move |style| style.bg(close_active))
            .on_click(|_, window, _| window.remove_window())
            .child(s.settings_footer_close.clone());

        let apply_btn = div()
            .id("settings-footer-apply")
            .flex()
            .items_center()
            .justify_center()
            .h(px(32.0))
            .px(px(16.0))
            .rounded_lg()
            .bg(self.theme.accent)
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(self.theme.text_on_accent)
            .cursor_pointer()
            .hover(move |style| style.bg(accent.opacity(0.9)))
            .active(move |style| style.bg(accent.opacity(0.8)))
            .on_click(cx.listener(|view, _, window, cx| {
                i18n::apply(view.selected_language);
                theme::apply(view.selected_theme, view.selected_tray_icon);
                view.refresh_theme(window, cx);
                let s = i18n::strings();
                window.set_window_title(s.settings_window_title.as_ref());
                let prompt_placeholder = s.settings_ai_prompt_placeholder.clone();
                view.prompt_input.update(cx, |input, cx| {
                    input.set_placeholder(prompt_placeholder, cx);
                });
                view.footer_feedback = Some(s.settings_footer_applied.clone());
                (view.on_settings_applied)();
                cx.notify();
            }))
            .child(s.settings_footer_apply.clone());

        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(12.0))
            .w_full()
            .h(px(56.0))
            .px(px(20.0))
            .bg(self.theme.card_bg)
            .border_t_1()
            .border_color(self.theme.border)
            .child(
                div()
                    .text_xs()
                    .text_color(self.theme.success)
                    .child(status),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(10.0))
                    .child(close_btn)
                    .child(apply_btn),
            )
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme_options: [(ThemeMode, &'static str, SharedString); 3] =
            ThemeMode::ALL.map(|c| (c, theme_mode_id(c), theme_mode_label(c)));
        let tray_icon_options: [(TrayIconMode, &'static str, SharedString); 3] =
            TrayIconMode::ALL.map(|c| (c, tray_icon_mode_id(c), tray_icon_mode_label(c)));
        let lang_options: [(AppLocale, &'static str, SharedString); 2] = AppLocale::ALL
            .map(|c| (c, locale_option_id(c), SharedString::from(c.display_name())));

        let theme_control = self.render_segmented_control(
            &theme_options,
            self.selected_theme,
            |choice, view, cx| {
                view.selected_theme = choice;
                view.footer_feedback = None;
                cx.notify();
            },
            cx,
        );
        let tray_icon_control = self.render_segmented_control(
            &tray_icon_options,
            self.selected_tray_icon,
            |choice, view, cx| {
                view.selected_tray_icon = choice;
                view.footer_feedback = None;
                cx.notify();
            },
            cx,
        );
        let lang_control = self.render_segmented_control(
            &lang_options,
            self.selected_language,
            |choice, view, cx| {
                view.selected_language = choice;
                view.footer_feedback = None;
                cx.notify();
            },
            cx,
        );

        let s = i18n::strings();
        let general_body = div()
            .flex()
            .flex_col()
            .w_full()
            .child(self.render_setting_row(
                s.settings_theme_title.clone(),
                s.settings_theme_description.clone(),
                theme_control,
            ))
            .child(self.render_divider())
            .child(self.render_setting_row(
                s.settings_tray_icon_title.clone(),
                s.settings_tray_icon_description.clone(),
                tray_icon_control,
            ))
            .child(self.render_divider())
            .child(self.render_setting_row(
                s.settings_language_title.clone(),
                s.settings_language_description.clone(),
                lang_control,
            ))
            .child(self.render_divider())
            .child(self.render_hotkey_section(cx));

        let mut ai_body = div().flex().flex_col().w_full().child(
            self.render_setting_row(
                s.settings_ai_enable_title.clone(),
                s.settings_ai_enable_description.clone(),
                self.render_switch(self.ai_enabled, cx),
            ),
        );
        if self.ai_enabled {
            ai_body = ai_body
                .child(self.render_divider())
                .child(self.render_ai_fields(window, cx));
        }

        let scroll_area = div()
            .id("settings-scroll-body")
            .flex_1()
            .w_full()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap(px(16.0))
                    .p(px(20.0))
                    .child(self.render_section_card(
                        s.settings_section_general.clone(),
                        general_body,
                    ))
                    .child(self.render_section_card(s.settings_section_ai.clone(), ai_body))
                    .child(self.render_section_card(
                        s.settings_section_about.clone(),
                        self.render_about_section(cx),
                    )),
            );

        let content = div()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .bg(self.theme.background)
            .text_color(self.theme.text_primary)
            .child(scroll_area)
            .child(self.render_footer(cx));

        window_shell::frame_settings(content, self.app_icon.clone(), self.theme, window)
    }
}

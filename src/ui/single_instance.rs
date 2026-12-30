//! Single-instance enforcement and GPUI startup notice dialog.
//!
//! Enforces one running PastePaw instance per user desktop session across both
//! debug (`cargo run`) and installed release builds:
//! - Ubuntu 26.04+ GNOME Wayland: exclusive `File::try_lock()` on `$XDG_RUNTIME_DIR/pastepaw-rust.lock`.
//! - Windows 11 26H2+: per-session named mutex `Local\pastepaw-rust-single-instance`.
//!
//! When another instance is already running or lock initialization fails, the
//! process skips tray/hotkey startup and shows a standalone GPUI notice window.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::InstanceGuard;
#[cfg(target_os = "windows")]
pub use windows::InstanceGuard;

use std::sync::Arc;

use gpui::{
    App, Context, FocusHandle, FontWeight, Hsla, Image, ImageFormat, KeyDownEvent, ObjectFit,
    QuitMode, Subscription, Window, div, img, prelude::*, px, svg,
};
use gpui_platform::application;

use crate::ui::shared::icons;
use crate::ui::shared::theme::{self, ThemeTokens};
use crate::ui::window_shell;

const NOTICE_TITLE: &str = "PastePaw";

/// Outcome of attempting to claim the per-session single-instance lock.
pub enum AcquireResult {
    Acquired(InstanceGuard),
    AlreadyRunning,
    Failed(String),
}

/// Content rendered inside the standalone GPUI notice dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoticeSpec {
    pub title: &'static str,
    pub heading: String,
    pub message: String,
    pub detail: Option<String>,
    pub is_error: bool,
}

fn platform_hotkey_hint() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        "Super+V"
    }

    #[cfg(target_os = "windows")]
    {
        "Win+V"
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

#[cfg(test)]
fn already_running_message_for(hotkey: &str, locale: crate::ui::i18n::AppLocale) -> String {
    crate::ui::i18n::strings_for(locale).notice_already_running_message(hotkey)
}

/// Build notice content for a duplicate launch when an instance already holds the lock.
pub fn already_running_notice() -> NoticeSpec {
    let s = crate::ui::i18n::strings();
    NoticeSpec {
        title: NOTICE_TITLE,
        heading: s.notice_already_running_heading.to_string(),
        message: s.notice_already_running_message(platform_hotkey_hint()),
        detail: None,
        is_error: false,
    }
}

/// Build notice content when the OS single-instance lock fails to initialize.
pub fn lock_failed_notice(error: &str) -> NoticeSpec {
    let s = crate::ui::i18n::strings();
    NoticeSpec {
        title: NOTICE_TITLE,
        heading: s.notice_lock_failed_heading.to_string(),
        message: s.notice_lock_failed_message.to_string(),
        detail: Some(error.to_owned()),
        is_error: true,
    }
}

/// Build notice content when loading the clipboard history store fails on startup.
pub fn history_load_failed_notice(error: &str) -> NoticeSpec {
    let s = crate::ui::i18n::strings();
    NoticeSpec {
        title: NOTICE_TITLE,
        heading: s.notice_history_load_failed_heading.to_string(),
        message: s.notice_history_load_failed_message.to_string(),
        detail: Some(error.to_owned()),
        is_error: true,
    }
}

/// Build notice content when the required GNOME Shell helper extension is missing or incompatible.
pub fn shell_helper_unavailable_notice(error: &str) -> NoticeSpec {
    let s = crate::ui::i18n::strings();
    NoticeSpec {
        title: NOTICE_TITLE,
        heading: s.notice_shell_helper_heading.to_string(),
        message: s.notice_shell_helper_message.to_string(),
        detail: Some(error.to_owned()),
        is_error: true,
    }
}

/// Attempt to acquire the current user session's single-instance lock.
pub fn acquire() -> AcquireResult {
    #[cfg(target_os = "linux")]
    {
        linux::acquire()
    }

    #[cfg(target_os = "windows")]
    {
        windows::acquire()
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    compile_error!("pastepaw-rust only supports Windows 11 26H2+ and Ubuntu 26.04+ GNOME Wayland");
}

/// Display a standalone GPUI notice window and return once the user dismisses it.
pub fn show_notice(spec: NoticeSpec) {
    tracing::info!(heading = %spec.heading, is_error = spec.is_error, "showing notice dialog");
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let options = window_shell::notice_window_options(spec.title, cx);
            let open_task = cx.open_window(options, |window, cx| {
                cx.new(|cx| NoticeView::new(spec, window, cx))
            });
            cx.spawn(async move |cx| match open_task.await {
                Ok(handle) => {
                    let _ = handle.update(cx, |_, window, cx| {
                        window.activate_window();
                        cx.activate(true);
                    });
                }
                Err(err) => {
                    tracing::error!(error = %format!("{err:#}"), "failed to open notice window");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}

struct NoticeView {
    spec: NoticeSpec,
    focus_handle: FocusHandle,
    app_icon: Arc<Image>,
    theme: ThemeTokens,
    _appearance_subscription: Subscription,
}

impl NoticeView {
    fn new(spec: NoticeSpec, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        let app_icon = Arc::new(Image::from_bytes(
            ImageFormat::Png,
            icons::APP_ICON_PNG.to_vec(),
        ));
        let theme = theme::tokens(window.appearance());
        let _appearance_subscription =
            cx.observe_window_appearance(window, |this, window, cx| {
                this.theme = theme::tokens(window.appearance());
                cx.notify();
            });

        Self {
            spec,
            focus_handle,
            app_icon,
            theme,
            _appearance_subscription,
        }
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        if matches!(event.keystroke.key.as_str(), "enter" | "escape") {
            window.remove_window();
        }
    }
}

impl Render for NoticeView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let is_error = self.spec.is_error;
        let accent: Hsla = theme.accent.into();

        let leading = if is_error {
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_center()
                .w(px(40.0))
                .h(px(40.0))
                .rounded_lg()
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .child(
                    svg()
                        .data(icons::PRIORITY_HIGH)
                        .size(px(32.0))
                        .text_color(theme.text_primary),
                )
        } else {
            div().flex_shrink_0().w(px(40.0)).h(px(40.0)).child(
                img(self.app_icon.clone())
                    .w(px(40.0))
                    .h(px(40.0))
                    .rounded(px(8.0))
                    .object_fit(ObjectFit::Contain),
            )
        };

        let mut text_column = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(6.0))
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_primary)
                    .child(self.spec.heading.clone()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.text_muted)
                    .child(self.spec.message.clone()),
            );

        if let Some(detail) = &self.spec.detail {
            text_column = text_column.child(
                div()
                    .mt(px(4.0))
                    .p(px(8.0))
                    .rounded_lg()
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .text_xs()
                    .text_color(theme.text_primary)
                    .overflow_hidden()
                    .child(detail.clone()),
            );
        }

        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .items_start()
            .gap(px(14.0))
            .child(leading)
            .child(text_column);

        let ok_button = div()
            .id("notice-ok-btn")
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .h(px(32.0))
            .px(px(16.0))
            .rounded_lg()
            .bg(theme.accent)
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.text_on_accent)
            .cursor_pointer()
            .hover(move |style| style.bg(accent.opacity(0.9)))
            .active(move |style| style.bg(accent.opacity(0.8)))
            .on_click(|_, window, _| window.remove_window())
            .child(crate::ui::i18n::strings().notice_ok.clone());

        let content = div()
            .flex()
            .flex_col()
            .size_full()
            .justify_between()
            .p(px(20.0))
            .gap(px(12.0))
            .bg(theme.background)
            .text_color(theme.text_primary)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .child(body)
            .child(div().flex().flex_shrink_0().justify_end().child(ok_button));

        window_shell::frame_notice(self.spec.title, content, self.app_icon.clone(), theme)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn already_running_notice_includes_platform_hotkey() {
        let notice = already_running_notice();
        assert!(!notice.is_error);
        assert_eq!(notice.detail, None);
        assert!(notice.message.contains(platform_hotkey_hint()));
        assert_eq!(
            already_running_message_for("Super+V", crate::ui::i18n::AppLocale::En),
            "Use the system tray icon or press Super+V to open PastePaw."
        );
        assert_eq!(
            already_running_message_for("Win+V", crate::ui::i18n::AppLocale::En),
            "Use the system tray icon or press Win+V to open PastePaw."
        );
        assert_eq!(
            already_running_message_for("Super+V", crate::ui::i18n::AppLocale::ZhCn),
            "请通过系统托盘图标或按下 Super+V 打开 PastePaw。"
        );
    }

    #[test]
    fn lock_failed_notice_preserves_error_detail() {
        let notice = lock_failed_notice("XDG_RUNTIME_DIR is not set");
        assert!(notice.is_error);
        assert_eq!(notice.detail.as_deref(), Some("XDG_RUNTIME_DIR is not set"));
    }
}

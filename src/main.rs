#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::io::IsTerminal;
use std::process::ExitCode;
use std::sync::Arc;

use gpui::{App, QuitMode, WindowHandle, prelude::*};
use gpui_platform::application;
use tracing_subscriber::EnvFilter;

use pastepaw_rust::core::clipboard::{self, ClipboardEvent, ClipboardPayload};
use pastepaw_rust::core::HistoryStore;
use pastepaw_rust::ui::history::MainView;
use pastepaw_rust::ui::hotkey::{self, HotkeyEvent, HotkeyStatus};
use pastepaw_rust::ui::i18n;
use pastepaw_rust::ui::settings::SettingsView;
use pastepaw_rust::ui::shared::theme;
use pastepaw_rust::ui::single_instance::{self, AcquireResult};
use pastepaw_rust::ui::tray::{self, TrayEvent};
use pastepaw_rust::ui::window_shell;

enum ShellEvent {
    ToggleHistory,
    SaveHistory,
    OpenSettings,
    SettingsChanged,
    HotkeyStatusChanged(HotkeyStatus),
    ClipboardCaptured(ClipboardEvent),
    Quit,
}

fn init_tracing() {
    let default_filter = if cfg!(debug_assertions) {
        "warn,pastepaw_rust=debug"
    } else {
        "warn,pastepaw_rust=info"
    };
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(default_filter));

    tracing_subscriber::fmt()
        .compact()
        .with_env_filter(filter)
        .with_writer(std::io::stdout)
        .with_ansi(std::io::stdout().is_terminal())
        .init();
}

fn main() -> ExitCode {
    init_tracing();
    i18n::init();
    let (initial_theme_mode, initial_tray_icon_mode) = theme::init();
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        profile = if cfg!(debug_assertions) { "debug" } else { "release" },
        "starting pastepaw-rust"
    );

    let _instance_guard = match single_instance::acquire() {
        AcquireResult::Acquired(guard) => {
            tracing::info!("single-instance lock acquired");
            guard
        }
        AcquireResult::AlreadyRunning => {
            let notice = single_instance::already_running_notice();
            tracing::warn!(heading = notice.heading, message = notice.message, "another instance is already running");
            single_instance::show_notice(notice);
            return ExitCode::SUCCESS;
        }
        AcquireResult::Failed(err) => {
            let notice = single_instance::lock_failed_notice(&err);
            tracing::error!(heading = notice.heading, error = %err, "single-instance lock failed");
            single_instance::show_notice(notice);
            return ExitCode::FAILURE;
        }
    };

    if let Err(err) = clipboard::check_platform_ready() {
        let notice = single_instance::shell_helper_unavailable_notice(&err);
        tracing::error!(heading = notice.heading, error = %err, "platform readiness check failed");
        single_instance::show_notice(notice);
        return ExitCode::FAILURE;
    }
    tracing::info!("platform readiness check passed");

    let history_store = match HistoryStore::open_default() {
        Ok(store) => store,
        Err(err) => {
            let notice = single_instance::history_load_failed_notice(&err.to_string());
            tracing::error!(heading = notice.heading, error = %err, "failed to open history store");
            single_instance::show_notice(notice);
            return ExitCode::FAILURE;
        }
    };

    application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            let history_store = cx.new(|_| history_store);
            window_shell::register_panel();
            let clipboard_events = clipboard::spawn();
            let (tray_events, tray_handle) =
                tray::spawn(initial_theme_mode, initial_tray_icon_mode);
            let (hotkey_events, hotkey_handle) = hotkey::spawn();
            let (tx, rx) = async_channel::unbounded();
            let settings_tx = tx.clone();

            let clipboard_tx = tx.clone();
            cx.spawn(async move |_| {
                while let Ok(event) = clipboard_events.recv().await {
                    if clipboard_tx
                        .send(ShellEvent::ClipboardCaptured(event))
                        .await
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();

            let tray_tx = tx.clone();
            cx.spawn(async move |_| {
                while let Ok(event) = tray_events.recv().await {
                    let shell_event = match event {
                        TrayEvent::ToggleHistory => ShellEvent::ToggleHistory,
                        TrayEvent::SaveHistory => ShellEvent::SaveHistory,
                        TrayEvent::OpenSettings => ShellEvent::OpenSettings,
                        TrayEvent::Quit => ShellEvent::Quit,
                    };
                    if tray_tx.send(shell_event).await.is_err() {
                        break;
                    }
                }
            })
            .detach();

            cx.spawn(async move |_| {
                while let Ok(event) = hotkey_events.recv().await {
                    let shell_event = match event {
                        HotkeyEvent::ToggleHistory => ShellEvent::ToggleHistory,
                        HotkeyEvent::StatusChanged(status) => {
                            ShellEvent::HotkeyStatusChanged(status)
                        }
                    };
                    if tx.send(shell_event).await.is_err() {
                        break;
                    }
                }
            })
            .detach();

            cx.spawn(async move |cx| {
                let mut history_window: Option<WindowHandle<MainView>> = None;
                let mut settings_window: Option<WindowHandle<SettingsView>> = None;

                while let Ok(event) = rx.recv().await {
                    match event {
                        ShellEvent::ToggleHistory => {
                            let closed_existing = history_window.take().is_some_and(|handle| {
                                handle
                                    .update(cx, |_, window, _| window.remove_window())
                                    .is_ok()
                                    && {
                                        window_shell::restore_focus();
                                        true
                                    }
                            });

                            if !closed_existing {
                                let store = history_store.clone();
                                let open_settings_tx = settings_tx.clone();
                                let on_open_settings = Arc::new(move || {
                                    let _ = open_settings_tx.try_send(ShellEvent::OpenSettings);
                                });
                                let task = cx.update(|cx| {
                                    let options = window_shell::window_options(cx);
                                    cx.open_window(options, |window, cx| {
                                        cx.new(|cx| {
                                            MainView::new(store, on_open_settings, window, cx)
                                        })
                                    })
                                });
                                match task.await {
                                    Ok(handle) => {
                                        let _ = handle.update(cx, |_, window, cx| {
                                            window.activate_window();
                                            cx.activate(true);
                                        });
                                        history_window = Some(handle);
                                        tracing::info!("history panel opened");
                                    }
                                    Err(err) => {
                                        tracing::error!(error = %format!("{err:#}"), "failed to open history panel");
                                    }
                                }
                            } else {
                                tracing::info!("history panel closed");
                            }
                        }
                        ShellEvent::SaveHistory => {
                            let result = history_store.update(cx, |store, _| store.save());
                            match result {
                                Ok(report) => {
                                    tracing::info!(
                                        default_saved = report.default_saved,
                                        groups_saved = report.groups_saved,
                                        groups_deleted = report.groups_deleted,
                                        groups_meta_saved = report.groups_meta_saved,
                                        images_deleted = report.images_deleted,
                                        "saved history"
                                    );
                                }
                                Err(err) => {
                                    tracing::error!(error = %err, "failed to save history");
                                }
                            }
                        }
                        ShellEvent::OpenSettings => {
                            let focused_existing = settings_window.is_some_and(|handle| {
                                handle
                                    .update(cx, |_, window, cx| {
                                        window.activate_window();
                                        cx.activate(true);
                                    })
                                    .is_ok()
                            });

                            if !focused_existing {
                                let handle_for_view = hotkey_handle.clone();
                                let settings_tx = settings_tx.clone();
                                let on_settings_applied = Arc::new(move || {
                                    let _ = settings_tx.try_send(ShellEvent::SettingsChanged);
                                });
                                let task = cx.update(|cx| {
                                    let options = window_shell::settings_window_options(cx);
                                    cx.open_window(options, |window, cx| {
                                        cx.new(|cx| {
                                            SettingsView::new(
                                                handle_for_view,
                                                on_settings_applied,
                                                window,
                                                cx,
                                            )
                                        })
                                    })
                                });
                                match task.await {
                                    Ok(handle) => {
                                        cx.update(|cx| cx.activate(true));
                                        settings_window = Some(handle);
                                        tracing::info!("settings window opened");
                                    }
                                    Err(err) => {
                                        tracing::error!(error = %format!("{err:#}"), "failed to open settings window");
                                    }
                                }
                            } else {
                                hotkey_handle.refresh_status();
                                tracing::info!("settings window focused");
                            }
                        }
                        ShellEvent::SettingsChanged => {
                            tray_handle.refresh_menu();
                            tray_handle
                                .set_appearance(theme::theme_mode(), theme::tray_icon_mode());
                            if let Some(handle) = history_window.as_ref() {
                                let _ = handle.update(cx, |view, window, cx| {
                                    view.refresh_locale(cx);
                                    view.refresh_theme(window, cx);
                                });
                            }
                            tracing::debug!(
                                "propagated locale, theme, and tray icon settings to tray and open history panel"
                            );
                        }
                        ShellEvent::HotkeyStatusChanged(status) => {
                            if let Some(handle) = settings_window.as_ref() {
                                let _ = handle.update(cx, |view, _, cx| {
                                    view.set_hotkey_status(status, cx);
                                });
                            }
                        }
                        ShellEvent::ClipboardCaptured(event) => {
                            let thumb_job =
                                history_store.update(cx, |store, cx| match event.payload {
                                    ClipboardPayload::Text(content) => {
                                        let bytes = content.len();
                                        let chars = content.chars().count();
                                        let source_app = event.source_app;
                                        let clip_id = store.add_text(
                                            content,
                                            source_app.clone(),
                                            event.created_at,
                                        );
                                        tracing::info!(
                                            clip_id = %clip_id.0,
                                            kind = "text",
                                            bytes,
                                            chars,
                                            source_app = %source_app,
                                            "clipboard clip captured"
                                        );
                                        cx.notify();
                                        None
                                    }
                                    ClipboardPayload::ImagePng(png_bytes) => {
                                        let bytes = png_bytes.len();
                                        let source_app = event.source_app;
                                        match store.add_image(
                                            &png_bytes,
                                            source_app.clone(),
                                            event.created_at,
                                        ) {
                                            Ok(clip_id) => {
                                                let hash =
                                                    pastepaw_rust::core::ContentHash::from_bytes(
                                                        &png_bytes,
                                                    );
                                                let paths = store.paths().clone();
                                                tracing::info!(
                                                    clip_id = %clip_id.0,
                                                    kind = "image",
                                                    bytes,
                                                    source_app = %source_app,
                                                    "clipboard clip captured"
                                                );
                                                cx.notify();
                                                Some((paths, hash))
                                            }
                                            Err(err) => {
                                                tracing::error!(
                                                    bytes,
                                                    source_app = %source_app,
                                                    error = %err,
                                                    "failed to persist captured clipboard image"
                                                );
                                                None
                                            }
                                        }
                                    }
                                });
                            if let Some((paths, hash)) = thumb_job {
                                cx.background_executor()
                                    .spawn(async move {
                                        if let Err(err) =
                                            pastepaw_rust::core::file_io::image::ensure_thumbnail(
                                                &paths, &hash,
                                            )
                                        {
                                            tracing::warn!(
                                                hash = hash.0.get(..8).unwrap_or(&hash.0),
                                                error = %err,
                                                "failed to pre-generate image thumbnail"
                                            );
                                        }
                                    })
                                    .detach();
                            }
                        }
                        ShellEvent::Quit => {
                            tracing::info!("quit requested");
                            hotkey_handle.release();
                            cx.update(|cx| cx.quit());
                            break;
                        }
                    }
                }
            })
            .detach();
        });

    tracing::info!("pastepaw-rust exited");
    ExitCode::SUCCESS
}

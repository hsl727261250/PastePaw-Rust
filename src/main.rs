#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::process::ExitCode;

use gpui::{App, QuitMode, WindowHandle, prelude::*};
use gpui_platform::application;

use pastepaw_rust::core::clipboard::{self, ClipboardEvent, ClipboardPayload};
use pastepaw_rust::core::HistoryStore;
use pastepaw_rust::ui::history::MainView;
use pastepaw_rust::ui::hotkey::{self, HotkeyEvent};
use pastepaw_rust::ui::settings::SettingsView;
use pastepaw_rust::ui::single_instance::{self, AcquireResult};
use pastepaw_rust::ui::tray::{self, TrayEvent};
use pastepaw_rust::ui::window_shell;

enum ShellEvent {
    ToggleHistory,
    SaveHistory,
    OpenSettings,
    RepairHotkey,
    ClipboardCaptured(ClipboardEvent),
    Quit,
}

fn main() -> ExitCode {
    let _instance_guard = match single_instance::acquire() {
        AcquireResult::Acquired(guard) => guard,
        AcquireResult::AlreadyRunning => {
            let notice = single_instance::already_running_notice();
            eprintln!("pastepaw-rust: {}. {}", notice.heading, notice.message);
            single_instance::show_notice(notice);
            return ExitCode::SUCCESS;
        }
        AcquireResult::Failed(err) => {
            let notice = single_instance::lock_failed_notice(&err);
            eprintln!("pastepaw-rust: {} ({err})", notice.heading);
            single_instance::show_notice(notice);
            return ExitCode::FAILURE;
        }
    };

    if let Err(err) = clipboard::check_platform_ready() {
        let notice = single_instance::shell_helper_unavailable_notice(&err);
        eprintln!("pastepaw-rust: {} ({err})", notice.heading);
        single_instance::show_notice(notice);
        return ExitCode::FAILURE;
    }

    let history_store = match HistoryStore::open_default() {
        Ok(store) => store,
        Err(err) => {
            let notice = single_instance::history_load_failed_notice(&err.to_string());
            eprintln!("pastepaw-rust: {} ({err})", notice.heading);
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
            let tray_events = tray::spawn();
            let (hotkey_events, hotkey_handle) = hotkey::spawn();
            let (tx, rx) = async_channel::unbounded();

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
                        TrayEvent::RepairHotkey => ShellEvent::RepairHotkey,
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
                    match event {
                        HotkeyEvent::ToggleHistory => {
                            if tx.send(ShellEvent::ToggleHistory).await.is_err() {
                                break;
                            }
                        }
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
                                let task = cx.update(|cx| {
                                    let options = window_shell::window_options(cx);
                                    cx.open_window(options, |window, cx| {
                                        cx.new(|cx| MainView::new(store, window, cx))
                                    })
                                });
                                match task.await {
                                    Ok(handle) => {
                                        let _ = handle.update(cx, |_, window, cx| {
                                            window.activate_window();
                                            cx.activate(true);
                                        });
                                        history_window = Some(handle);
                                    }
                                    Err(err) => {
                                        eprintln!("pastepaw-rust: failed to open history panel: {err:#}");
                                    }
                                }
                            }
                        }
                        ShellEvent::SaveHistory => {
                            let result = history_store.update(cx, |store, _| store.save());
                            match result {
                                Ok(report) => {
                                    eprintln!(
                                        "pastepaw-rust: saved history (default={}, folders_saved={}, folders_deleted={}, meta={}, images_deleted={})",
                                        report.default_saved,
                                        report.folders_saved,
                                        report.folders_deleted,
                                        report.folders_meta_saved,
                                        report.images_deleted
                                    );
                                }
                                Err(err) => {
                                    eprintln!("pastepaw-rust: failed to save history: {err}");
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
                                let task = cx.update(|cx| {
                                    let options = window_shell::settings_window_options(cx);
                                    cx.open_window(options, |_, cx| {
                                        cx.new(|_| SettingsView::new())
                                    })
                                });
                                match task.await {
                                    Ok(handle) => {
                                        cx.update(|cx| cx.activate(true));
                                        settings_window = Some(handle);
                                    }
                                    Err(err) => {
                                        eprintln!("pastepaw-rust: failed to open settings window: {err:#}");
                                    }
                                }
                            }
                        }
                        ShellEvent::RepairHotkey => {
                            hotkey_handle.repair();
                        }
                        ShellEvent::ClipboardCaptured(event) => {
                            history_store.update(cx, |store, cx| match event.payload {
                                ClipboardPayload::Text(content) => {
                                    store.add_text(content, event.source_app, event.created_at);
                                    cx.notify();
                                }
                                ClipboardPayload::ImagePng(png_bytes) => {
                                    match store.add_image(
                                        &png_bytes,
                                        event.source_app,
                                        event.created_at,
                                    ) {
                                        Ok(_) => cx.notify(),
                                        Err(err) => {
                                            eprintln!(
                                                "pastepaw-rust: failed to persist captured clipboard image: {err}"
                                            );
                                        }
                                    }
                                }
                            });
                        }
                        ShellEvent::Quit => {
                            hotkey_handle.release();
                            cx.update(|cx| cx.quit());
                            break;
                        }
                    }
                }
            })
            .detach();
        });

    ExitCode::SUCCESS
}

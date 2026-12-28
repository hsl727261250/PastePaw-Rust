#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use gpui::{App, QuitMode, WindowHandle, prelude::*};
use gpui_platform::application;

use pastepaw_rust::ui::history::MainView;
use pastepaw_rust::ui::settings::SettingsView;
use pastepaw_rust::ui::tray::{self, TrayEvent};
use pastepaw_rust::ui::window_shell;

fn main() {
    application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            let tray_events = tray::spawn();

            cx.spawn(async move |cx| {
                let mut history_window: Option<WindowHandle<MainView>> = None;
                let mut settings_window: Option<WindowHandle<SettingsView>> = None;

                while let Ok(event) = tray_events.recv().await {
                    match event {
                        TrayEvent::ToggleHistory => {
                            let closed_existing = history_window.take().is_some_and(|handle| {
                                handle.update(cx, |_, _, _| {}).is_ok()
                                    && {
                                        window_shell::restore_focus();
                                        handle
                                            .update(cx, |_, window, _| window.remove_window())
                                            .is_ok()
                                    }
                            });

                            if !closed_existing {
                                let task = cx.update(|cx| {
                                    let options = window_shell::window_options(cx);
                                    cx.open_window(options, |window, cx| {
                                        cx.new(|cx| MainView::new(window, cx))
                                    })
                                });
                                match task.await {
                                    Ok(handle) => {
                                        cx.update(|cx| cx.activate(true));
                                        history_window = Some(handle);
                                    }
                                    Err(err) => {
                                        eprintln!("pastepaw-rust: failed to open history panel: {err:#}");
                                    }
                                }
                            }
                        }
                        TrayEvent::OpenSettings => {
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
                        TrayEvent::Quit => {
                            cx.update(|cx| cx.quit());
                            break;
                        }
                    }
                }
            })
            .detach();
        });
}

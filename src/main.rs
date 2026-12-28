#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{App, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;

use pastepaw_rs::app::ai_service::AiService;
use pastepaw_rs::app::clip_service::ClipService;
use pastepaw_rs::app::settings_service::SettingsService;
use pastepaw_rs::app::window_controller::WindowController;
use pastepaw_rs::domain::ports::{ClipboardPort, InputInjector, WindowControl};
use pastepaw_rs::infra::ai_client::OpenAiCompatibleClient;
use pastepaw_rs::infra::settings_store::JsonSettingsStore;
use pastepaw_rs::infra::storage::clip_repo::SqliteClipRepository;
use pastepaw_rs::infra::storage::image_store::FileImageStore;
use pastepaw_rs::ui::layout;
use pastepaw_rs::ui::shell::main_view::MainView;

fn default_platform_adapters() -> (
    Arc<dyn ClipboardPort>,
    Arc<dyn InputInjector>,
    Arc<dyn WindowControl>,
) {
    #[cfg(target_os = "linux")]
    {
        use pastepaw_rs::platform::linux::{
            clipboard::LinuxClipboard, input::LinuxInputInjector, window::LinuxWindowControl,
        };
        (
            Arc::new(LinuxClipboard),
            Arc::new(LinuxInputInjector),
            Arc::new(LinuxWindowControl),
        )
    }

    #[cfg(target_os = "windows")]
    {
        use pastepaw_rs::platform::windows::{
            clipboard::WindowsClipboard, input::WindowsInputInjector,
            window::WindowsWindowControl,
        };
        (
            Arc::new(WindowsClipboard),
            Arc::new(WindowsInputInjector),
            Arc::new(WindowsWindowControl),
        )
    }
}

fn main() {
    let data_dir = PathBuf::from(".");
    let clip_repo = Arc::new(SqliteClipRepository);
    let image_store = Arc::new(FileImageStore::new(data_dir.join("images")));
    let settings_store = Arc::new(JsonSettingsStore::new(data_dir.join("settings.json")));
    let ai_client = Arc::new(OpenAiCompatibleClient);
    let (clipboard_port, input_injector, window_control) = default_platform_adapters();

    let settings_service = Arc::new(SettingsService::new(settings_store));
    let window_controller = Arc::new(WindowController::new(window_control));
    let clip_service = Arc::new(ClipService::new(
        clip_repo.clone(),
        image_store,
        clipboard_port,
        input_injector,
        settings_service.clone(),
        window_controller,
    ));
    let ai_service = Arc::new(AiService::new(
        clip_repo,
        settings_service.clone(),
        ai_client,
    ));

    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(1100.0), px(layout::WINDOW_HEIGHT)), cx);

            let clips = clip_service.clone();
            let ai = ai_service.clone();
            let settings = settings_service.clone();

            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some("pastepaw-rs".into()),
                        ..Default::default()
                    }),
                    app_id: Some("pastepaw-rs".into()),
                    ..Default::default()
                },
                move |_, cx| cx.new(|_| MainView::new(clips, ai, settings)),
            )
            .detach_and_log_err(cx);

            cx.activate(true);
        });
}

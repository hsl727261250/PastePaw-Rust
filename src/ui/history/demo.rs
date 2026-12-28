//! UI-only demo data, local display types, and asset lookup for visual inspection.

use std::path::{Path, PathBuf};

use crate::ui::shared::icons::AppIcon;

/// UI-local clip identifier used until core domain modules are introduced.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClipId(pub String);

/// UI-local clip content kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipKind {
    Text,
    Image,
}

/// UI-local timestamp in milliseconds since Unix epoch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimestampMs(pub i64);

/// UI-local clip summary used by history panel preview components.
#[derive(Debug, Clone)]
pub struct ClipSummary {
    pub id: ClipId,
    pub kind: ClipKind,
    pub preview: String,
    pub content_len: usize,
    pub image_path: Option<String>,
    pub image_size_bytes: Option<u64>,
    pub created_at: TimestampMs,
}

/// Display-only folder pill shown in the control bar.
#[derive(Debug, Clone)]
pub struct FolderPill {
    pub id: Option<&'static str>,
    pub name: &'static str,
    pub count: Option<usize>,
}

/// Display-only clip view model wrapping `ClipSummary` with PastePaw visual metadata.
#[derive(Debug, Clone)]
pub struct DisplayClip {
    pub summary: ClipSummary,
    pub source_app: &'static str,
    pub app_icon: AppIcon,
    pub image_file: Option<PathBuf>,
}

pub fn demo_folders(total_count: usize) -> Vec<FolderPill> {
    vec![
        FolderPill {
            id: None,
            name: "All Clips",
            count: Some(total_count),
        },
        FolderPill {
            id: Some("images"),
            name: "Images",
            count: None,
        },
        FolderPill {
            id: Some("url"),
            name: "URL",
            count: None,
        },
        FolderPill {
            id: Some("ai-keys"),
            name: "AI-Keys",
            count: None,
        },
        FolderPill {
            id: Some("notes"),
            name: "Notes",
            count: None,
        },
        FolderPill {
            id: Some("temp"),
            name: "Temp",
            count: None,
        },
    ]
}

fn resolve_demo_image(filename: &str) -> Option<PathBuf> {
    let relative = Path::new("dependencies/assets/demo").join(filename);
    if relative.is_file() {
        return Some(relative);
    }

    if let Ok(exe_path) = std::env::current_exe()
        && let Some(exe_dir) = exe_path.parent()
    {
        let beside_exe = exe_dir.join("assets/demo").join(filename);
        if beside_exe.is_file() {
            return Some(beside_exe);
        }
    }

    let system_path = Path::new("/usr/share/pastepaw-rust/assets/demo").join(filename);
    if system_path.is_file() {
        return Some(system_path);
    }

    let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("dependencies/assets/demo")
        .join(filename);
    if manifest_path.is_file() {
        return Some(manifest_path);
    }

    None
}

fn text_clip(
    id: &str,
    source_app: &'static str,
    app_icon: AppIcon,
    content: &str,
    minutes_ago: i64,
) -> DisplayClip {
    DisplayClip {
        summary: ClipSummary {
            id: ClipId(id.to_string()),
            kind: ClipKind::Text,
            preview: content.to_string(),
            content_len: content.chars().count(),
            image_path: None,
            image_size_bytes: None,
            created_at: TimestampMs(1_766_890_000_000 - minutes_ago * 60_000),
        },
        source_app,
        app_icon,
        image_file: None,
    }
}

fn image_clip(
    id: &str,
    source_app: &'static str,
    app_icon: AppIcon,
    filename: &str,
    minutes_ago: i64,
) -> DisplayClip {
    let image_file = resolve_demo_image(filename);
    let image_size_bytes = image_file
        .as_ref()
        .and_then(|path| std::fs::metadata(path).ok())
        .map(|meta| meta.len());

    DisplayClip {
        summary: ClipSummary {
            id: ClipId(id.to_string()),
            kind: ClipKind::Image,
            preview: String::new(),
            content_len: 0,
            image_path: image_file
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned()),
            image_size_bytes,
            created_at: TimestampMs(1_766_890_000_000 - minutes_ago * 60_000),
        },
        source_app,
        app_icon,
        image_file,
    }
}

/// Built-in demo clips inspired by `PastePaw/frontend/src/debug/demoData.ts`.
pub fn demo_clips() -> Vec<DisplayClip> {
    vec![
        image_clip(
            "demo-1",
            "Google Chrome",
            AppIcon::Browser,
            "screenshot_macos_light.png",
            1,
        ),
        text_clip(
            "demo-2",
            "Google Chrome",
            AppIcon::Browser,
            "Private - IMPORTANT!\nAll data stored locally",
            3,
        ),
        text_clip(
            "demo-3",
            "Figma",
            AppIcon::Design,
            "A beautiful clipboard history manager built with Rust + GPUI, designed for fast local recall.",
            5,
        ),
        image_clip(
            "demo-4",
            "Google Chrome",
            AppIcon::Browser,
            "screenshot_macos_dark.png",
            8,
        ),
        text_clip(
            "demo-5",
            "Code",
            AppIcon::Code,
            "pub fn open_panel(cx: &mut App) {\n    // Transparent frameless bottom dock\n    cx.activate(true);\n}",
            12,
        ),
        text_clip(
            "demo-6",
            "Windows Terminal",
            AppIcon::Terminal,
            "cargo check\ncargo run --release\ngnome-extensions list --enabled",
            15,
        ),
        text_clip(
            "demo-7",
            "Obsidian",
            AppIcon::Notes,
            "## PastePaw Notes\n\n- 100% local SQLite storage\n- Fast horizontal strip\n- AI quick prompts",
            20,
        ),
        text_clip(
            "demo-8",
            "WeChat",
            AppIcon::Chat,
            "PastePaw 是一款本地优先的剪贴板历史管理工具，基于 Rust + GPUI 构建，界面简洁轻快。",
            28,
        ),
        text_clip(
            "demo-9",
            "Outlook",
            AppIcon::Mail,
            "Hi team,\n\nPlease review the latest light-theme UI layout for PastePaw-Rust. Horizontal scrolling is enabled.\n\nBest,\nHSL",
            35,
        ),
        image_clip(
            "demo-10",
            "Snipaste",
            AppIcon::Capture,
            "screenshot_macos_light.png",
            42,
        ),
        text_clip(
            "demo-11",
            "Code",
            AppIcon::Code,
            "Ctrl+Shift+V  Toggle panel\nCtrl+F        Focus search\nEscape        Close window\nEnter         Paste selected",
            50,
        ),
        text_clip(
            "demo-12",
            "Terminal",
            AppIcon::Terminal,
            "git status -s\ngit diff --stat\ngit push origin main",
            60,
        ),
        image_clip(
            "demo-13",
            "Photoshop",
            AppIcon::Photo,
            "screenshot_macos_dark.png",
            72,
        ),
        text_clip(
            "demo-14",
            "Arc",
            AppIcon::Browser,
            "https://github.com/hsl727261250/PastePaw-Rust\nAll clipboard entries stay local on your machine.",
            85,
        ),
    ]
}

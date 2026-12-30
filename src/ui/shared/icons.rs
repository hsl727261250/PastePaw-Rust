//! Embedded app/tray PNG assets (`dependencies/assets/icons/`) and runtime UI SVG icons
//! from Google Material Symbols Rounded (`dependencies/assets/material-symbols-rounded/`).

/// App icon (`128x128.png`) shown in UI surfaces such as the Settings window.
pub const APP_ICON_PNG: &[u8] = include_bytes!("../../../dependencies/assets/icons/128x128.png");

/// Dark paw tray icon (`tray.png`) for light system panels/taskbars.
pub const TRAY_ICON_LIGHT_PNG: &[u8] = include_bytes!("../../../dependencies/assets/icons/tray.png");

/// White paw tray icon (`tray_white.png`) for dark system panels/taskbars.
pub const TRAY_ICON_DARK_PNG: &[u8] = include_bytes!("../../../dependencies/assets/icons/tray_white.png");

/// Geometric icon variants rendered in the colored clip card header bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppIcon {
    Browser,
    Design,
    Code,
    Terminal,
    Notes,
    Mail,
    Chat,
    Capture,
    Photo,
    Generic,
}

/// Maps a clip's `source_app` name to a best-effort header icon using keyword matching.
pub fn app_icon_for_source(source_app: &str) -> AppIcon {
    let lower = source_app.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return AppIcon::Generic;
    }

    const RULES: &[(AppIcon, &[&str])] = &[
        (
            AppIcon::Browser,
            &[
                "chrome", "chromium", "firefox", "edge", "safari", "arc", "brave", "vivaldi",
                "opera", "browser", "zen",
            ],
        ),
        (AppIcon::Design, &["figma", "sketch", "framer", "penpot"]),
        (
            AppIcon::Code,
            &[
                "code", "vscode", "zed", "cursor", "intellij", "rustrover", "goland", "pycharm",
                "webstorm", "clion", "rider", "neovim", "nvim", "vim", "emacs", "helix", "sublime",
                "xcode", "android studio",
            ],
        ),
        (
            AppIcon::Terminal,
            &[
                "terminal", "kitty", "alacritty", "wezterm", "ghostty", "warp", "konsole",
                "iterm", "powershell", "pwsh", "cmd", "bash", "zsh", "fish", "tmux", "ptyxis",
                "foot",
            ],
        ),
        (
            AppIcon::Notes,
            &[
                "obsidian", "notion", "notes", "logseq", "typora", "marktext", "joplin", "onenote",
                "evernote", "bear", "craft", "affine",
            ],
        ),
        (
            AppIcon::Mail,
            &["outlook", "thunderbird", "mail", "gmail", "spark", "geary"],
        ),
        (
            AppIcon::Chat,
            &[
                "wechat", "weixin", "slack", "discord", "telegram", "teams", "whatsapp", "feishu",
                "lark", "dingtalk", "qq", "signal", "matrix", "element",
            ],
        ),
        (
            AppIcon::Capture,
            &[
                "snipaste", "flameshot", "screenshot", "sharex", "greenshot", "spectacle",
                "snipping", "pixpin",
            ],
        ),
        (
            AppIcon::Photo,
            &[
                "photoshop", "gimp", "krita", "lightroom", "affinity", "inkscape", "blender",
                "preview", "image", "loupe", "photos",
            ],
        ),
    ];

    for (icon, keywords) in RULES {
        if keywords.iter().any(|kw| lower.contains(kw)) {
            return *icon;
        }
    }

    AppIcon::Generic
}

pub const SEARCH: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/search.svg");

pub const PLUS: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/add.svg");

pub const MORE_HORIZONTAL: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/more_horiz.svg");

pub const COPY: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/content_copy.svg");

pub const CHECK: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/check.svg");

pub const CLOSE: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/close.svg");

pub const WINDOW_MINIMIZE: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/chrome_minimize.svg");

pub const WINDOW_MAXIMIZE: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/chrome_maximize.svg");

pub const WINDOW_RESTORE: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/chrome_restore.svg");

pub const CHEVRON_RIGHT: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/chevron_right.svg");

pub const KEEP: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/keep.svg");

pub const PRIORITY_HIGH: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/priority_high.svg");

pub const VISIBILITY: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/visibility.svg");

pub const VISIBILITY_OFF: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/visibility_off.svg");

pub const BUILD: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/build.svg");

pub const OPEN_IN_NEW: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/open_in_new.svg");

pub fn app_icon_svg(icon: AppIcon) -> &'static [u8] {
    match icon {
        AppIcon::Browser => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/language.svg")
        }
        AppIcon::Design => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/layers.svg")
        }
        AppIcon::Code => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/code.svg")
        }
        AppIcon::Terminal => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/terminal.svg")
        }
        AppIcon::Notes => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/description.svg")
        }
        AppIcon::Mail => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/mail.svg")
        }
        AppIcon::Chat => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/chat_bubble.svg")
        }
        AppIcon::Capture => include_bytes!(
            "../../../dependencies/assets/material-symbols-rounded/center_focus_strong.svg"
        ),
        AppIcon::Photo => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/image.svg")
        }
        AppIcon::Generic => include_bytes!(
            "../../../dependencies/assets/material-symbols-rounded/content_paste.svg"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_icon_matches_known_keywords_and_falls_back_to_generic() {
        assert_eq!(app_icon_for_source("Google Chrome"), AppIcon::Browser);
        assert_eq!(app_icon_for_source("Windows Terminal"), AppIcon::Terminal);
        assert_eq!(app_icon_for_source("VSCode"), AppIcon::Code);
        assert_eq!(app_icon_for_source(""), AppIcon::Generic);
        assert_eq!(app_icon_for_source("SomeCustomTool"), AppIcon::Generic);
    }
}

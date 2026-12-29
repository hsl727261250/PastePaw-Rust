//! Inline SVG icons and embedded PNG assets copied from PastePaw (`dependencies/assets/icons/`).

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

pub const SEARCH: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>"#;

pub const PLUS: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5v14"/><path d="M5 12h14"/></svg>"#;

pub const MORE_HORIZONTAL: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="5" cy="12" r="1.4" fill="currentColor"/><circle cx="12" cy="12" r="1.4" fill="currentColor"/><circle cx="19" cy="12" r="1.4" fill="currentColor"/></svg>"#;

pub const COPY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>"#;

pub const CHECK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>"#;

pub const CLOSE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>"#;

pub fn app_icon_svg(icon: AppIcon) -> &'static [u8] {
    match icon {
        AppIcon::Browser => {
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="3.4"/><path d="M12 8.6h8.2"/><path d="M9.1 13.7 5 20.6"/><path d="M14.9 13.7 19 20.6"/></svg>"#
        }
        AppIcon::Design => {
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3 21 8.5 12 14 3 8.5Z"/><path d="m3 13 9 5.5 9-5.5"/><path d="m3 17.5 9 5.5 9-5.5"/></svg>"#
        }
        AppIcon::Code => {
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><path d="m8 8-5 4 5 4"/><path d="m16 8 5 4-5 4"/><path d="m13.5 5-3 14"/></svg>"#
        }
        AppIcon::Terminal => {
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="3"/><path d="m7.5 9.5 3 2.5-3 2.5"/><path d="M12.5 14.5h4"/></svg>"#
        }
        AppIcon::Notes => {
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><path d="M7 3h7l5 5v13H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z"/><path d="M14 3v5h5"/><path d="M9 13h6"/><path d="M9 17h4"/></svg>"#
        }
        AppIcon::Mail => {
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="18" height="14" rx="2.5"/><path d="m3.5 7 8.5 6 8.5-6"/></svg>"#
        }
        AppIcon::Chat => {
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><path d="M21 11.5a8.5 8.5 0 0 1-12.6 7.4L3 20l1.2-4.8A8.5 8.5 0 1 1 21 11.5Z"/></svg>"#
        }
        AppIcon::Capture => {
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><path d="M4 9V5h4"/><path d="M16 5h4v4"/><path d="M20 15v4h-4"/><path d="M8 19H4v-4"/><circle cx="12" cy="12" r="3"/></svg>"#
        }
        AppIcon::Photo => {
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2.5"/><circle cx="8.5" cy="9.5" r="1.6"/><path d="m21 16-5-5-6 6-2-2-5 5"/></svg>"#
        }
        AppIcon::Generic => {
            br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><rect x="8" y="2.5" width="8" height="4" rx="1.2"/><path d="M16 4.5h2a2 2 0 0 1 2 2V19a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6.5a2 2 0 0 1 2-2h2"/><path d="M8 12h8"/><path d="M8 16h5"/></svg>"#
        }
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

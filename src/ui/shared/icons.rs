//! Embedded app/tray PNG assets (`dependencies/assets/icons/`) and runtime UI SVG icons
//! from Google Material Symbols Rounded (`dependencies/assets/material-symbols-rounded/`).

/// App icon (`128x128.png`) shown in UI surfaces such as the Settings window.
pub const APP_ICON_PNG: &[u8] = include_bytes!("../../../dependencies/assets/icons/128x128.png");

/// Dark paw tray icon (`tray.png`).
pub const TRAY_ICON_DARK_PAW_PNG: &[u8] = include_bytes!("../../../dependencies/assets/icons/tray.png");

/// White paw tray icon (`tray_white.png`).
pub const TRAY_ICON_WHITE_PAW_PNG: &[u8] = include_bytes!("../../../dependencies/assets/icons/tray_white.png");

/// Geometric icon variants rendered in the colored clip card header bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppIcon {
    Browser,
    Design,
    Code,
    Terminal,
    Files,
    System,
    Media,
    Document,
    Archive,
    Database,
    Notes,
    Mail,
    Chat,
    Capture,
    Photo,
    Generic,
}

struct IconRule {
    icon: AppIcon,
    /// Matched as case-insensitive substrings (distinctive multi-char names).
    substrings: &'static [&'static str],
    /// Matched as exact ASCII alphanumeric segments (short/ambiguous names).
    tokens: &'static [&'static str],
}

/// Maps a clip's `source_app` name to a best-effort header icon using Linux/Windows app rules.
pub fn app_icon_for_source(source_app: &str) -> AppIcon {
    let lower = source_app.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return AppIcon::Generic;
    }

    let tokens: Vec<&str> = lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect();

    const RULES: &[IconRule] = &[
        IconRule {
            icon: AppIcon::Archive,
            substrings: &[
                "file-roller",
                "fileroller",
                "winrar",
                "bandizip",
                "peazip",
                "engrampa",
                "xarchiver",
                "b1freearchiver",
                "unzip",
                "winzip",
                "7zfm",
                "7zip",
                "7zgui",
                "archiver",
            ],
            tokens: &["ark", "tar", "7z", "rar", "zip", "gzip"],
        },
        IconRule {
            icon: AppIcon::Database,
            substrings: &[
                "dbeaver",
                "datagrip",
                "pgadmin",
                "postman",
                "insomnia",
                "navicat",
                "tableplus",
                "apifox",
                "hoppscotch",
                "beekeeper",
                "mysql",
                "mongodb",
                "redisinsight",
                "robo3t",
                "heidisql",
                "sqldeveloper",
                "sqlitebrowser",
                "dbgate",
            ],
            tokens: &["bruno", "ssms", "psql", "compass"],
        },
        IconRule {
            icon: AppIcon::Design,
            substrings: &[
                "figma", "sketch", "framer", "penpot", "axure", "lunacy", "canva", "mastergo",
                "pixso", "lanhu",
            ],
            tokens: &["xd"],
        },
        IconRule {
            icon: AppIcon::Code,
            substrings: &[
                "vscode",
                "vscodium",
                "codium",
                "intellij",
                "rustrover",
                "goland",
                "pycharm",
                "webstorm",
                "clion",
                "rubymine",
                "phpstorm",
                "dataspell",
                "neovim",
                "nvim",
                "emacs",
                "sublime",
                "xcode",
                "android studio",
                "androidstudio",
                "cursor",
                "windsurf",
                "antigravity",
                "devenv",
                "visualstudio",
                "notepad++",
                "notepadplusplus",
                "qtcreator",
                "kdevelop",
                "geany",
                "lapce",
                "pulsar",
                "brackets",
                "eclipse",
                "netbeans",
            ],
            tokens: &["code", "winc", "zed", "vim", "hx", "helix", "idea", "rider", "fleet"],
        },
        IconRule {
            icon: AppIcon::Files,
            substrings: &[
                "nautilus",
                "explorer",
                "dolphin",
                "thunar",
                "pcmanfm",
                "krusader",
                "doublecmd",
                "totalcmd",
                "dopus",
                "spacefm",
                "konqueror",
                "filemanager",
                "midnightcommander",
            ],
            tokens: &["files", "nemo", "caja", "yazi", "ranger", "lf", "mc"],
        },
        IconRule {
            icon: AppIcon::Terminal,
            substrings: &[
                "terminal",
                "windowsterminal",
                "kitty",
                "alacritty",
                "wezterm",
                "ghostty",
                "konsole",
                "iterm",
                "powershell",
                "pwsh",
                "tmux",
                "ptyxis",
                "gnome-console",
                "tilix",
                "terminator",
                "guake",
                "yakuake",
                "tabby",
                "mobaxterm",
                "conemu",
                "cmder",
                "mintty",
                "securecrt",
                "xshell",
                "finalshell",
                "termius",
                "electerm",
            ],
            tokens: &[
                "wt", "cmd", "bash", "zsh", "fish", "foot", "warp", "kgx", "sh", "hyper",
            ],
        },
        IconRule {
            icon: AppIcon::Capture,
            substrings: &[
                "snipaste",
                "flameshot",
                "screenshot",
                "sharex",
                "greenshot",
                "spectacle",
                "snipping",
                "screenclipping",
                "pixpin",
                "ksnip",
                "shutter",
                "kazam",
                "snapshot",
                "lightshot",
                "faststone",
                "picpick",
                "gradia",
                "screencapture",
            ],
            tokens: &["grim", "slurp", "peek", "satty"],
        },
        IconRule {
            icon: AppIcon::Photo,
            substrings: &[
                "photoshop",
                "gimp",
                "krita",
                "lightroom",
                "affinity",
                "inkscape",
                "blender",
                "loupe",
                "mspaint",
                "paintdotnet",
                "paint.net",
                "irfanview",
                "xnview",
                "digikam",
                "darktable",
                "rawtherapee",
                "gthumb",
                "nomacs",
                "qimgv",
                "shotwell",
                "photos",
                "imageviewer",
                "image-viewer",
                "imageview",
                "kolourpaint",
                "pinta",
                "aseprite",
                "photopea",
                "preview",
            ],
            tokens: &["image", "paint", "eog", "eom", "imv", "feh", "sxiv", "nsxiv"],
        },
        IconRule {
            icon: AppIcon::Media,
            substrings: &[
                "totem",
                "showtime",
                "celluloid",
                "spotify",
                "netease",
                "cloudmusic",
                "qqmusic",
                "kugou",
                "kuwo",
                "rhythmbox",
                "wmplayer",
                "potplayer",
                "smplayer",
                "haruna",
                "mplayer",
                "jellyfin",
                "foobar",
                "winamp",
                "musicbee",
                "audacious",
                "clementine",
                "strawberry",
                "amberol",
                "decibels",
                "quicktime",
                "obs64",
                "obs-studio",
                "kdenlive",
                "davinci",
                "premiere",
                "aftereffects",
                "capcut",
                "jianying",
                "shotcut",
                "losslesscut",
                "handbrake",
            ],
            tokens: &["obs", "mpv", "vlc", "iina", "kodi", "plex", "aimp", "elisa"],
        },
        IconRule {
            icon: AppIcon::Document,
            substrings: &[
                "libreoffice",
                "openoffice",
                "onlyoffice",
                "soffice",
                "evince",
                "okular",
                "acrobat",
                "acrord",
                "foxit",
                "sumatrapdf",
                "pdf",
                "zathura",
                "sioyek",
                "calibre",
                "winword",
                "powerpnt",
                "excel",
                "msword",
                "mspub",
                "visio",
                "wpsoffice",
                "kingsoft",
                "wordpad",
                "abiword",
                "gnumeric",
                "scribus",
            ],
            tokens: &[
                "wps", "et", "wpp", "word", "pages", "numbers", "keynote", "mupdf", "papers",
            ],
        },
        IconRule {
            icon: AppIcon::Notes,
            substrings: &[
                "obsidian",
                "notion",
                "logseq",
                "typora",
                "marktext",
                "joplin",
                "onenote",
                "evernote",
                "affine",
                "texteditor",
                "pluma",
                "mousepad",
                "leafpad",
                "notepad",
                "stickynotes",
                "simplenote",
                "siyuan",
                "wolai",
                "yuque",
                "flowus",
                "flomo",
                "anytype",
                "capacities",
                "hepta",
                "trilium",
                "tomboy",
                "gnote",
            ],
            tokens: &["notes", "bear", "craft", "gedit", "kate", "kwrite"],
        },
        IconRule {
            icon: AppIcon::Mail,
            substrings: &[
                "outlook",
                "thunderbird",
                "gmail",
                "geary",
                "evolution",
                "mailspring",
                "foxmail",
                "mailmaster",
                "claws-mail",
                "kmail",
                "trojita",
                "superhuman",
                "canarymail",
                "airmail",
            ],
            tokens: &["mail", "spark"],
        },
        IconRule {
            icon: AppIcon::Chat,
            substrings: &[
                "wechat",
                "weixin",
                "slack",
                "discord",
                "telegram",
                "whatsapp",
                "feishu",
                "dingtalk",
                "wework",
                "wxwork",
                "skype",
                "webex",
                "mattermost",
                "zulip",
                "rocket.chat",
                "rocketchat",
                "fractal",
                "polari",
                "hexchat",
                "pidgin",
            ],
            tokens: &[
                "qq", "tim", "lark", "line", "irc", "matrix", "teams", "signal", "element", "zoom",
            ],
        },
        IconRule {
            icon: AppIcon::System,
            substrings: &[
                "control-center",
                "controlcenter",
                "systemsettings",
                "system-monitor",
                "systemmonitor",
                "gnome-settings",
                "gnome-tweaks",
                "gnome-disks",
                "dconf-editor",
                "baobab",
                "diskusage",
                "taskmgr",
                "regedit",
                "resmon",
                "perfmon",
                "devmgmt",
                "eventvwr",
                "msconfig",
                "netplwiz",
                "sysdm",
                "controlpanel",
                "settings",
                "synaptic",
                "software-center",
                "gnome-software",
                "system-config",
            ],
            tokens: &[
                "control", "services", "mmc", "gparted", "htop", "btop", "nvidia", "discover",
            ],
        },
        IconRule {
            icon: AppIcon::Browser,
            substrings: &[
                "chrome",
                "chromium",
                "firefox",
                "safari",
                "vivaldi",
                "browser",
                "msedge",
                "librewolf",
                "epiphany",
                "torbrowser",
                "waterfox",
            ],
            tokens: &["arc", "edge", "zen", "opera", "brave"],
        },
    ];

    for rule in RULES {
        if rule.substrings.iter().any(|kw| lower.contains(kw))
            || rule.tokens.iter().any(|kw| tokens.contains(kw))
        {
            return rule.icon;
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

pub const KEEP_OFF: &[u8] =
    include_bytes!("../../../dependencies/assets/material-symbols-rounded/keep_off.svg");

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
        AppIcon::Files => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/folder.svg")
        }
        AppIcon::System => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/settings.svg")
        }
        AppIcon::Media => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/movie.svg")
        }
        AppIcon::Document => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/article.svg")
        }
        AppIcon::Archive => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/folder_zip.svg")
        }
        AppIcon::Database => {
            include_bytes!("../../../dependencies/assets/material-symbols-rounded/database.svg")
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
        // Browser
        assert_eq!(app_icon_for_source("Google Chrome"), AppIcon::Browser);
        assert_eq!(app_icon_for_source("google-chrome"), AppIcon::Browser);
        assert_eq!(app_icon_for_source("org.mozilla.firefox"), AppIcon::Browser);
        assert_eq!(app_icon_for_source("msedge"), AppIcon::Browser);
        assert_eq!(app_icon_for_source("Microsoft Edge"), AppIcon::Browser);
        assert_eq!(app_icon_for_source("Arc"), AppIcon::Browser);

        // Code (including Winc vs Notepad++)
        assert_eq!(app_icon_for_source("VSCode"), AppIcon::Code);
        assert_eq!(app_icon_for_source("Code"), AppIcon::Code);
        assert_eq!(app_icon_for_source("winc"), AppIcon::Code);
        assert_eq!(app_icon_for_source("notepad++"), AppIcon::Code);

        // Files vs Code/Terminal
        assert_eq!(app_icon_for_source("org.gnome.Nautilus"), AppIcon::Files);
        assert_eq!(app_icon_for_source("explorer"), AppIcon::Files);
        assert_eq!(app_icon_for_source("doublecmd"), AppIcon::Files);
        assert_ne!(app_icon_for_source("org.gnome.Nautilus"), app_icon_for_source("winc"));

        // Terminal
        assert_eq!(app_icon_for_source("Windows Terminal"), AppIcon::Terminal);
        assert_eq!(app_icon_for_source("WindowsTerminal"), AppIcon::Terminal);
        assert_eq!(app_icon_for_source("wt"), AppIcon::Terminal);
        assert_eq!(app_icon_for_source("org.gnome.Terminal"), AppIcon::Terminal);
        assert_eq!(app_icon_for_source("org.gnome.Ptyxis"), AppIcon::Terminal);
        assert_eq!(app_icon_for_source("cmd"), AppIcon::Terminal);

        // New categories: System, Media, Document, Archive, Database
        assert_eq!(app_icon_for_source("gnome-control-center"), AppIcon::System);
        assert_eq!(app_icon_for_source("org.gnome.Settings"), AppIcon::System);
        assert_eq!(app_icon_for_source("taskmgr"), AppIcon::System);
        assert_eq!(app_icon_for_source("regedit"), AppIcon::System);
        assert_eq!(app_icon_for_source("org.gnome.Showtime"), AppIcon::Media);
        assert_eq!(app_icon_for_source("qqmusic"), AppIcon::Media);
        assert_eq!(app_icon_for_source("mpv"), AppIcon::Media);
        assert_eq!(app_icon_for_source("obs64"), AppIcon::Media);
        assert_eq!(app_icon_for_source("org.gnome.Papers"), AppIcon::Document);
        assert_eq!(app_icon_for_source("libreoffice-calc"), AppIcon::Document);
        assert_eq!(app_icon_for_source("WINWORD"), AppIcon::Document);
        assert_eq!(app_icon_for_source("EXCEL"), AppIcon::Document);
        assert_eq!(app_icon_for_source("wps"), AppIcon::Document);
        assert_eq!(app_icon_for_source("et"), AppIcon::Document);
        assert_eq!(app_icon_for_source("org.gnome.FileRoller"), AppIcon::Archive);
        assert_eq!(app_icon_for_source("7zFM"), AppIcon::Archive);
        assert_eq!(app_icon_for_source("7z"), AppIcon::Archive);
        assert_eq!(app_icon_for_source("DBeaver"), AppIcon::Database);
        assert_eq!(app_icon_for_source("Postman"), AppIcon::Database);
        assert_eq!(app_icon_for_source("ssms"), AppIcon::Database);

        // Notes (including plain text editors), Capture, Photo
        assert_eq!(app_icon_for_source("org.gnome.TextEditor"), AppIcon::Notes);
        assert_eq!(app_icon_for_source("notepad"), AppIcon::Notes);
        assert_eq!(app_icon_for_source("SnippingTool"), AppIcon::Capture);
        assert_eq!(app_icon_for_source("ScreenClippingHost"), AppIcon::Capture);
        assert_eq!(app_icon_for_source("org.gnome.Loupe"), AppIcon::Photo);
        assert_eq!(app_icon_for_source("mspaint"), AppIcon::Photo);

        // Guard against short-keyword false matches
        assert_eq!(app_icon_for_source("knowledge"), AppIcon::Generic);
        assert_eq!(app_icon_for_source("zenity"), AppIcon::Generic);
        assert_eq!(app_icon_for_source("bearer"), AppIcon::Generic);
        assert_eq!(app_icon_for_source("jobs"), AppIcon::Generic);
        assert_eq!(app_icon_for_source("barcode"), AppIcon::Generic);
        assert_eq!(app_icon_for_source("network"), AppIcon::Generic);
        assert_eq!(app_icon_for_source("football"), AppIcon::Generic);
        assert_eq!(app_icon_for_source("minecraft"), AppIcon::Generic);
        assert_eq!(app_icon_for_source("perplexity"), AppIcon::Generic);
        assert_eq!(app_icon_for_source("operation"), AppIcon::Generic);
        assert_eq!(app_icon_for_source(""), AppIcon::Generic);
        assert_eq!(app_icon_for_source("SomeCustomTool"), AppIcon::Generic);
    }
}

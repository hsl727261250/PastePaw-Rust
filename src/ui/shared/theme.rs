use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};

use gpui::{Hsla, Rgba, WindowAppearance, hsla, rgb, rgba};

use crate::core::AppSettings;

/// User-selected appearance theme mode persisted in `settings.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum ThemeMode {
    Light = 0,
    Dark = 1,
    #[default]
    System = 2,
}

impl ThemeMode {
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::System];

    pub const fn code(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }

    pub fn from_code(raw: &str) -> Option<Self> {
        match raw.trim() {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "system" => Some(Self::System),
            _ => None,
        }
    }

    fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::Light,
            1 => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn resolve(self, appearance: WindowAppearance) -> ResolvedTheme {
        match self {
            Self::Light => ResolvedTheme::Light,
            Self::Dark => ResolvedTheme::Dark,
            Self::System => ResolvedTheme::from_window_appearance(appearance),
        }
    }
}

/// Concrete resolved color palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedTheme {
    Light,
    Dark,
}

impl ResolvedTheme {
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::Dark)
    }

    pub const fn from_window_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::Dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::Light,
        }
    }
}

/// User-selected system tray icon style persisted in `settings.json`.
/// `Light` selects the white paw icon (`tray_white.png`); `Dark` selects the dark paw (`tray.png`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum TrayIconMode {
    Light = 0,
    Dark = 1,
    #[default]
    FollowTheme = 2,
}

impl TrayIconMode {
    pub const ALL: [Self; 3] = [Self::Light, Self::Dark, Self::FollowTheme];

    pub const fn code(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::FollowTheme => "follow_theme",
        }
    }

    pub fn from_code(raw: &str) -> Option<Self> {
        match raw.trim() {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "follow_theme" => Some(Self::FollowTheme),
            _ => None,
        }
    }

    fn from_u8(raw: u8) -> Self {
        match raw {
            0 => Self::Light,
            1 => Self::Dark,
            _ => Self::FollowTheme,
        }
    }

    /// Returns `true` when the white paw icon (`tray_white.png`) should be displayed.
    pub const fn use_light_icon(self, resolved_theme: ResolvedTheme) -> bool {
        match self {
            Self::Light => true,
            Self::Dark => false,
            Self::FollowTheme => matches!(resolved_theme, ResolvedTheme::Light),
        }
    }
}

static ACTIVE_THEME_MODE: AtomicU8 = AtomicU8::new(ThemeMode::System as u8);
static ACTIVE_TRAY_ICON_MODE: AtomicU8 = AtomicU8::new(TrayIconMode::FollowTheme as u8);

fn resolve_saved_theme_mode(raw: Option<&str>) -> ThemeMode {
    match raw {
        Some(code) => ThemeMode::from_code(code).unwrap_or_else(|| {
            tracing::warn!(theme = code, "unrecognized saved theme; falling back to system");
            ThemeMode::default()
        }),
        None => ThemeMode::default(),
    }
}

fn resolve_saved_tray_icon_mode(raw: Option<&str>) -> TrayIconMode {
    match raw {
        Some(code) => TrayIconMode::from_code(code).unwrap_or_else(|| {
            tracing::warn!(
                tray_icon = code,
                "unrecognized saved tray_icon; falling back to follow_theme"
            );
            TrayIconMode::default()
        }),
        None => TrayIconMode::default(),
    }
}

/// Loads saved theme and tray icon preferences from `~/.pastepaw-rust/settings.json`.
pub fn init() -> (ThemeMode, TrayIconMode) {
    let settings = AppSettings::load_default();
    let mode = resolve_saved_theme_mode(settings.theme.as_deref());
    let tray_icon = resolve_saved_tray_icon_mode(settings.tray_icon.as_deref());
    ACTIVE_THEME_MODE.store(mode as u8, Ordering::Release);
    ACTIVE_TRAY_ICON_MODE.store(tray_icon as u8, Ordering::Release);
    tracing::info!(
        theme = mode.code(),
        tray_icon = tray_icon.code(),
        "initialized theme preferences"
    );
    (mode, tray_icon)
}

/// Returns the active appearance theme mode.
pub fn theme_mode() -> ThemeMode {
    ThemeMode::from_u8(ACTIVE_THEME_MODE.load(Ordering::Acquire))
}

/// Returns the active system tray icon mode.
pub fn tray_icon_mode() -> TrayIconMode {
    TrayIconMode::from_u8(ACTIVE_TRAY_ICON_MODE.load(Ordering::Acquire))
}

/// Resolves the active concrete theme for `appearance`.
pub fn resolved(appearance: WindowAppearance) -> ResolvedTheme {
    theme_mode().resolve(appearance)
}

/// Returns the color tokens for the active theme resolved against `appearance`.
pub fn tokens(appearance: WindowAppearance) -> ThemeTokens {
    ThemeTokens::for_resolved(resolved(appearance))
}

/// Applies `mode` and `tray_icon` immediately in memory and persists them to `settings.json`.
pub fn apply(mode: ThemeMode, tray_icon: TrayIconMode) {
    ACTIVE_THEME_MODE.store(mode as u8, Ordering::Release);
    ACTIVE_TRAY_ICON_MODE.store(tray_icon as u8, Ordering::Release);
    if let Err(err) = AppSettings::update_default(|settings| {
        settings.theme = Some(mode.code().to_owned());
        settings.tray_icon = Some(tray_icon.code().to_owned());
    }) {
        tracing::error!(
            theme = mode.code(),
            tray_icon = tray_icon.code(),
            error = %err,
            "failed to persist theme settings"
        );
    }
    tracing::info!(
        theme = mode.code(),
        tray_icon = tray_icon.code(),
        "active theme settings updated"
    );
}

/// Theme color tokens shared across history, settings, notice, and window shell surfaces.
#[derive(Debug, Clone, Copy)]
pub struct ThemeTokens {
    // Shared tokens
    pub background: Rgba,
    pub surface: Rgba,
    pub border: Rgba,
    pub text_primary: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub text_on_accent: Rgba,
    pub danger: Rgba,
    pub success: Rgba,
    pub switch_track_off: Rgba,

    // Panel & card tokens
    pub panel_border: Rgba,
    pub card_bg: Rgba,
    pub card_fade_top: Rgba,
    pub card_fade_bottom: Rgba,
    pub pinned_card_bg: Rgba,
    pub pinned_card_fade_top: Rgba,
    pub pinned_card_fade_bottom: Rgba,
    pub pinned_border: Rgba,
    pub pinned_accent: Rgba,
    pub text_subtle: Rgba,
    pub header_ink: Rgba,
    pub pill_all_active: Rgba,
    pub pill_all_ring: Rgba,
    pub pill_text: Rgba,
    pub shadow_soft: Rgba,
    pub shadow_strong: Rgba,
}

impl ThemeTokens {
    pub fn light() -> Self {
        Self {
            background: rgb(0xf8fafc),
            surface: rgb(0xf1f5f9),
            border: rgb(0xe2e8f0),
            text_primary: rgb(0x0f172a),
            text_muted: rgb(0x64748b),
            accent: rgb(0x7c3aed),
            text_on_accent: rgb(0xffffff),
            danger: rgb(0xef4444),
            success: rgb(0x16a34a),
            switch_track_off: rgb(0xcbd5e1),

            panel_border: rgba(0x0f172a1c),
            card_bg: rgb(0xffffff),
            card_fade_top: rgba(0xffffff00),
            card_fade_bottom: rgb(0xffffff),
            pinned_card_bg: rgb(0xfffbeb),
            pinned_card_fade_top: rgba(0xfffbeb00),
            pinned_card_fade_bottom: rgb(0xfffbeb),
            pinned_border: rgb(0xfbbf24),
            pinned_accent: rgb(0xd97706),
            text_subtle: rgba(0x64748ba6),
            header_ink: rgba(0x000000cc),
            pill_all_active: rgb(0x475569),
            pill_all_ring: rgba(0x64748b80),
            pill_text: rgb(0xffffff),
            shadow_soft: rgba(0x0f172a14),
            shadow_strong: rgba(0x0f172a26),
        }
    }

    pub fn dark() -> Self {
        Self {
            background: rgb(0x0f172a),
            surface: rgb(0x0b1120),
            border: rgb(0x334155),
            text_primary: rgb(0xf8fafc),
            text_muted: rgb(0x94a3b8),
            accent: rgb(0xa78bfa),
            text_on_accent: rgb(0x0f172a),
            danger: rgb(0xf87171),
            success: rgb(0x4ade80),
            switch_track_off: rgb(0x475569),

            panel_border: rgba(0xf8fafc1f),
            card_bg: rgb(0x1e293b),
            card_fade_top: rgba(0x1e293b00),
            card_fade_bottom: rgb(0x1e293b),
            pinned_card_bg: rgb(0x2a2111),
            pinned_card_fade_top: rgba(0x2a211100),
            pinned_card_fade_bottom: rgb(0x2a2111),
            pinned_border: rgb(0xb45309),
            pinned_accent: rgb(0xfbbf24),
            text_subtle: rgba(0x94a3b8a6),
            header_ink: rgba(0x000000cc),
            pill_all_active: rgb(0x475569),
            pill_all_ring: rgba(0x94a3b880),
            pill_text: rgb(0xffffff),
            shadow_soft: rgba(0x0000004d),
            shadow_strong: rgba(0x00000080),
        }
    }

    pub fn for_resolved(resolved: ResolvedTheme) -> Self {
        match resolved {
            ResolvedTheme::Light => Self::light(),
            ResolvedTheme::Dark => Self::dark(),
        }
    }
}

impl Default for ThemeTokens {
    fn default() -> Self {
        Self::light()
    }
}

/// Standard 216 Web-Safe Colors palette (`{0x00, 0x33, 0x66, 0x99, 0xcc, 0xff}^3`).
pub const WEB_SAFE_COLORS: [u32; 216] = [
    // Red = 0x00
    0x000000, 0x000033, 0x000066, 0x000099, 0x0000cc, 0x0000ff,
    0x003300, 0x003333, 0x003366, 0x003399, 0x0033cc, 0x0033ff,
    0x006600, 0x006633, 0x006666, 0x006699, 0x0066cc, 0x0066ff,
    0x009900, 0x009933, 0x009966, 0x009999, 0x0099cc, 0x0099ff,
    0x00cc00, 0x00cc33, 0x00cc66, 0x00cc99, 0x00cccc, 0x00ccff,
    0x00ff00, 0x00ff33, 0x00ff66, 0x00ff99, 0x00ffcc, 0x00ffff,
    // Red = 0x33
    0x330000, 0x330033, 0x330066, 0x330099, 0x3300cc, 0x3300ff,
    0x333300, 0x333333, 0x333366, 0x333399, 0x3333cc, 0x3333ff,
    0x336600, 0x336633, 0x336666, 0x336699, 0x3366cc, 0x3366ff,
    0x339900, 0x339933, 0x339966, 0x339999, 0x3399cc, 0x3399ff,
    0x33cc00, 0x33cc33, 0x33cc66, 0x33cc99, 0x33cccc, 0x33ccff,
    0x33ff00, 0x33ff33, 0x33ff66, 0x33ff99, 0x33ffcc, 0x33ffff,
    // Red = 0x66
    0x660000, 0x660033, 0x660066, 0x660099, 0x6600cc, 0x6600ff,
    0x663300, 0x663333, 0x663366, 0x663399, 0x6633cc, 0x6633ff,
    0x666600, 0x666633, 0x666666, 0x666699, 0x6666cc, 0x6666ff,
    0x669900, 0x669933, 0x669966, 0x669999, 0x6699cc, 0x6699ff,
    0x66cc00, 0x66cc33, 0x66cc66, 0x66cc99, 0x66cccc, 0x66ccff,
    0x66ff00, 0x66ff33, 0x66ff66, 0x66ff99, 0x66ffcc, 0x66ffff,
    // Red = 0x99
    0x990000, 0x990033, 0x990066, 0x990099, 0x9900cc, 0x9900ff,
    0x993300, 0x993333, 0x993366, 0x993399, 0x9933cc, 0x9933ff,
    0x996600, 0x996633, 0x996666, 0x996699, 0x9966cc, 0x9966ff,
    0x999900, 0x999933, 0x999966, 0x999999, 0x9999cc, 0x9999ff,
    0x99cc00, 0x99cc33, 0x99cc66, 0x99cc99, 0x99cccc, 0x99ccff,
    0x99ff00, 0x99ff33, 0x99ff66, 0x99ff99, 0x99ffcc, 0x99ffff,
    // Red = 0xcc
    0xcc0000, 0xcc0033, 0xcc0066, 0xcc0099, 0xcc00cc, 0xcc00ff,
    0xcc3300, 0xcc3333, 0xcc3366, 0xcc3399, 0xcc33cc, 0xcc33ff,
    0xcc6600, 0xcc6633, 0xcc6666, 0xcc6699, 0xcc66cc, 0xcc66ff,
    0xcc9900, 0xcc9933, 0xcc9966, 0xcc9999, 0xcc99cc, 0xcc99ff,
    0xcccc00, 0xcccc33, 0xcccc66, 0xcccc99, 0xcccccc, 0xccccff,
    0xccff00, 0xccff33, 0xccff66, 0xccff99, 0xccffcc, 0xccffff,
    // Red = 0xff
    0xff0000, 0xff0033, 0xff0066, 0xff0099, 0xff00cc, 0xff00ff,
    0xff3300, 0xff3333, 0xff3366, 0xff3399, 0xff33cc, 0xff33ff,
    0xff6600, 0xff6633, 0xff6666, 0xff6699, 0xff66cc, 0xff66ff,
    0xff9900, 0xff9933, 0xff9966, 0xff9999, 0xff99cc, 0xff99ff,
    0xffcc00, 0xffcc33, 0xffcc66, 0xffcc99, 0xffcccc, 0xffccff,
    0xffff00, 0xffff33, 0xffff66, 0xffff99, 0xffffcc, 0xffffff,
];

fn relative_luminance_u32(hex: u32) -> f32 {
    let channel = |shift: u32| -> f32 {
        let s = ((hex >> shift) & 0xff) as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

fn relative_luminance_hsla(color: Hsla) -> f32 {
    let rgba: Rgba = color.into();
    let linear = |s: f32| -> f32 {
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgba.r) + 0.7152 * linear(rgba.g) + 0.0722 * linear(rgba.b)
}

/// Global chromatic, mid-range subset of `WEB_SAFE_COLORS` (excludes grays, near-black, and near-white).
static CHROMA_WEB_SAFE_COLORS: LazyLock<Vec<u32>> = LazyLock::new(|| {
    WEB_SAFE_COLORS
        .into_iter()
        .filter(|&hex| {
            let r = (hex >> 16) & 0xff;
            let g = (hex >> 8) & 0xff;
            let b = hex & 0xff;
            let chroma = r.max(g).max(b) - r.min(g).min(b);
            let lum = relative_luminance_u32(hex);
            chroma >= 0x33 && (0.05..=0.78).contains(&lum)
        })
        .collect()
});

/// Deterministic 64-bit FNV-1a hash over normalized (trimmed, lowercased) UTF-8 bytes.
fn fnv1a_hash(name: &str) -> u64 {
    const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;

    let mut hash = OFFSET_BASIS;
    for byte in name.trim().to_lowercase().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

/// Pick a deterministic RGB hex color from the global chromatic web-safe palette using FNV-1a hashing.
pub fn web_safe_color_hex_for_name(name: &str) -> u32 {
    let index = (fnv1a_hash(name) as usize) % CHROMA_WEB_SAFE_COLORS.len();
    CHROMA_WEB_SAFE_COLORS[index]
}

/// Pick a deterministic color from the global chromatic web-safe palette using FNV-1a hashing.
pub fn web_safe_color_for_name(name: &str) -> Rgba {
    rgb(web_safe_color_hex_for_name(name))
}

/// Header background color for a clip card (drawn from the global web-safe palette).
pub fn app_header_color(app_name: &str) -> Hsla {
    web_safe_color_for_name(app_name).into()
}

/// Choose dark or light foreground ink for legible contrast against `bg`.
pub fn is_light_background(bg: Hsla) -> bool {
    relative_luminance_hsla(bg) >= 0.18
}

/// Linearly interpolate two `Hsla` colors for smooth hover/focus spring transitions.
pub fn lerp_hsla(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let t = t.clamp(0.0, 1.0);
    hsla(
        from.h + (to.h - from.h) * t,
        from.s + (to.s - from.s) * t,
        from.l + (to.l - from.l) * t,
        from.a + (to.a - from.a) * t,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn web_safe_palette_has_216_unique_entries() {
        let unique: HashSet<u32> = WEB_SAFE_COLORS.into_iter().collect();
        assert_eq!(unique.len(), 216);
        for hex in WEB_SAFE_COLORS {
            assert_eq!(((hex >> 16) & 0xff) % 0x33, 0);
            assert_eq!(((hex >> 8) & 0xff) % 0x33, 0);
            assert_eq!((hex & 0xff) % 0x33, 0);
        }
        assert!(CHROMA_WEB_SAFE_COLORS.len() > 150);
    }

    #[test]
    fn app_header_colors_separate_chrome_and_winc_and_ignore_case() {
        assert_ne!(app_header_color("winc"), app_header_color("chrome"));
        assert_ne!(app_header_color("winc"), app_header_color("google-chrome"));
        assert_eq!(app_header_color("Chrome"), app_header_color("chrome"));
        assert_eq!(app_header_color("  WINC "), app_header_color("winc"));
        let hex = web_safe_color_hex_for_name("work");
        assert_eq!(Hsla::from(rgb(hex)), app_header_color("work"));
    }

    #[test]
    fn light_background_check_distinguishes_dark_and_bright_headers() {
        assert!(is_light_background(rgb(0xffcc99).into()));
        assert!(!is_light_background(rgb(0x663366).into()));
    }

    #[test]
    fn theme_and_tray_modes_resolve_and_parse_with_defaults() {
        assert_eq!(resolve_saved_theme_mode(None), ThemeMode::System);
        assert_eq!(resolve_saved_theme_mode(Some("invalid")), ThemeMode::System);
        assert_eq!(resolve_saved_theme_mode(Some("light")), ThemeMode::Light);
        assert_eq!(resolve_saved_theme_mode(Some("dark")), ThemeMode::Dark);
        assert_eq!(resolve_saved_theme_mode(Some("system")), ThemeMode::System);

        assert_eq!(resolve_saved_tray_icon_mode(None), TrayIconMode::FollowTheme);
        assert_eq!(
            resolve_saved_tray_icon_mode(Some("invalid")),
            TrayIconMode::FollowTheme
        );
        assert_eq!(resolve_saved_tray_icon_mode(Some("light")), TrayIconMode::Light);
        assert_eq!(resolve_saved_tray_icon_mode(Some("dark")), TrayIconMode::Dark);
        assert_eq!(
            resolve_saved_tray_icon_mode(Some("follow_theme")),
            TrayIconMode::FollowTheme
        );

        assert_eq!(
            ThemeMode::System.resolve(WindowAppearance::Dark),
            ResolvedTheme::Dark
        );
        assert_eq!(
            ThemeMode::System.resolve(WindowAppearance::VibrantDark),
            ResolvedTheme::Dark
        );
        assert_eq!(
            ThemeMode::System.resolve(WindowAppearance::Light),
            ResolvedTheme::Light
        );
        assert_eq!(
            ThemeMode::Light.resolve(WindowAppearance::Dark),
            ResolvedTheme::Light
        );
        assert_eq!(
            ThemeMode::Dark.resolve(WindowAppearance::Light),
            ResolvedTheme::Dark
        );

        assert!(TrayIconMode::Light.use_light_icon(ResolvedTheme::Light));
        assert!(!TrayIconMode::Dark.use_light_icon(ResolvedTheme::Dark));
        assert!(TrayIconMode::FollowTheme.use_light_icon(ResolvedTheme::Light));
        assert!(!TrayIconMode::FollowTheme.use_light_icon(ResolvedTheme::Dark));
    }

    #[test]
    fn dark_and_light_tokens_have_distinct_surfaces_and_contrast_on_accent() {
        let light = ThemeTokens::light();
        let dark = ThemeTokens::dark();
        assert_ne!(light.background, dark.background);
        assert_ne!(dark.surface, dark.card_bg);
        assert!(!is_light_background(light.accent.into()));
        assert!(is_light_background(dark.accent.into()));
        assert_eq!(dark.text_on_accent, rgb(0x0f172a));
        assert_eq!(light.text_on_accent, rgb(0xffffff));
    }
}

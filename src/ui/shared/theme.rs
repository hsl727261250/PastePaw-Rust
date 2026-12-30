use std::sync::LazyLock;

use gpui::{Hsla, Rgba, hsla, rgb, rgba};

/// Single default light theme tokens aligned with PastePaw's light screenshot.
#[derive(Debug, Clone, Copy)]
pub struct ThemeTokens {
    // Shared tokens (kept compatible with existing overlay stubs)
    pub background: Rgba,
    pub surface: Rgba,
    pub border: Rgba,
    pub text_primary: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub danger: Rgba,

    // Light main panel tokens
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
    pub search_icon: Rgba,
    pub action_add: Rgba,
    pub action_more: Rgba,
    pub pill_all_active: Rgba,
    pub pill_all_ring: Rgba,
    pub pill_text: Rgba,
    pub shadow_soft: Rgba,
    pub shadow_strong: Rgba,
}

impl Default for ThemeTokens {
    fn default() -> Self {
        Self {
            background: rgb(0xf8fafc),
            surface: rgb(0xf1f5f9),
            border: rgb(0xe2e8f0),
            text_primary: rgb(0x0f172a),
            text_muted: rgb(0x64748b),
            accent: rgb(0x7c3aed),
            danger: rgb(0xef4444),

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
            search_icon: rgb(0x3b82f6),
            action_add: rgb(0x14b8a6),
            action_more: rgb(0xd97706),
            pill_all_active: rgb(0x475569),
            pill_all_ring: rgba(0x64748b80),
            pill_text: rgb(0xffffff),
            shadow_soft: rgba(0x0f172a14),
            shadow_strong: rgba(0x0f172a26),
        }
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
}

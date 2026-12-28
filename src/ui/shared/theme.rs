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

/// Deterministic JS-compatible string hash matching PastePaw's category & app colors.
fn name_hash_index(name: &str) -> usize {
    let mut hash: i32 = 0;
    for unit in name.encode_utf16() {
        hash = (unit as i32).wrapping_add(hash.wrapping_shl(5).wrapping_sub(hash));
    }
    hash.unsigned_abs() as usize % 15
}

/// Vibrant pill background for a custom folder (Tailwind 500 palette for crisp white text).
pub fn folder_pill_color(name: &str) -> Rgba {
    const PALETTE: [u32; 15] = [
        0xef4444, // red-500
        0xf97316, // orange-500
        0xf59e0b, // amber-500
        0x22c55e, // green-500
        0x10b981, // emerald-500
        0x14b8a6, // teal-500
        0x06b6d4, // cyan-500
        0x0ea5e9, // sky-500
        0x3b82f6, // blue-500
        0x6366f1, // indigo-500
        0x8b5cf6, // violet-500
        0xa855f7, // purple-500
        0xd946ef, // fuchsia-500
        0xec4899, // pink-500
        0xf43f5e, // rose-500
    ];
    rgb(PALETTE[name_hash_index(name)])
}

/// App-hashed header color matching PastePaw's `hsl(appHue, 82%, 60%)`.
pub fn app_header_color(app_name: &str) -> Hsla {
    let index = name_hash_index(app_name);
    let hue = (index as f32) / 15.0;
    hsla(hue, 0.82, 0.60, 1.0)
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

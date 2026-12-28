use gpui::{Rgba, rgb};

/// Single default dark theme tokens for Phase 1.
#[derive(Debug, Clone, Copy)]
pub struct ThemeTokens {
    pub background: Rgba,
    pub surface: Rgba,
    pub border: Rgba,
    pub text_primary: Rgba,
    pub text_muted: Rgba,
    pub accent: Rgba,
    pub danger: Rgba,
}

impl Default for ThemeTokens {
    fn default() -> Self {
        Self {
            background: rgb(0x18181b),
            surface: rgb(0x27272a),
            border: rgb(0x3f3f46),
            text_primary: rgb(0xf4f4f5),
            text_muted: rgb(0xa1a1aa),
            accent: rgb(0x6366f1),
            danger: rgb(0xef4444),
        }
    }
}

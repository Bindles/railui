/// The built-in railui palette. Colors are 0xRRGGBB values for `gpui::rgb`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub bg: u32,
    pub panel: u32,
    pub surface: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub accent_text: u32,
    pub danger: u32,
    pub success: u32,
}

impl Theme {
    pub const DARK: Self = Self {
        bg: 0x0f172a,
        panel: 0x111827,
        surface: 0x1e293b,
        border: 0x334155,
        text: 0xf1f5f9,
        muted: 0x94a3b8,
        accent: 0x38bdf8,
        accent_text: 0x08131f,
        danger: 0xf87171,
        success: 0x4ade80,
    };
}

impl Default for Theme {
    fn default() -> Self {
        Self::DARK
    }
}

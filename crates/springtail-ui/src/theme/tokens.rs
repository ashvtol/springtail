//! Layout and type tokens (spec 008 §3). Sizes are in points (GPUI pixels).

/// HIG spacing: 20 pt window margins, 8 pt between related controls.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spacing {
    pub xs: f32,
    pub s: f32,
    pub m: f32,
    pub l: f32,
    pub xl: f32,
}

impl Default for Spacing {
    fn default() -> Self {
        Self {
            xs: 4.,
            s: 8.,
            m: 12.,
            l: 16.,
            xl: 20.,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Radius {
    pub control: f32,
    pub panel: f32,
    pub popover: f32,
}

impl Default for Radius {
    fn default() -> Self {
        Self {
            control: 6.,
            panel: 10.,
            popover: 12.,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowHeight {
    pub table: f32,
    pub table_large: f32,
    pub sidebar: f32,
}

impl Default for RowHeight {
    fn default() -> Self {
        Self {
            table: 24.,
            table_large: 28.,
            sidebar: 28.,
        }
    }
}

/// Font sizes for the macOS text styles (R-UI-01). The font family is the system UI font.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Typography {
    pub body: f32,
    pub callout: f32,
    pub caption: f32,
    pub headline: f32,
    pub title: f32,
    pub large_title: f32,
}

impl Default for Typography {
    fn default() -> Self {
        Self {
            body: 13.,
            callout: 12.,
            caption: 11.,
            headline: 13.,
            title: 15.,
            large_title: 26.,
        }
    }
}

/// The system UI font. GPUI maps ".SystemUIFont" to SF Pro on macOS.
pub const SYSTEM_FONT: &str = ".SystemUIFont";

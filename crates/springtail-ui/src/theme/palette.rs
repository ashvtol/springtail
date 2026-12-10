use super::{Appearance, Color};

/// Semantic colours mirroring macOS system colours (spec 008 §3). Views never use raw hex.
///
/// Values follow AppKit's dynamic system colours, except `secondary_label` and
/// `tertiary_label`, which are a little stronger than AppKit's so that body text meets
/// WCAG AA 4.5:1 (R-UI-16).
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    pub label: Color,
    pub secondary_label: Color,
    pub tertiary_label: Color,
    pub separator: Color,
    pub window_background: Color,
    pub content_background: Color,
    pub sidebar_background: Color,
    pub alternate_row: Color,
    pub accent: Color,
    /// Background of selected rows: the accent colour.
    pub selected_content_background: Color,
    /// Text on selected rows.
    pub selected_text: Color,
    pub allow: Color,
    pub deny: Color,
    pub ask: Color,
    /// Traffic chart: incoming and outgoing series.
    pub chart_in: Color,
    pub chart_out: Color,
}

impl Palette {
    pub fn for_appearance(a: &Appearance) -> Self {
        let p = if a.dark {
            Self::dark(a.accent)
        } else {
            Self::light(a.accent)
        };
        if a.increase_contrast {
            p.high_contrast(a.dark)
        } else {
            p
        }
    }

    fn light(accent: Color) -> Self {
        let black = Color::rgb(0x000000);
        Self {
            label: black.with_alpha(0.85),
            secondary_label: black.with_alpha(0.62),
            tertiary_label: black.with_alpha(0.45),
            separator: black.with_alpha(0.1),
            window_background: Color::rgb(0xECECEC),
            content_background: Color::rgb(0xFFFFFF),
            sidebar_background: Color::rgb(0xE8E6E8),
            alternate_row: Color::rgb(0xF4F5F5),
            accent,
            selected_content_background: accent,
            selected_text: Color::rgb(0xFFFFFF),
            allow: Color::rgb(0x28CD41),
            deny: Color::rgb(0xFF3B30),
            ask: Color::rgb(0xFF9500),
            chart_in: Color::rgb(0x007AFF),
            chart_out: Color::rgb(0xFF9500),
        }
    }

    fn dark(accent: Color) -> Self {
        let white = Color::rgb(0xFFFFFF);
        Self {
            label: white.with_alpha(0.85),
            secondary_label: white.with_alpha(0.6),
            tertiary_label: white.with_alpha(0.45),
            separator: white.with_alpha(0.1),
            window_background: Color::rgb(0x323232),
            content_background: Color::rgb(0x1E1E1E),
            sidebar_background: Color::rgb(0x2A2A2A),
            alternate_row: Color::rgb(0x262626),
            accent,
            selected_content_background: accent,
            selected_text: Color::rgb(0xFFFFFF),
            allow: Color::rgb(0x32D74B),
            deny: Color::rgb(0xFF453A),
            ask: Color::rgb(0xFF9F0A),
            chart_in: Color::rgb(0x0A84FF),
            chart_out: Color::rgb(0xFF9F0A),
        }
    }

    /// Increase Contrast: opaque labels and stronger separators (R-UI-16).
    fn high_contrast(mut self, dark: bool) -> Self {
        let ink = if dark {
            Color::rgb(0xFFFFFF)
        } else {
            Color::rgb(0x000000)
        };
        self.label = ink;
        self.secondary_label = ink.with_alpha(0.8);
        self.tertiary_label = ink.with_alpha(0.65);
        self.separator = ink.with_alpha(0.35);
        self
    }

    /// Opaque backgrounds that text is drawn on.
    pub fn text_backgrounds(&self) -> [(&'static str, Color); 4] {
        [
            ("window_background", self.window_background),
            ("content_background", self.content_background),
            ("sidebar_background", self.sidebar_background),
            ("alternate_row", self.alternate_row),
        ]
    }
}

/// sRGB colour with alpha, used for tokens and contrast maths.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn rgb(hex: u32) -> Self {
        Self {
            r: ((hex >> 16) & 0xff) as f32 / 255.0,
            g: ((hex >> 8) & 0xff) as f32 / 255.0,
            b: (hex & 0xff) as f32 / 255.0,
            a: 1.0,
        }
    }

    pub const fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    /// This colour drawn over an opaque `bg`.
    pub fn over(self, bg: Color) -> Color {
        let a = self.a;
        Color {
            r: self.r * a + bg.r * (1.0 - a),
            g: self.g * a + bg.g * (1.0 - a),
            b: self.b * a + bg.b * (1.0 - a),
            a: 1.0,
        }
    }

    /// WCAG 2.x relative luminance of the opaque colour.
    pub fn luminance(self) -> f32 {
        fn lin(c: f32) -> f32 {
            if c <= 0.039_28 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }

    /// WCAG contrast ratio of `fg` (composited over `bg`) against `bg`.
    pub fn contrast(fg: Color, bg: Color) -> f32 {
        let (a, b) = (fg.over(bg).luminance(), bg.luminance());
        let (hi, lo) = if a > b { (a, b) } else { (b, a) };
        (hi + 0.05) / (lo + 0.05)
    }
}

impl From<Color> for gpui::Hsla {
    fn from(c: Color) -> Self {
        gpui::Rgba {
            r: c.r,
            g: c.g,
            b: c.b,
            a: c.a,
        }
        .into()
    }
}

impl From<Color> for gpui::Fill {
    fn from(c: Color) -> Self {
        gpui::Hsla::from(c).into()
    }
}

impl From<Color> for gpui::Background {
    fn from(c: Color) -> Self {
        gpui::Hsla::from(c).into()
    }
}

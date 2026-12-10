//! Design tokens and semantic palette (spec 008 §3, R-UI-01, R-UI-02, R-UI-04, R-UI-16).
//!
//! Views use these tokens only: no raw hex colours or font sizes in `views/`
//! (checked by `r_ui_01_views_use_typography_tokens`).

mod appearance;
mod color;
mod palette;
mod tokens;

#[cfg(target_os = "macos")]
pub use appearance::MacSystemAppearance;
pub use appearance::{Appearance, FakeSystemAppearance, SystemAppearance};
pub use color::Color;
pub use palette::Palette;
pub use tokens::{Radius, RowHeight, SYSTEM_FONT, Spacing, Typography};

/// Everything a view needs to style itself. Stored as a GPUI global.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub appearance: Appearance,
    pub palette: Palette,
    pub spacing: Spacing,
    pub radius: Radius,
    pub row_height: RowHeight,
    pub typography: Typography,
    /// Sidebars and popovers use translucent material unless Reduce Transparency is on (R-UI-04).
    pub translucent_materials: bool,
    /// Animations (map arcs, panel slides) run unless Reduce Motion is on (R-UI-04).
    pub animations_enabled: bool,
}

impl Theme {
    pub fn from_appearance(appearance: Appearance) -> Self {
        Self {
            palette: Palette::for_appearance(&appearance),
            spacing: Spacing::default(),
            radius: Radius::default(),
            row_height: RowHeight::default(),
            typography: Typography::default(),
            translucent_materials: !appearance.reduce_transparency,
            animations_enabled: !appearance.reduce_motion,
            appearance,
        }
    }
}

impl gpui::Global for Theme {}

/// Reads the system appearance and stores the theme as a global.
pub fn install(source: &dyn SystemAppearance, cx: &mut gpui::App) {
    cx.set_global(Theme::from_appearance(source.current()));
}

pub fn theme(cx: &gpui::App) -> &Theme {
    cx.global::<Theme>()
}

#[cfg(test)]
mod tests;

/// Re-reads the system appearance and redraws every window (R-MON-08, R-UI-02).
pub fn refresh(source: &dyn SystemAppearance, cx: &mut gpui::App) {
    let next = Theme::from_appearance(source.current());
    if cx.try_global::<Theme>() != Some(&next) {
        cx.set_global(next);
        cx.refresh_windows();
    }
}

use super::Color;

/// What the OS tells us about appearance and accessibility display settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Appearance {
    pub dark: bool,
    /// The user's accent colour (System Settings → Appearance).
    pub accent: Color,
    pub reduce_transparency: bool,
    pub reduce_motion: bool,
    pub increase_contrast: bool,
}

impl Appearance {
    pub fn light() -> Self {
        Self {
            dark: false,
            accent: Color::rgb(0x007AFF),
            reduce_transparency: false,
            reduce_motion: false,
            increase_contrast: false,
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            accent: Color::rgb(0x0A84FF),
            ..Self::light()
        }
    }
}

/// Source of the system appearance (R-UI-02). Faked in tests.
pub trait SystemAppearance {
    fn current(&self) -> Appearance;
}

#[derive(Debug, Clone)]
pub struct FakeSystemAppearance(pub Appearance);

impl SystemAppearance for FakeSystemAppearance {
    fn current(&self) -> Appearance {
        self.0.clone()
    }
}

#[cfg(target_os = "macos")]
pub use mac::MacSystemAppearance;

#[cfg(target_os = "macos")]
mod mac {
    use super::{Appearance, SystemAppearance};
    use crate::theme::Color;
    use objc2_app_kit::{
        NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSColor, NSColorSpace,
        NSWorkspace,
    };
    use objc2_foundation::NSArray;

    /// Reads appearance, accent colour and accessibility display options from AppKit.
    pub struct MacSystemAppearance;

    impl SystemAppearance for MacSystemAppearance {
        fn current(&self) -> Appearance {
            let ws = NSWorkspace::sharedWorkspace();
            let dark = unsafe {
                let names = NSArray::from_slice(&[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]);
                NSAppearance::currentDrawingAppearance()
                    .bestMatchFromAppearancesWithNames(&names)
                    .is_some_and(|n| &*n == NSAppearanceNameDarkAqua)
            };
            let base = if dark {
                Appearance::dark()
            } else {
                Appearance::light()
            };
            let accent = NSColor::controlAccentColor()
                .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
                .map(|c| Color {
                    r: c.redComponent() as f32,
                    g: c.greenComponent() as f32,
                    b: c.blueComponent() as f32,
                    a: 1.0,
                })
                .unwrap_or(base.accent);
            Appearance {
                dark,
                accent,
                reduce_transparency: ws.accessibilityDisplayShouldReduceTransparency(),
                reduce_motion: ws.accessibilityDisplayShouldReduceMotion(),
                increase_contrast: ws.accessibilityDisplayShouldIncreaseContrast(),
            }
        }
    }
}

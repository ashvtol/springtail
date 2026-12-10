//! Backdrop materials behind GPUI content (R-UI-03, R-UI-06).
//!
//! GPUI draws no system materials itself, so the sidebar's backdrop is an AppKit view
//! hosted with `gpui::NativeView`, which shows through where its element is painted:
//! classic sidebar vibrancy (`NSVisualEffectView`), plus a floating `NSGlassEffectView`
//! on systems that have Liquid Glass.

use gpui::{App, NativeView, Window};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Material {
    /// Liquid Glass over the sidebar vibrancy (macOS 26 and later).
    Glass,
    /// The classic translucent sidebar material.
    Vibrancy,
    /// The opaque token colour (Reduce Transparency, or no native views).
    Solid,
}

/// Which material the sidebar gets. `translucent` is false under Reduce Transparency.
pub fn sidebar_material(translucent: bool, glass_available: bool) -> Material {
    match (translucent, glass_available) {
        (false, _) => Material::Solid,
        (true, true) => Material::Glass,
        (true, false) => Material::Vibrancy,
    }
}

/// Whether this Mac has Liquid Glass (`NSGlassEffectView`, macOS 26 and later).
pub fn glass_available() -> bool {
    #[cfg(target_os = "macos")]
    {
        objc2::runtime::AnyClass::get(c"NSGlassEffectView").is_some()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// The AppKit view for `material`, attached to `window`; `None` for `Solid` or where
/// native views can't be shown (tests, other systems).
pub fn sidebar_backdrop(
    material: Material,
    window: &mut Window,
    cx: &mut App,
) -> Option<NativeView> {
    #[cfg(target_os = "macos")]
    {
        macos::backdrop(material, window, cx)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (material, window, cx);
        None
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::Material;
    use gpui::{App, NativeView, Window};
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSAutoresizingMaskOptions, NSGlassEffectView, NSVisualEffectBlendingMode,
        NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use std::ptr::NonNull;

    /// Inset of the floating glass panel from the sidebar's edges, in points.
    const GLASS_INSET: f64 = 8.;

    pub fn backdrop(material: Material, window: &mut Window, cx: &mut App) -> Option<NativeView> {
        if material == Material::Solid {
            return None;
        }
        let mtm = MainThreadMarker::new()?;
        let base = NSVisualEffectView::new(mtm);
        base.setMaterial(NSVisualEffectMaterial::Sidebar);
        base.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        base.setState(NSVisualEffectState::FollowsWindowActiveState);
        if material == Material::Glass && super::glass_available() {
            let glass = NSGlassEffectView::new(mtm);
            glass.setCornerRadius(12.);
            // Starts inset in a nominal frame and keeps its insets as GPUI resizes `base`.
            base.setFrame(NSRect::new(NSPoint::new(0., 0.), NSSize::new(200., 600.)));
            glass.setFrame(NSRect::new(
                NSPoint::new(GLASS_INSET, GLASS_INSET),
                NSSize::new(200. - 2. * GLASS_INSET, 600. - 2. * GLASS_INSET),
            ));
            glass.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable
                    | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            base.addSubview(&glass);
        }
        let ptr = NonNull::from(&*base).cast();
        // SAFETY: `base` is a live NSView in no hierarchy; GPUI retains it from here on.
        unsafe { NativeView::new(ptr, window, cx) }.ok()
    }
}

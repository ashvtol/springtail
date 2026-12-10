//! Backdrop materials behind GPUI content (R-UI-03, R-UI-06).
//!
//! GPUI draws no system materials itself, so each surface's backdrop is an AppKit view
//! hosted with `gpui::NativeView`, which shows through where its element is painted:
//! classic vibrancy (`NSVisualEffectView`), plus `NSGlassEffectView` on systems that
//! have Liquid Glass. `backdrop_for` says what each surface gets.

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

/// Which material surfaces get. `translucent` is false under Reduce Transparency.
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

/// The parts of the app that sit on a system material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    /// The monitor's source list.
    Sidebar,
    /// The monitor's toolbar strip.
    Toolbar,
    /// The group of toggle buttons at the toolbar's right end.
    ToolbarButtons,
    /// The Control Center, as a popover or a detached window.
    Panel,
}

impl Surface {
    pub const ALL: [Surface; 4] = [
        Self::Sidebar,
        Self::Toolbar,
        Self::ToolbarButtons,
        Self::Panel,
    ];
}

/// The classic vibrancy material under a surface (`NSVisualEffectMaterial`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
    Sidebar,
    Titlebar,
    Popover,
}

/// A Liquid Glass layer: `inset` points in from the surface's edges, corners `radius`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glass {
    pub inset: f64,
    pub radius: f64,
}

/// What to put behind a surface: a vibrancy base, a glass layer over it, or both.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Backdrop {
    pub base: Option<Base>,
    pub glass: Option<Glass>,
}

/// Toolbar buttons are 26 points tall in a 30-point group, so a 15-point radius is a
/// capsule.
const CAPSULE_RADIUS: f64 = 15.;

/// The backdrop for `surface` with `material`, or `None` when it paints its own colour.
pub fn backdrop_for(surface: Surface, material: Material) -> Option<Backdrop> {
    let glass = material == Material::Glass;
    let layer = |inset, radius| glass.then_some(Glass { inset, radius });
    let b = match (surface, material) {
        (_, Material::Solid) => return None,
        (Surface::Sidebar, _) => Backdrop {
            base: Some(Base::Sidebar),
            glass: layer(8., 12.),
        },
        (Surface::Toolbar, _) => Backdrop {
            base: Some(Base::Titlebar),
            glass: None,
        },
        (Surface::ToolbarButtons, Material::Vibrancy) => return None,
        (Surface::ToolbarButtons, _) => Backdrop {
            base: None,
            glass: layer(0., CAPSULE_RADIUS),
        },
        (Surface::Panel, _) => Backdrop {
            base: Some(Base::Popover),
            glass: layer(0., 0.),
        },
    };
    Some(b)
}

/// The AppKit view behind `surface`, attached to `window`. `None` when the surface
/// paints its own colour, or where native views can't be shown (tests, other systems).
pub fn backdrop(
    surface: Surface,
    material: Material,
    window: &mut Window,
    cx: &mut App,
) -> Option<NativeView> {
    let spec = backdrop_for(surface, material)?;
    #[cfg(target_os = "macos")]
    {
        macos::build(spec, window, cx)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (spec, window, cx);
        None
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{Backdrop, Base};
    use gpui::{App, NativeView, Window};
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_app_kit::{
        NSAutoresizingMaskOptions, NSGlassEffectView, NSView, NSVisualEffectBlendingMode,
        NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use std::ptr::NonNull;

    /// A nominal starting size; GPUI sets the real frame, and the glass follows it.
    const START: NSSize = NSSize::new(400., 400.);

    pub fn build(spec: Backdrop, window: &mut Window, cx: &mut App) -> Option<NativeView> {
        let mtm = MainThreadMarker::new()?;
        let glass = spec.glass.filter(|_| super::glass_available()).map(|g| {
            let view = NSGlassEffectView::new(mtm);
            view.setCornerRadius(g.radius);
            view.setFrame(NSRect::new(
                NSPoint::new(g.inset, g.inset),
                NSSize::new(START.width - 2. * g.inset, START.height - 2. * g.inset),
            ));
            view.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable
                    | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            view
        });
        let root: Retained<NSView> = match spec.base {
            Some(base) => {
                let view = NSVisualEffectView::new(mtm);
                view.setMaterial(match base {
                    Base::Sidebar => NSVisualEffectMaterial::Sidebar,
                    Base::Titlebar => NSVisualEffectMaterial::Titlebar,
                    Base::Popover => NSVisualEffectMaterial::Popover,
                });
                view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
                view.setState(NSVisualEffectState::FollowsWindowActiveState);
                view.setFrame(NSRect::new(NSPoint::new(0., 0.), START));
                if let Some(g) = &glass {
                    view.addSubview(g);
                }
                Retained::into_super(view)
            }
            // Glass on its own, in a plain view: hosted directly as the root, the glass
            // was composited over the GPUI content painted above it.
            None => {
                let glass = glass?;
                let holder = NSView::new(mtm);
                holder.setFrame(NSRect::new(NSPoint::new(0., 0.), START));
                holder.addSubview(&glass);
                holder
            }
        };
        let ptr = NonNull::from(&*root).cast();
        // SAFETY: `root` is a live NSView in no hierarchy; GPUI retains it from here on.
        unsafe { NativeView::new(ptr, window, cx) }.ok()
    }
}

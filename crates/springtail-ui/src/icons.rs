//! SF Symbols and app icons, drawn by macOS and shown as GPUI images (R-UI-05).
//!
//! AppKit draws each icon into a PNG at twice its point size (for Retina), once: the
//! result is cached per symbol, size and colour, or per app bundle and size.

use crate::desktop::app_bundle;
use gpui::{App, Global, Hsla, Image, ImageFormat};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

/// Symbol names for the app's standard actions and places.
pub mod symbols {
    pub const ALLOW: &str = "checkmark.circle";
    pub const DENY: &str = "xmark.octagon";
    pub const RULE: &str = "list.bullet.rectangle";
    pub const ALL_CONNECTIONS: &str = "network";
    pub const APPS: &str = "square.grid.2x2";
    pub const DOMAINS: &str = "globe";
    pub const COUNTRIES: &str = "flag";
    pub const FAVOURITES: &str = "star";
    pub const FAVOURITE_ON: &str = "star.fill";
    pub const INSPECTOR: &str = "info.circle";
    pub const HISTORY: &str = "chart.xyaxis.line";
    pub const MAP: &str = "map";
}

/// Draws icons to PNG bytes. `pixels` is the square size to draw at.
pub trait IconSource {
    fn symbol(&self, name: &str, pixels: u32, rgba: [u8; 4]) -> Option<Vec<u8>>;
    fn app_icon(&self, bundle: &Path, pixels: u32) -> Option<Vec<u8>>;
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Symbol(String, u32, [u8; 4]),
    App(PathBuf, u32),
}

struct Icons {
    source: Rc<dyn IconSource>,
    cache: RefCell<HashMap<Key, Option<Arc<Image>>>>,
}

impl Global for Icons {}

pub fn install(source: Rc<dyn IconSource>, cx: &mut App) {
    cx.set_global(Icons {
        source,
        cache: RefCell::default(),
    });
}

fn icons(cx: &mut App) -> &Icons {
    if !cx.has_global::<Icons>() {
        install(default_source(), cx);
    }
    cx.global::<Icons>()
}

fn default_source() -> Rc<dyn IconSource> {
    #[cfg(target_os = "macos")]
    {
        Rc::new(AppKitIcons)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Rc::new(NoIcons)
    }
}

#[cfg(not(target_os = "macos"))]
struct NoIcons;
#[cfg(not(target_os = "macos"))]
impl IconSource for NoIcons {
    fn symbol(&self, _: &str, _: u32, _: [u8; 4]) -> Option<Vec<u8>> {
        None
    }
    fn app_icon(&self, _: &Path, _: u32) -> Option<Vec<u8>> {
        None
    }
}

fn pixels(points: f32) -> u32 {
    (points * 2.).round().max(1.) as u32
}

fn lookup(
    cx: &mut App,
    key: Key,
    draw: impl FnOnce(&dyn IconSource) -> Option<Vec<u8>>,
) -> Option<Arc<Image>> {
    let icons = icons(cx);
    if let Some(hit) = icons.cache.borrow().get(&key) {
        return hit.clone();
    }
    let image =
        draw(icons.source.as_ref()).map(|png| Arc::new(Image::from_bytes(ImageFormat::Png, png)));
    icons.cache.borrow_mut().insert(key, image.clone());
    image
}

/// An SF Symbol in `color`, `points` tall, or `None` if this Mac doesn't have it.
pub fn symbol(name: &str, points: f32, color: Hsla, cx: &mut App) -> Option<Arc<Image>> {
    let rgba = color.to_rgb();
    let to8 = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
    let rgba = [to8(rgba.r), to8(rgba.g), to8(rgba.b), to8(rgba.a)];
    let px = pixels(points);
    lookup(cx, Key::Symbol(name.to_owned(), px, rgba), |s| {
        s.symbol(name, px, rgba)
    })
}

/// The icon of the app `path` belongs to (the binary or the bundle itself).
pub fn app_icon(path: &Path, points: f32, cx: &mut App) -> Option<Arc<Image>> {
    let bundle = app_bundle(path);
    let px = pixels(points);
    lookup(cx, Key::App(bundle.clone(), px), |s| {
        s.app_icon(&bundle, px)
    })
}

#[cfg(target_os = "macos")]
pub use macos::AppKitIcons;

#[cfg(target_os = "macos")]
mod macos {
    use super::IconSource;
    use objc2::rc::Retained;
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSColor, NSGraphicsContext, NSImage,
        NSImageSymbolConfiguration, NSImageSymbolScale, NSWorkspace,
    };
    use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};
    use std::path::Path;

    /// Draws with AppKit. Needs the main thread; elsewhere it draws nothing.
    pub struct AppKitIcons;

    impl IconSource for AppKitIcons {
        fn symbol(&self, name: &str, pixels: u32, rgba: [u8; 4]) -> Option<Vec<u8>> {
            MainThreadMarker::new()?;
            let base = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(name),
                None,
            )?;
            let f = |v: u8| f64::from(v) / 255.;
            let color = NSColor::colorWithSRGBRed_green_blue_alpha(
                f(rgba[0]),
                f(rgba[1]),
                f(rgba[2]),
                f(rgba[3]),
            );
            // Symbols are drawn a little smaller than the box so their tops and tails fit.
            let size = NSImageSymbolConfiguration::configurationWithPointSize_weight_scale(
                f64::from(pixels) * 0.72,
                0.0,
                NSImageSymbolScale::Medium,
            );
            let tint = NSImageSymbolConfiguration::configurationWithHierarchicalColor(&color);
            let config = size.configurationByApplyingConfiguration(&tint);
            let image = base.imageWithSymbolConfiguration(&config)?;
            to_png(&image, pixels)
        }

        fn app_icon(&self, bundle: &Path, pixels: u32) -> Option<Vec<u8>> {
            MainThreadMarker::new()?;
            if !bundle.exists() {
                return None;
            }
            let image = NSWorkspace::sharedWorkspace()
                .iconForFile(&NSString::from_str(&bundle.to_string_lossy()));
            to_png(&image, pixels)
        }
    }

    /// Draws `image` centred in a `pixels`-square transparent bitmap, keeping its shape.
    fn to_png(image: &NSImage, pixels: u32) -> Option<Vec<u8>> {
        let side = f64::from(pixels);
        let rep: Retained<NSBitmapImageRep> = unsafe {
            NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(),
                std::ptr::null_mut(),
                pixels as isize,
                pixels as isize,
                8,
                4,
                true,
                false,
                &NSString::from_str("NSDeviceRGBColorSpace"),
                0,
                0,
            )
        }?;
        let ctx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
        let NSSize { width, height } = image.size();
        let scale = if width > 0. && height > 0. {
            (side / width).min(side / height)
        } else {
            1.
        };
        let (w, h) = (width * scale, height * scale);
        let rect = NSRect::new(
            NSPoint::new((side - w) / 2., (side - h) / 2.),
            NSSize::new(w, h),
        );
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&ctx));
        image.drawInRect(rect);
        ctx.flushGraphics();
        NSGraphicsContext::restoreGraphicsState_class();
        let data = unsafe {
            rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
        }?;
        Some(data.to_vec())
    }
}

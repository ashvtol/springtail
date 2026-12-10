//! R-UI-05: SF Symbols and app icons drawn by macOS, cached as GPUI images.
use gpui::{TestAppContext, hsla};
use springtail_ui::icons::{self, IconSource, symbols};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// A one-pixel PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0x0d, 0x49, 0x44, 0x41, 0x54,
    0x78, 0x9c, 0x63, 0xf8, 0x0f, 0, 0x01, 0x01, 0x01, 0, 0x18, 0xdd, 0x8d, 0xb0, 0, 0, 0, 0, 0x49,
    0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

#[derive(Default)]
struct Counting {
    symbols: RefCell<Vec<(String, u32, [u8; 4])>>,
    apps: RefCell<Vec<PathBuf>>,
}

impl IconSource for Counting {
    fn symbol(&self, name: &str, pixels: u32, rgba: [u8; 4]) -> Option<Vec<u8>> {
        self.symbols.borrow_mut().push((name.into(), pixels, rgba));
        (name != "no.such.symbol").then(|| PNG.to_vec())
    }
    fn app_icon(&self, bundle: &Path, _pixels: u32) -> Option<Vec<u8>> {
        self.apps.borrow_mut().push(bundle.into());
        Some(PNG.to_vec())
    }
}

/// R-UI-05: each symbol is drawn once per size and colour, a missing one is not asked for
/// again, and app icons come from the app's bundle, once per bundle.
#[gpui::test]
fn r_ui_05_symbol_loader_caches(cx: &mut TestAppContext) {
    let src = Rc::new(Counting::default());
    let s2: Rc<dyn IconSource> = src.clone();
    cx.update(|cx| {
        icons::install(s2, cx);
        let blue = hsla(0.6, 0.8, 0.5, 1.);
        let a = icons::symbol(symbols::ALLOW, 16., blue, cx).expect("drawn");
        let b = icons::symbol(symbols::ALLOW, 16., blue, cx).expect("cached");
        assert!(std::sync::Arc::ptr_eq(&a, &b));
        icons::symbol(symbols::ALLOW, 16., hsla(0., 0., 0., 1.), cx);
        icons::symbol(symbols::ALLOW, 32., blue, cx);
        assert!(icons::symbol("no.such.symbol", 16., blue, cx).is_none());
        assert!(icons::symbol("no.such.symbol", 16., blue, cx).is_none());
        let bin = Path::new("/Applications/Safari.app/Contents/MacOS/Safari");
        icons::app_icon(bin, 16., cx).expect("icon");
        icons::app_icon(Path::new("/Applications/Safari.app"), 16., cx).expect("icon");
    });
    let calls = src.symbols.borrow();
    assert_eq!(calls.len(), 4, "allow ×3 variants + the missing one once");
    assert_eq!(calls[0].1, 32, "drawn at 2× for Retina");
    assert_eq!(
        *src.apps.borrow(),
        [PathBuf::from("/Applications/Safari.app")]
    );
}

/// R-UI-05: the standard actions use the symbols the spec names.
#[test]
fn r_ui_05_standard_symbol_names() {
    assert_eq!(symbols::ALLOW, "checkmark.circle");
    assert_eq!(symbols::DENY, "xmark.octagon");
    assert_eq!(symbols::RULE, "list.bullet.rectangle");
}

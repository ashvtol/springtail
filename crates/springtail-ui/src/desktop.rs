//! What the app asks of the macOS desktop: right-click menus and Finder reveals (R-UI-08).
//! Behind a trait so window tests can stand in for AppKit.

use gpui::{App, Global};
use std::path::{Path, PathBuf};
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuEntry {
    pub title: String,
    pub enabled: bool,
}

impl MenuEntry {
    pub fn new(title: &str, enabled: bool) -> Self {
        Self {
            title: title.to_owned(),
            enabled,
        }
    }
}

pub trait DesktopShell {
    /// Shows a native menu at the pointer and waits; returns the chosen entry's index.
    /// Never call this while an entity is being updated: the menu runs its own event loop.
    fn pop_up_menu(&self, entries: &[MenuEntry]) -> Option<usize>;
    /// Opens Finder with these items selected.
    fn reveal(&self, paths: &[PathBuf]);
}

struct Shell(Rc<dyn DesktopShell>);
impl Global for Shell {}

pub fn install(shell: Rc<dyn DesktopShell>, cx: &mut App) {
    cx.set_global(Shell(shell));
}

/// The installed shell; AppKit on macOS unless something else was installed.
pub fn shell(cx: &mut App) -> Rc<dyn DesktopShell> {
    if !cx.has_global::<Shell>() {
        install(default_shell(), cx);
    }
    cx.global::<Shell>().0.clone()
}

fn default_shell() -> Rc<dyn DesktopShell> {
    #[cfg(target_os = "macos")]
    {
        Rc::new(macos::AppKitShell)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Rc::new(NoShell)
    }
}

#[cfg(not(target_os = "macos"))]
struct NoShell;
#[cfg(not(target_os = "macos"))]
impl DesktopShell for NoShell {
    fn pop_up_menu(&self, _: &[MenuEntry]) -> Option<usize> {
        None
    }
    fn reveal(&self, _: &[PathBuf]) {}
}

/// The `.app` bundle a binary lives in, or the path itself when it isn't in one.
pub fn app_bundle(path: &Path) -> PathBuf {
    path.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .unwrap_or(path)
        .to_path_buf()
}

#[cfg(target_os = "macos")]
mod macos {
    use super::{DesktopShell, MenuEntry};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::{NSEvent, NSMenu, NSMenuItem, NSWorkspace};
    use objc2_foundation::{NSArray, NSString, NSURL};
    use std::cell::Cell;
    use std::path::PathBuf;

    pub struct Ivars {
        picked: Cell<Option<isize>>,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "SpringtailMenuTarget"]
        #[ivars = Ivars]
        struct Target;

        impl Target {
            #[unsafe(method(picked:))]
            fn picked(&self, sender: Option<&AnyObject>) {
                let tag = sender
                    .and_then(|s| s.downcast_ref::<NSMenuItem>())
                    .map(|item| item.tag());
                self.ivars().picked.set(tag);
            }
        }
    );

    impl Target {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(Ivars {
                picked: Cell::new(None),
            });
            unsafe { msg_send![super(this), init] }
        }
    }

    pub struct AppKitShell;

    impl DesktopShell for AppKitShell {
        fn pop_up_menu(&self, entries: &[MenuEntry]) -> Option<usize> {
            let mtm = MainThreadMarker::new()?;
            let target = Target::new(mtm);
            let menu = NSMenu::new(mtm);
            menu.setAutoenablesItems(false);
            for (i, e) in entries.iter().enumerate() {
                let item = unsafe {
                    NSMenuItem::initWithTitle_action_keyEquivalent(
                        NSMenuItem::alloc(mtm),
                        &NSString::from_str(&e.title),
                        Some(sel!(picked:)),
                        &NSString::from_str(""),
                    )
                };
                unsafe { item.setTarget(Some(&target)) };
                item.setTag(i as isize);
                item.setEnabled(e.enabled);
                menu.addItem(&item);
            }
            // Runs the menu's own loop until it closes.
            menu.popUpMenuPositioningItem_atLocation_inView(None, NSEvent::mouseLocation(), None);
            target.ivars().picked.get().map(|t| t as usize)
        }

        fn reveal(&self, paths: &[PathBuf]) {
            let urls: Vec<_> = paths
                .iter()
                .map(|p| NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy())))
                .collect();
            NSWorkspace::sharedWorkspace()
                .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&urls));
        }
    }
}

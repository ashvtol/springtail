//! Menu bar status item behind a trait (R-FND-04), so tests can click a fake.

use futures::channel::mpsc;

/// Something the user did with the menu bar status item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusItemEvent {
    Clicked,
}

/// A menu bar status item. `install` puts it in the menu bar and returns its events.
pub trait StatusItem {
    fn install(&mut self) -> mpsc::UnboundedReceiver<StatusItemEvent>;
}

/// Test double: `click()` sends a click as if the user pressed the menu bar icon.
#[derive(Default)]
pub struct FakeStatusItem {
    tx: Option<mpsc::UnboundedSender<StatusItemEvent>>,
}

impl FakeStatusItem {
    pub fn click(&self) {
        if let Some(tx) = &self.tx {
            let _ = tx.unbounded_send(StatusItemEvent::Clicked);
        }
    }
}

impl StatusItem for FakeStatusItem {
    fn install(&mut self) -> mpsc::UnboundedReceiver<StatusItemEvent> {
        let (tx, rx) = mpsc::unbounded();
        self.tx = Some(tx);
        rx
    }
}

#[cfg(target_os = "macos")]
pub use macos::MacStatusItem;

#[cfg(target_os = "macos")]
mod macos {
    //! NSStatusItem via objc2. The button's action posts to a channel the GPUI app reads.

    use super::{StatusItem, StatusItemEvent};
    use futures::channel::mpsc;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::{NSImage, NSStatusBar, NSStatusItem, NSVariableStatusItemLength};
    use objc2_foundation::NSString;

    pub struct Ivars {
        tx: mpsc::UnboundedSender<StatusItemEvent>,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "SpringtailStatusItemTarget"]
        #[ivars = Ivars]
        struct Target;

        impl Target {
            #[unsafe(method(clicked:))]
            fn clicked(&self, _sender: Option<&AnyObject>) {
                let _ = self.ivars().tx.unbounded_send(StatusItemEvent::Clicked);
            }
        }
    );

    impl Target {
        fn new(
            mtm: MainThreadMarker,
            tx: mpsc::UnboundedSender<StatusItemEvent>,
        ) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(Ivars { tx });
            unsafe { msg_send![super(this), init] }
        }
    }

    /// The real menu bar item. Must be created on the main thread.
    pub struct MacStatusItem {
        mtm: MainThreadMarker,
        item: Option<Retained<NSStatusItem>>,
        target: Option<Retained<Target>>,
    }

    impl MacStatusItem {
        pub fn new(mtm: MainThreadMarker) -> Self {
            Self {
                mtm,
                item: None,
                target: None,
            }
        }
    }

    impl StatusItem for MacStatusItem {
        fn install(&mut self) -> mpsc::UnboundedReceiver<StatusItemEvent> {
            let (tx, rx) = mpsc::unbounded();
            let target = Target::new(self.mtm, tx);
            let bar = NSStatusBar::systemStatusBar();
            let item = bar.statusItemWithLength(NSVariableStatusItemLength);
            if let Some(button) = item.button(self.mtm) {
                // SF Symbol, template image so it follows the menu bar's appearance (R-UI-05).
                let symbol = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str("network.badge.shield.half.filled"),
                    Some(&NSString::from_str("Springtail")),
                );
                match symbol {
                    Some(img) => {
                        img.setTemplate(true);
                        button.setImage(Some(&img));
                    }
                    None => button.setTitle(&NSString::from_str("ST")),
                }
                button.setToolTip(Some(&NSString::from_str("Springtail")));
                unsafe {
                    button.setTarget(Some(&target));
                    button.setAction(Some(sel!(clicked:)));
                }
            }
            self.item = Some(item);
            self.target = Some(target);
            rx
        }
    }
}

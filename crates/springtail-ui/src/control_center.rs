//! Menu bar popover (placeholder for the Control Center, R-FND-04).

use crate::status_item::{StatusItem, StatusItemEvent};
use futures::StreamExt;
use gpui::{
    App, AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Point, Render, Styled,
    Window, WindowBounds, WindowHandle, WindowKind, WindowOptions, div, px, size,
};

/// Placeholder content of the popover; becomes the widget grid in S6.
pub struct ControlCenterPopover;

impl Render for ControlCenterPopover {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().p_4().child("Control Center")
    }
}

/// Owns the status item and toggles the popover window when it is clicked.
pub struct ControlCenter {
    popover: Option<WindowHandle<ControlCenterPopover>>,
    opening: bool,
}

impl ControlCenter {
    /// Installs `item` in the menu bar and starts listening for clicks.
    pub fn start(item: &mut dyn StatusItem, cx: &mut App) -> Entity<Self> {
        let mut events = item.install();
        let this = cx.new(|_| Self {
            popover: None,
            opening: false,
        });
        let weak = this.downgrade();
        cx.spawn(async move |cx| {
            while let Some(event) = events.next().await {
                let StatusItemEvent::Clicked = event;
                if weak.update(cx, |this, cx| this.toggle(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        this
    }

    pub fn is_open(&self) -> bool {
        self.popover.is_some()
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.opening {
            return;
        }
        if let Some(handle) = self.popover.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
            cx.notify();
            return;
        }
        self.opening = true;
        let options = popover_options(cx);
        let task = cx.open_window(options, |_, cx| cx.new(|_| ControlCenterPopover));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            if let Err(err) = &result {
                log::error!("could not open Control Center popover: {err:#}");
            }
            let _ = this.update(cx, |this, cx| {
                this.opening = false;
                this.popover = result.ok();
                cx.notify();
            });
        })
        .detach();
    }
}

fn popover_options(cx: &App) -> WindowOptions {
    let popover_size = size(px(360.), px(420.));
    // Top-right, under the menu bar, where status items live. Anchoring to the exact
    // status item frame comes with the real Control Center (S6).
    let origin = cx
        .primary_display()
        .map(|d| {
            let b = d.bounds();
            Point::new(
                b.origin.x + b.size.width - popover_size.width - px(12.),
                b.origin.y + px(32.),
            )
        })
        .unwrap_or_default();
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(origin, popover_size))),
        titlebar: None,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    }
}

//! Menu bar popover: the first cut of the Control Center (R-FND-04, grows into the S6 widget grid).

use crate::menus::ShowMonitor;
use crate::monitor::inspector::{format_bytes, format_rate};
use crate::status_item::{StatusItem, StatusItemEvent};
use crate::theme::theme;
use futures::StreamExt;
use gpui::prelude::*;
use gpui::{
    App, AppContext, Bounds, Context, Entity, Global, IntoElement, ParentElement, Point, Render,
    SharedString, Styled, WeakEntity, Window, WindowBounds, WindowHandle, WindowKind,
    WindowOptions, div, px, size,
};
use std::time::Duration;

/// After the popover closes because focus left it, icon clicks are ignored for this long:
/// the click on the icon is what took focus away, so it must not reopen the popover.
const REOPEN_GUARD: Duration = Duration::from_millis(300);
use springtail_core::snapshot::CoreSnapshot;
use std::collections::HashMap;

/// How many apps the popover lists.
pub const TOP_APPS: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub struct AppUsage {
    pub name: String,
    /// Bytes in + out since capture started.
    pub bytes: u64,
}

/// What the popover shows, derived from the newest snapshot.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ControlCenterSummary {
    pub rate_in: f64,
    pub rate_out: f64,
    pub connections: usize,
    pub top_apps: Vec<AppUsage>,
}

impl ControlCenterSummary {
    pub fn from_snapshot(snap: Option<&CoreSnapshot>) -> Self {
        let Some(snap) = snap else {
            return Self::default();
        };
        let secs = (snap.delta_ms.max(1)) as f64 / 1000.0;
        let mut by_app: HashMap<String, u64> = HashMap::new();
        for c in &snap.connections {
            let name = c
                .app
                .as_ref()
                .map_or_else(|| "Unknown Process".to_owned(), |a| a.display_name.clone());
            *by_app.entry(name).or_default() += c.traffic.bytes_in + c.traffic.bytes_out;
        }
        let mut top_apps: Vec<AppUsage> = by_app
            .into_iter()
            .map(|(name, bytes)| AppUsage { name, bytes })
            .collect();
        top_apps.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
        top_apps.truncate(TOP_APPS);
        Self {
            rate_in: snap.delta.bytes_in as f64 / secs,
            rate_out: snap.delta.bytes_out as f64 / secs,
            connections: snap.connections.len(),
            top_apps,
        }
    }
}

/// Newest traffic summary, shared app-wide so the popover can show it.
#[derive(Default)]
pub struct LiveTraffic(pub ControlCenterSummary);

impl Global for LiveTraffic {}

impl LiveTraffic {
    pub fn publish(snap: &CoreSnapshot, cx: &mut App) {
        cx.set_global(LiveTraffic(ControlCenterSummary::from_snapshot(Some(snap))));
    }
}

pub struct ControlCenterPopover {
    owner: WeakEntity<ControlCenter>,
    was_active: bool,
    _observe: gpui::Subscription,
    _activation: gpui::Subscription,
}

impl ControlCenterPopover {
    fn new(owner: WeakEntity<ControlCenter>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Take focus, so that clicking anywhere else is seen as focus leaving the popover.
        cx.activate(true);
        window.activate_window();
        Self {
            owner,
            was_active: window.is_window_active(),
            _observe: cx.observe_global::<LiveTraffic>(|_, cx| cx.notify()),
            // Close like a native popover when the user clicks anywhere else.
            _activation: cx.observe_window_activation(window, |this, window, cx| {
                let active = window.is_window_active();
                if this.was_active && !active {
                    this.close(cx);
                }
                this.was_active = active;
            }),
        }
    }

    fn close(&self, cx: &mut Context<Self>) {
        let owner = self.owner.clone();
        // Defer: the popover's own window is being updated right now.
        cx.defer(move |cx| {
            let _ = owner.update(cx, |center, cx| center.dismiss(cx));
        });
    }
}

impl Render for ControlCenterPopover {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx).clone();
        let p = &t.palette;
        let summary = cx
            .try_global::<LiveTraffic>()
            .map(|l| l.0.clone())
            .unwrap_or_default();
        let max = summary.top_apps.first().map_or(1, |a| a.bytes.max(1));
        let section = |title: &'static str| {
            div()
                .text_size(px(t.typography.caption))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(p.secondary_label)
                .child(title)
        };
        let rate = |arrow: &'static str, value: f64, color: crate::theme::Color| {
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(2.))
                .p(px(t.spacing.s))
                .rounded(px(t.radius.panel))
                .bg(p.content_background)
                .child(
                    div()
                        .text_size(px(t.typography.caption))
                        .text_color(color)
                        .child(arrow),
                )
                .child(
                    div()
                        .text_size(px(t.typography.title))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child(format_rate(value)),
                )
        };
        let apps = if summary.top_apps.is_empty() {
            div()
                .text_color(p.secondary_label)
                .child("Waiting for network activity…")
                .into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(t.spacing.s))
                .children(summary.top_apps.iter().map(|a| {
                    let frac = a.bytes as f32 / max as f32;
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .child(SharedString::from(a.name.clone()))
                                .child(
                                    div()
                                        .text_color(p.secondary_label)
                                        .child(format_bytes(a.bytes)),
                                ),
                        )
                        .child(
                            div()
                                .h(px(4.))
                                .w_full()
                                .rounded(px(2.))
                                .bg(p.separator)
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(frac.max(0.02)))
                                        .rounded(px(2.))
                                        .bg(p.accent),
                                ),
                        )
                }))
                .into_any_element()
        };
        div()
            .id("control-center")
            .debug_selector(|| "control-center".into())
            .size_full()
            .flex()
            .flex_col()
            .gap(px(t.spacing.m))
            .p(px(t.spacing.l))
            .bg(p.window_background)
            .text_color(p.label)
            .text_size(px(t.typography.body))
            .font_family(crate::theme::SYSTEM_FONT)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_baseline()
                    .child(
                        div()
                            .text_size(px(t.typography.headline))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Springtail"),
                    )
                    .child(
                        div()
                            .text_size(px(t.typography.caption))
                            .text_color(p.secondary_label)
                            .child(SharedString::from(format!(
                                "{} connections",
                                summary.connections
                            ))),
                    ),
            )
            .child(
                div()
                    .debug_selector(|| "control-center-rates".into())
                    .flex()
                    .gap(px(t.spacing.s))
                    .child(rate("↓ Download", summary.rate_in, p.chart_in))
                    .child(rate("↑ Upload", summary.rate_out, p.chart_out)),
            )
            .child(section("TOP APPS"))
            .child(
                div()
                    .debug_selector(|| "control-center-top-apps".into())
                    .flex_1()
                    .child(apps),
            )
            .child(
                div()
                    .id("open-monitor")
                    .flex()
                    .justify_center()
                    .py(px(6.))
                    .rounded(px(t.radius.control))
                    .bg(p.content_background)
                    .border_1()
                    .border_color(p.separator)
                    .cursor_pointer()
                    .debug_selector(|| "control-center-open-monitor".into())
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.dispatch_action(Box::new(ShowMonitor), cx);
                        this.close(cx);
                    }))
                    .child("Open Network Monitor"),
            )
    }
}

/// Owns the status item and toggles the popover window when it is clicked.
pub struct ControlCenter {
    popover: Option<WindowHandle<ControlCenterPopover>>,
    opening: bool,
    /// Set briefly after a focus-loss close; see [`REOPEN_GUARD`].
    just_dismissed: bool,
}

impl ControlCenter {
    /// Installs `item` in the menu bar and starts listening for clicks.
    pub fn start(item: &mut dyn StatusItem, cx: &mut App) -> Entity<Self> {
        let mut events = item.install();
        let this = cx.new(|_| Self {
            popover: None,
            opening: false,
            just_dismissed: false,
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

    /// Closes the popover because focus left it or an action in it ran.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self.popover.take() else {
            return;
        };
        let _ = handle.update(cx, |_, window, _| window.remove_window());
        self.just_dismissed = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REOPEN_GUARD).await;
            let _ = this.update(cx, |this, _| this.just_dismissed = false);
        })
        .detach();
        cx.notify();
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.opening {
            return;
        }
        if self.just_dismissed {
            // This click is the one that took focus away and closed the popover.
            self.just_dismissed = false;
            return;
        }
        if let Some(handle) = self.popover.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
            cx.notify();
            return;
        }
        self.opening = true;
        let options = popover_options(cx);
        let owner = cx.weak_entity();
        let task = cx.open_window(options, move |window, cx| {
            cx.new(|cx| ControlCenterPopover::new(owner, window, cx))
        });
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

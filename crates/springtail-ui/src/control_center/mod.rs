//! Menu bar popover and Control Center widgets (R-FND-04, R-CC-01..03).

pub mod layout;
pub mod panel;

use layout::LayoutFile;
use panel::{ControlCenterLayout, ControlCenterPanel, PanelMode};

use crate::monitor::chart::TrafficSeries;
use crate::status_item::{StatusItem, StatusItemEvent};
use futures::StreamExt;
use gpui::{
    App, AppContext, Bounds, Context, Entity, Global, Point, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, px, size,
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
    /// DNS queries sent since capture started: packets out to port 53, UDP or TCP.
    /// (Encrypted DNS over HTTPS looks like any other web traffic and isn't counted.)
    pub dns_lookups: u64,
}

impl ControlCenterSummary {
    pub fn from_snapshot(snap: Option<&CoreSnapshot>) -> Self {
        let Some(snap) = snap else {
            return Self::default();
        };
        let secs = (snap.delta_ms.max(1)) as f64 / 1000.0;
        let mut by_app: HashMap<String, u64> = HashMap::new();
        let mut dns_lookups = 0;
        for c in &snap.connections {
            if c.key.remote.port == Some(DNS_PORT) {
                dns_lookups += c.traffic.packets_out;
            }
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
            dns_lookups,
        }
    }
}

const DNS_PORT: u16 = 53;

/// Newest traffic summary and the last few minutes of rates, shared app-wide so the
/// Control Center can show them.
#[derive(Default)]
pub struct LiveTraffic {
    pub summary: ControlCenterSummary,
    /// One point per snapshot, the last 5 minutes (R-CC-01 graph).
    pub series: TrafficSeries,
    last_seq: Option<u64>,
}

impl Global for LiveTraffic {}

impl LiveTraffic {
    pub fn publish(snap: &CoreSnapshot, cx: &mut App) {
        let live = cx.default_global::<LiveTraffic>();
        if live.last_seq != Some(snap.seq) {
            live.series.push(
                snap.taken_at.0,
                snap.delta.bytes_in,
                snap.delta.bytes_out,
                snap.delta_ms,
            );
            live.last_seq = Some(snap.seq);
        }
        live.summary = ControlCenterSummary::from_snapshot(Some(snap));
    }
}

/// What the graph shows for the point under the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GraphHover {
    pub seconds_ago: u64,
    pub in_per_sec: f64,
    pub out_per_sec: f64,
}

/// The point at `fraction` (0 = left edge, 1 = right edge) of the graph.
pub fn graph_hover(series: &TrafficSeries, fraction: f32) -> Option<GraphHover> {
    let latest = series.latest()?;
    let last = series.len() - 1;
    let i = ((fraction.clamp(0., 1.) * last as f32).round() as usize).min(last);
    let p = series.points().nth(i)?;
    Some(GraphHover {
        seconds_ago: latest.at_ms.saturating_sub(p.at_ms) / 1000,
        in_per_sec: p.in_per_sec,
        out_per_sec: p.out_per_sec,
    })
}

/// Owns the status item and the Control Center's windows: the popover under the icon,
/// or the detached floating window (R-CC-03).
pub struct ControlCenter {
    popover: Option<WindowHandle<ControlCenterPanel>>,
    detached: Option<WindowHandle<ControlCenterPanel>>,
    opening: bool,
    /// Set briefly after a focus-loss close; see [`REOPEN_GUARD`].
    just_dismissed: bool,
}

impl ControlCenter {
    /// Installs `item` in the menu bar and starts listening for clicks. The widget layout is
    /// read from and saved to `layout_file` (none: defaults, not saved).
    pub fn start(
        item: &mut dyn StatusItem,
        layout_file: Option<LayoutFile>,
        cx: &mut App,
    ) -> Entity<Self> {
        ControlCenterLayout::install(layout_file, cx);
        let mut events = item.install();
        let this = cx.new(|_| Self {
            popover: None,
            detached: None,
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

    pub fn is_detached(&self) -> bool {
        self.detached.is_some()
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
        if let Some(handle) = self.detached {
            // Detached: the icon brings the floating window forward instead.
            let _ = handle.update(cx, |_, window, cx| {
                cx.activate(true);
                window.activate_window();
            });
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
        self.open(PanelMode::Popover, cx);
    }

    /// Replaces the popover with a floating window that stays on top (R-CC-03).
    pub fn detach(&mut self, cx: &mut Context<Self>) {
        if self.detached.is_some() || self.opening {
            return;
        }
        if let Some(handle) = self.popover.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        }
        self.open(PanelMode::Detached, cx);
    }

    /// Closes the floating window; the icon opens the popover again.
    pub fn attach(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.detached.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
            cx.notify();
        }
    }

    fn open(&mut self, mode: PanelMode, cx: &mut Context<Self>) {
        self.opening = true;
        let options = match mode {
            PanelMode::Popover => popover_options(cx),
            PanelMode::Detached => detached_options(cx),
        };
        let owner = cx.weak_entity();
        let task = cx.open_window(options, move |window, cx| {
            let panel = cx.new(|cx| ControlCenterPanel::new(owner.clone(), mode, window, cx));
            if mode == PanelMode::Detached {
                keep_visible_when_inactive(window);
                // Closing the window with its close button attaches again.
                window.on_window_should_close(cx, move |_, cx| {
                    let owner = owner.clone();
                    cx.defer(move |cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.detached = None;
                            cx.notify();
                        });
                    });
                    true
                });
            }
            panel
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            if let Err(err) = &result {
                log::error!("could not open Control Center: {err:#}");
            }
            let _ = this.update(cx, |this, cx| {
                this.opening = false;
                match mode {
                    PanelMode::Popover => this.popover = result.ok(),
                    PanelMode::Detached => this.detached = result.ok(),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

const PANEL_WIDTH: f32 = 360.;

/// Panel height that fits `layout` without scrolling, within the screen.
fn panel_size(cx: &App) -> gpui::Size<gpui::Pixels> {
    let layout = cx
        .try_global::<ControlCenterLayout>()
        .map(|l| l.layout.clone())
        .unwrap_or_default();
    let widgets: f32 = layout
        .rows()
        .iter()
        .map(|row| row.iter().map(|w| w.height()).fold(0., f32::max) + 8.)
        .sum();
    let chrome = 116.; // header, padding, "Open Network Monitor"
    let max = cx
        .primary_display()
        .map_or(800., |d| f32::from(d.bounds().size.height) - 80.);
    size(px(PANEL_WIDTH), px((chrome + widgets).clamp(240., max)))
}

fn top_right(cx: &App, panel: gpui::Size<gpui::Pixels>) -> Point<gpui::Pixels> {
    // Top-right, under the menu bar, where status items live.
    cx.primary_display()
        .map(|d| {
            let b = d.bounds();
            Point::new(
                b.origin.x + b.size.width - panel.width - px(12.),
                b.origin.y + px(32.),
            )
        })
        .unwrap_or_default()
}

fn popover_options(cx: &App) -> WindowOptions {
    let panel = panel_size(cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            top_right(cx, panel),
            panel,
        ))),
        titlebar: None,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    }
}

fn detached_options(cx: &App) -> WindowOptions {
    let panel = panel_size(cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            top_right(cx, panel),
            panel,
        ))),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("Control Center".into()),
            ..Default::default()
        }),
        // A floating panel: above normal windows, without taking over the Dock.
        kind: WindowKind::Floating,
        is_movable: true,
        is_resizable: true,
        is_minimizable: false,
        window_min_size: Some(size(px(260.), px(240.))),
        ..Default::default()
    }
}

/// macOS hides floating panels when their app stops being the active one; the detached
/// Control Center has to stay on screen while the user works in other apps (R-CC-03).
fn keep_visible_when_inactive(window: &gpui::Window) {
    #[cfg(target_os = "macos")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        if let RawWindowHandle::AppKit(h) = handle.as_raw() {
            // SAFETY: GPUI's AppKit handle points at the window's live content view, and
            // windows are created and updated on the main thread.
            let view: &objc2_app_kit::NSView = unsafe { h.ns_view.cast().as_ref() };
            if let Some(ns_window) = view.window() {
                ns_window.setHidesOnDeactivate(false);
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}

//! The Control Center's content: a grid of widgets (R-CC-01), an Edit mode for choosing,
//! reordering and resizing them (R-CC-02), and a Detach button (R-CC-03). The same view
//! fills the menu bar popover and the detached floating window.

use super::layout::{LayoutFile, Widget, WidgetKind, WidgetLayout, WidgetSize};
use super::{ControlCenter, ControlCenterSummary, LiveTraffic, graph_hover};
use crate::menus::ShowMonitor;
use crate::monitor::chart::TrafficSeries;
use crate::monitor::inspector::{format_bytes, format_rate};
use crate::theme::{Theme, theme};
use gpui::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, Context, DispatchPhase, Global, IntoElement, MouseExitEvent,
    MouseMoveEvent, ParentElement, PathBuilder, Pixels, Render, SharedString, Styled, WeakEntity,
    Window, canvas, div, point, px, relative,
};
use std::cell::Cell;
use std::rc::Rc;

/// The widget layout, shared by the popover and the detached window, saved on every change.
#[derive(Default)]
pub struct ControlCenterLayout {
    pub layout: WidgetLayout,
    file: Option<LayoutFile>,
}

impl Global for ControlCenterLayout {}

impl ControlCenterLayout {
    /// Loads the layout from `file` (or uses the default when there is none).
    pub fn install(file: Option<LayoutFile>, cx: &mut App) {
        let layout = file.as_ref().map(LayoutFile::load).unwrap_or_default();
        cx.set_global(Self { layout, file });
    }

    pub fn edit(cx: &mut App, f: impl FnOnce(&mut WidgetLayout)) {
        let this = cx.default_global::<ControlCenterLayout>();
        f(&mut this.layout);
        if let Some(file) = &this.file
            && let Err(e) = file.save(&this.layout)
        {
            log::warn!("could not save Control Center layout: {e}");
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelMode {
    /// Under the menu bar icon; closes when focus leaves it.
    Popover,
    /// A floating window that stays on top until closed.
    Detached,
}

pub struct ControlCenterPanel {
    owner: WeakEntity<ControlCenter>,
    mode: PanelMode,
    editing: bool,
    was_active: bool,
    /// Pointer position across the graph, 0..1, while hovering it.
    hover: Option<f32>,
    graph_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Popover material, with glass on macOS 26 (R-UI-06); `None` paints the colour.
    backdrop: Option<gpui::NativeView>,
    _subscriptions: Vec<gpui::Subscription>,
}

impl ControlCenterPanel {
    pub(super) fn new(
        owner: WeakEntity<ControlCenter>,
        mode: PanelMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Take focus, so that clicking anywhere else is seen as focus leaving the popover.
        cx.activate(true);
        window.activate_window();
        let mut subs = vec![
            cx.observe_global::<LiveTraffic>(|_, cx| cx.notify()),
            cx.observe_global::<ControlCenterLayout>(|_, cx| cx.notify()),
        ];
        if mode == PanelMode::Popover {
            // Close like a native popover when the user clicks anywhere else.
            subs.push(cx.observe_window_activation(window, |this, window, cx| {
                let active = window.is_window_active();
                if this.was_active && !active {
                    this.dismiss(cx);
                }
                this.was_active = active;
            }));
        }
        let backdrop = {
            use crate::material::{Surface, backdrop, glass_available, sidebar_material};
            let t = theme(cx).clone();
            let material = sidebar_material(t.translucent_materials, glass_available());
            let view = backdrop(Surface::Panel, material, window, cx);
            if let Some(v) = &view {
                v.set_background(t.palette.window_background, cx);
            }
            view
        };
        Self {
            backdrop,
            owner,
            mode,
            editing: false,
            was_active: window.is_window_active(),
            hover: None,
            graph_bounds: Rc::new(Cell::new(None)),
            _subscriptions: subs,
        }
    }

    pub fn mode(&self) -> PanelMode {
        self.mode
    }

    pub fn is_editing(&self) -> bool {
        self.editing
    }

    fn with_owner(
        &self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut ControlCenter, &mut Context<ControlCenter>) + 'static,
    ) {
        let owner = self.owner.clone();
        // Defer: this panel's own window is being updated right now.
        cx.defer(move |cx| {
            let _ = owner.update(cx, f);
        });
    }

    fn dismiss(&self, cx: &mut Context<Self>) {
        match self.mode {
            PanelMode::Popover => self.with_owner(cx, |center, cx| center.dismiss(cx)),
            PanelMode::Detached => self.with_owner(cx, |center, cx| center.attach(cx)),
        }
    }

    pub fn set_editing(&mut self, editing: bool, cx: &mut Context<Self>) {
        self.editing = editing;
        cx.notify();
    }

    /// Points at `hover` (0..1) across the graph, or nowhere.
    pub fn set_hover(&mut self, hover: Option<f32>, cx: &mut Context<Self>) {
        if self.hover != hover {
            self.hover = hover;
            cx.notify();
        }
    }
}

impl Render for ControlCenterPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx).clone();
        let p = &t.palette;
        let (summary, series) = cx
            .try_global::<LiveTraffic>()
            .map(|l| (l.summary.clone(), l.series.clone()))
            .unwrap_or_default();
        let layout = cx
            .try_global::<ControlCenterLayout>()
            .map(|l| l.layout.clone())
            .unwrap_or_default();
        let editing = self.editing;

        let header = div()
            .flex()
            .items_center()
            .gap(px(t.spacing.s))
            .child(
                div()
                    .flex_1()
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
            )
            .child(
                small_button(&t, "cc-edit", if editing { "Done" } else { "Edit" })
                    .aria_label(if editing {
                        "Done editing widgets"
                    } else {
                        "Edit widgets"
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.editing = !this.editing;
                        cx.notify();
                    })),
            )
            .child(match self.mode {
                PanelMode::Popover => small_button(&t, "cc-detach", "Detach")
                    .aria_label("Detach into a floating window")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.with_owner(cx, |center, cx| center.detach(cx));
                    })),
                PanelMode::Detached => small_button(&t, "cc-attach", "Attach")
                    .aria_label("Attach to the menu bar")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.with_owner(cx, |center, cx| center.attach(cx));
                    })),
            });

        let rows = layout.rows().into_iter().map(|row| {
            div().flex().gap(px(t.spacing.s)).children(
                row.into_iter()
                    .map(|w| self.render_widget(w, &t, &summary, &series, editing, cx)),
            )
        });

        let hidden = layout.hidden();
        let add_row = (editing && !hidden.is_empty()).then(|| {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(t.spacing.xs))
                .child(
                    div()
                        .text_size(px(t.typography.caption))
                        .text_color(p.secondary_label)
                        .child("Add:"),
                )
                .children(hidden.into_iter().map(|kind| {
                    small_button(
                        &t,
                        &format!("cc-add-{}", kind.id()),
                        &format!("+ {}", kind.label()),
                    )
                    .aria_label(SharedString::from(format!(
                        "Add the {} widget",
                        kind.label()
                    )))
                    .on_click(move |_, _, cx| ControlCenterLayout::edit(cx, |l| l.add(kind)))
                }))
        });

        let empty = layout.widgets().is_empty().then(|| {
            div()
                .py(px(t.spacing.l))
                .text_color(p.secondary_label)
                .child(if editing {
                    "No widgets. Add one below."
                } else {
                    "No widgets. Click Edit to add some."
                })
        });

        div()
            .id("control-center")
            .debug_selector(|| "control-center".into())
            .size_full()
            .flex()
            .flex_col()
            .gap(px(t.spacing.m))
            .p(px(t.spacing.l))
            .relative()
            .map(
                |d| match self.backdrop.clone().filter(|_| t.translucent_materials) {
                    Some(view) => d.child(div().absolute().inset_0().child(view)),
                    None => d.bg(p.window_background),
                },
            )
            .text_color(p.label)
            .text_size(px(t.typography.body))
            .font_family(crate::theme::SYSTEM_FONT)
            .child(header)
            .child(
                div()
                    .id("cc-widgets")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(t.spacing.s))
                    .children(rows)
                    .children(empty)
                    .children(add_row),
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
                    .role(Role::Button)
                    .aria_label("Open Network Monitor")
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.dispatch_action(Box::new(ShowMonitor), cx);
                        if this.mode == PanelMode::Popover {
                            this.dismiss(cx);
                        }
                    }))
                    .child("Open Network Monitor"),
            )
    }
}

impl ControlCenterPanel {
    fn render_widget(
        &self,
        w: Widget,
        t: &Theme,
        summary: &ControlCenterSummary,
        series: &TrafficSeries,
        editing: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = &t.palette;
        let see_through = self.backdrop.is_some() && t.translucent_materials;
        let kind = w.kind;
        let body: AnyElement = match kind {
            WidgetKind::Rates => rates(t, summary).into_any_element(),
            WidgetKind::Graph => self.graph(t, series, cx).into_any_element(),
            WidgetKind::TopApps => top_apps(t, summary).into_any_element(),
            WidgetKind::DnsLookups => div()
                .text_size(px(t.typography.title))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(SharedString::from(summary.dns_lookups.to_string()))
                .into_any_element(),
        };
        let controls = editing.then(|| {
            let id = kind.id();
            let name = kind.label();
            let label = move |what: &str| SharedString::from(format!("{what} {name}"));
            div()
                .flex()
                .gap(px(2.))
                .child(
                    small_button(t, &format!("cc-up-{id}"), "↑")
                        .aria_label(label("Move up:"))
                        .on_click(move |_, _, cx| {
                            ControlCenterLayout::edit(cx, |l| l.move_by(kind, -1))
                        }),
                )
                .child(
                    small_button(t, &format!("cc-down-{id}"), "↓")
                        .aria_label(label("Move down:"))
                        .on_click(move |_, _, cx| {
                            ControlCenterLayout::edit(cx, |l| l.move_by(kind, 1))
                        }),
                )
                .child(
                    small_button(
                        t,
                        &format!("cc-size-{id}"),
                        if w.size == WidgetSize::Full {
                            "Narrow"
                        } else {
                            "Wide"
                        },
                    )
                    .aria_label(label("Change width:"))
                    .on_click(move |_, _, cx| {
                        ControlCenterLayout::edit(cx, |l| l.toggle_size(kind))
                    }),
                )
                .child(
                    small_button(t, &format!("cc-remove-{id}"), "Remove")
                        .aria_label(label("Remove"))
                        .on_click(move |_, _, cx| {
                            ControlCenterLayout::edit(cx, |l| l.remove(kind))
                        }),
                )
        });
        let selector = format!("cc-widget-{}", kind.id());
        div()
            .debug_selector(move || selector.clone())
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(t.spacing.xs))
            .p(px(t.spacing.s))
            .rounded(px(t.radius.panel))
            // Over a material the cards let some of it through, like the system's tiles.
            .bg(if see_through {
                p.content_background.with_alpha(0.55)
            } else {
                p.content_background
            })
            .when(editing, |d| {
                d.border_1().border_color(p.accent.with_alpha(0.5))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(t.spacing.xs))
                    .child(
                        div()
                            .text_size(px(t.typography.caption))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.secondary_label)
                            .child(kind.label().to_uppercase()),
                    )
                    .children(controls),
            )
            .child(body)
            .into_any_element()
    }

    /// The last few minutes of traffic; hovering reads out the point under the pointer.
    fn graph(&self, t: &Theme, series: &TrafficSeries, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &t.palette;
        let (cin, cout, hover_line) = (p.chart_in, p.chart_out, p.secondary_label);
        let hover = self.hover;
        let readout = hover.and_then(|f| graph_hover(series, f));
        let chart = series.clone();
        let bounds_cell = self.graph_bounds.clone();
        let this = cx.weak_entity();
        let plot = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                bounds_cell.set(Some(bounds));
                // GPUI keeps the last pointer position when the pointer leaves the window,
                // so leaving is watched for separately.
                let this = this.clone();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = this.update(cx, |this, cx| this.set_hover(None, cx));
                    }
                });
                let peak = chart.peak();
                let n = chart.len().max(2) as f32;
                for (incoming, color) in [(true, cin), (false, cout)] {
                    let mut path = PathBuilder::stroke(px(1.5));
                    for (i, pt) in chart.points().enumerate() {
                        let v = if incoming {
                            pt.in_per_sec
                        } else {
                            pt.out_per_sec
                        };
                        let x = bounds.origin.x + bounds.size.width * (i as f32 / (n - 1.));
                        let y = bounds.origin.y
                            + bounds.size.height * (1. - (v / peak) as f32 * 0.9)
                            - px(1.);
                        if i == 0 {
                            path.move_to(point(x, y))
                        } else {
                            path.line_to(point(x, y))
                        }
                    }
                    if chart.len() >= 2
                        && let Ok(path) = path.build()
                    {
                        window.paint_path(path, color);
                    }
                }
                if let Some(f) = hover {
                    let x = bounds.origin.x + bounds.size.width * f;
                    let mut line = PathBuilder::stroke(px(1.));
                    line.move_to(point(x, bounds.origin.y));
                    line.line_to(point(x, bounds.origin.y + bounds.size.height));
                    if let Ok(line) = line.build() {
                        window.paint_path(line, hover_line);
                    }
                }
            },
        )
        .size_full();
        let caption: SharedString = match readout {
            Some(h) => format!(
                "{} · ↓ {} · ↑ {}",
                if h.seconds_ago == 0 {
                    "now".to_owned()
                } else {
                    format!("{} s ago", h.seconds_ago)
                },
                format_rate(h.in_per_sec),
                format_rate(h.out_per_sec)
            )
            .into(),
            None if series.is_empty() => "Waiting for network activity…".into(),
            None => "Last 5 minutes. Point at the graph for details.".into(),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .id("cc-graph")
                    .debug_selector(|| "cc-graph".into())
                    .h(px(64.))
                    .w_full()
                    .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                        let f = this.graph_bounds.get().and_then(|b| {
                            b.contains(&e.position)
                                .then(|| (e.position.x - b.origin.x) / b.size.width)
                        });
                        this.set_hover(f, cx);
                    }))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !hovered {
                            this.set_hover(None, cx);
                        }
                    }))
                    .child(plot),
            )
            .child(
                div()
                    .when(readout.is_some(), |d| {
                        d.debug_selector(|| "cc-graph-hover".into())
                    })
                    .text_size(px(t.typography.caption))
                    .text_color(p.secondary_label)
                    .child(caption),
            )
    }
}

fn rates(t: &Theme, summary: &ControlCenterSummary) -> impl IntoElement {
    let p = &t.palette;
    let one = |arrow: &'static str, value: f64, color: crate::theme::Color| {
        div()
            .flex_1()
            // Side by side when there's room; stacked in a half-width widget.
            .min_w(px(120.))
            .flex()
            .flex_col()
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
                    .whitespace_nowrap()
                    .child(format_rate(value)),
            )
    };
    div()
        .debug_selector(|| "control-center-rates".into())
        .flex()
        .flex_wrap()
        .gap(px(t.spacing.s))
        .child(one("↓ Download", summary.rate_in, p.chart_in))
        .child(one("↑ Upload", summary.rate_out, p.chart_out))
}

fn top_apps(t: &Theme, summary: &ControlCenterSummary) -> impl IntoElement {
    let p = &t.palette;
    let max = summary.top_apps.first().map_or(1, |a| a.bytes.max(1));
    let list = if summary.top_apps.is_empty() {
        div()
            .text_color(p.secondary_label)
            .child("Waiting for network activity…")
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_col()
            .gap(px(t.spacing.xs))
            .children(summary.top_apps.iter().map(|a| {
                let frac = a.bytes as f32 / max as f32;
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .gap(px(t.spacing.xs))
                            .text_size(px(t.typography.callout))
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .child(SharedString::from(a.name.clone())),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(p.secondary_label)
                                    .child(format_bytes(a.bytes)),
                            ),
                    )
                    .child(
                        div()
                            .h(px(3.))
                            .w_full()
                            .rounded(px(2.))
                            .bg(p.separator)
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(frac.max(0.02)))
                                    .rounded(px(2.))
                                    .bg(p.accent),
                            ),
                    )
            }))
            .into_any_element()
    };
    div()
        .debug_selector(|| "control-center-top-apps".into())
        .child(list)
}

fn small_button(t: &Theme, id: &str, label: &str) -> gpui::Stateful<gpui::Div> {
    let p = &t.palette;
    let selector = id.to_owned();
    div()
        .id(SharedString::from(id.to_owned()))
        .debug_selector(move || selector.clone())
        .flex_none()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(t.radius.control))
        .border_1()
        .border_color(p.separator)
        .bg(p.window_background)
        .text_size(px(t.typography.caption))
        .cursor_pointer()
        .role(Role::Button)
        .child(SharedString::from(label.to_owned()))
}

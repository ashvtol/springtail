//! Draws the traffic history panel (S6-T2, R-HIS-02). Behaviour lives in `history`.

use crate::monitor::history::{
    HistoryChart, HistoryRange, HistorySource, HistoryWindow, HoverInfo,
};
use crate::monitor::inspector::format_bytes;
use crate::theme::{Theme, theme};
use gpui::Role;
use gpui::prelude::*;
use gpui::{
    Bounds, Context, DispatchPhase, IntoElement, MouseExitEvent, MouseMoveEvent, Pixels, Render,
    SharedString, Task, Window, canvas, div, px, relative,
};
use jiff::tz::TimeZone;
use springtail_core::clock::Clock;
use springtail_core::model::Timestamp;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// Where the panel reads history from, and what time it is.
#[derive(Clone)]
pub struct HistoryFeed {
    pub source: Arc<dyn HistorySource>,
    pub clock: Arc<dyn Clock>,
}

/// While showing the latest page, the panel reloads this often.
const REFRESH: Duration = Duration::from_secs(60);
const CHART_HEIGHT: f32 = 110.;

pub struct HistoryPanel {
    feed: Option<HistoryFeed>,
    tz: TimeZone,
    window: HistoryWindow,
    chart: HistoryChart,
    hovered: Option<usize>,
    hover: Option<HoverInfo>,
    generation: u64,
    /// Where the bars were last painted, to find the bar under the pointer.
    bars_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    _refresh: Option<Task<()>>,
}

impl HistoryPanel {
    pub fn new(feed: Option<HistoryFeed>, tz: TimeZone, cx: &mut Context<Self>) -> Self {
        let now = feed.as_ref().map_or(Timestamp(0), |f| f.clock.now());
        let window = HistoryWindow::latest(HistoryRange::Day, now);
        let refresh = feed.is_some().then(|| {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(REFRESH).await;
                    let alive = this.update(cx, |this, cx| {
                        let now = this.now();
                        // Follow the clock only while showing the present.
                        let latest = HistoryWindow::latest(this.window.range, now);
                        if this.window.next(now).is_none() || this.window.end() == latest.start() {
                            this.show(latest, cx);
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            })
        });
        let mut this = Self {
            feed,
            tz,
            window,
            chart: HistoryChart::empty(window),
            hovered: None,
            hover: None,
            generation: 0,
            bars_bounds: Rc::default(),
            _refresh: refresh,
        };
        this.show(window, cx);
        this
    }

    fn now(&self) -> Timestamp {
        self.feed.as_ref().map_or(Timestamp(0), |f| f.clock.now())
    }

    pub fn window(&self) -> HistoryWindow {
        self.window
    }

    pub fn chart(&self) -> &HistoryChart {
        &self.chart
    }

    pub fn hover(&self) -> Option<&HoverInfo> {
        self.hover.as_ref()
    }

    pub fn title(&self) -> String {
        self.window.title(self.now(), &self.tz)
    }

    /// Loads `window` on a background thread; the newest request wins.
    pub fn show(&mut self, window: HistoryWindow, cx: &mut Context<Self>) {
        self.window = window;
        self.generation += 1;
        cx.notify();
        let Some(feed) = &self.feed else { return };
        let generation = self.generation;
        let source = feed.source.clone();
        let task = cx.background_spawn(async move { HistoryChart::load(window, source.as_ref()) });
        cx.spawn(async move |this, cx| {
            let chart = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.generation == generation {
                    this.chart = chart;
                    this.hovered = None;
                    this.hover = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn set_range(&mut self, range: HistoryRange, cx: &mut Context<Self>) {
        if range != self.window.range {
            let w = self.window.with_range(range, self.now());
            self.show(w, cx);
        }
    }

    pub fn previous(&mut self, cx: &mut Context<Self>) {
        if let Some(w) = self.window.previous(self.now()) {
            self.show(w, cx);
        }
    }

    pub fn next(&mut self, cx: &mut Context<Self>) {
        if let Some(w) = self.window.next(self.now()) {
            self.show(w, cx);
        }
    }

    fn hover_bar(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        if self.hovered == index {
            return;
        }
        self.hovered = index;
        self.hover = None;
        cx.notify();
        let (Some(index), Some(feed)) = (index, &self.feed) else {
            return;
        };
        let chart = self.chart.clone();
        let source = feed.source.clone();
        let tz = self.tz.clone();
        let task = cx.background_spawn(async move { chart.hover(index, source.as_ref(), &tz) });
        cx.spawn(async move |this, cx| {
            let info = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.hovered == Some(index) {
                    this.hover = info;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn render_header(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &t.palette;
        let now = self.now();
        let can_prev = self.feed.is_some() && self.window.previous(now).is_some();
        let can_next = self.feed.is_some() && self.window.next(now).is_some();
        let segments = HistoryRange::ALL.into_iter().map(|range| {
            let selected = range == self.window.range;
            let selector = format!("history-range-{}", range.label().to_lowercase());
            div()
                .id(SharedString::from(selector.clone()))
                .debug_selector(move || selector.clone())
                .px(px(t.spacing.m))
                .py(px(2.))
                .rounded(px(t.radius.control - 1.))
                .role(Role::Button)
                .aria_label(SharedString::from(format!("Show {}", range.label())))
                .cursor_pointer()
                .when(selected, |d| d.bg(p.accent).text_color(p.selected_text))
                .on_click(cx.listener(move |this, _, _, cx| this.set_range(range, cx)))
                .child(range.label())
        });
        let arrow = |id: &'static str, glyph: &'static str, enabled: bool| {
            div()
                .id(id)
                .debug_selector(move || id.to_owned())
                .px(px(t.spacing.s))
                .text_color(if enabled { p.label } else { p.tertiary_label })
                .when(enabled, |d| d.cursor_pointer())
                .role(Role::Button)
                .child(glyph)
        };
        let (total_in, total_out) = self.chart.total();
        div()
            .flex()
            .items_center()
            .gap(px(t.spacing.m))
            .text_size(px(t.typography.callout))
            .child(
                div()
                    .flex()
                    .p(px(2.))
                    .gap(px(2.))
                    .rounded(px(t.radius.control))
                    .bg(p.content_background)
                    .border_1()
                    .border_color(p.separator)
                    .children(segments),
            )
            .child(
                arrow("history-previous", "‹", can_prev)
                    .aria_label("Previous period")
                    .on_click(cx.listener(|this, _, _, cx| this.previous(cx))),
            )
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(self.title()),
            )
            .child(
                arrow("history-next", "›", can_next)
                    .aria_label("Next period")
                    .on_click(cx.listener(|this, _, _, cx| this.next(cx))),
            )
            .child(div().flex_1())
            .when(self.feed.is_some(), |d| {
                d.child(
                    div()
                        .text_color(p.chart_in)
                        .child(format!("↓ {}", format_bytes(total_in))),
                )
                .child(
                    div()
                        .text_color(p.chart_out)
                        .child(format!("↑ {}", format_bytes(total_out))),
                )
            })
    }

    fn render_chart(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &t.palette;
        let peak = self.chart.peak() as f32;
        let n = self.chart.bars().len();
        let gap = if n <= 60 { px(1.) } else { px(0.) };
        let bars = self.chart.bars().iter().enumerate().map(|(i, b)| {
            let hovered = self.hovered == Some(i);
            let selector = format!("history-bar-{i}");
            div()
                .id(("history-bar", i))
                .debug_selector(move || selector.clone())
                .flex_1()
                .h_full()
                .relative()
                .when(hovered, |d| {
                    d.bg(p.selected_content_background.with_alpha(0.25))
                })
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(relative(b.bytes_in as f32 / peak))
                        .bg(p.chart_in.with_alpha(0.75)),
                )
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .h(relative(b.bytes_out as f32 / peak))
                        .bg(p.chart_out.with_alpha(0.9)),
                )
        });
        let empty = self.feed.is_some() && self.chart.total() == (0, 0);
        // The bar under the pointer comes from its position over the painted bars. GPUI
        // keeps the last pointer position when the pointer leaves the window, so leaving
        // is watched for separately.
        let this = cx.weak_entity();
        let bounds_cell = self.bars_bounds.clone();
        let exit_watch = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                bounds_cell.set(Some(bounds));
                let this = this.clone();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        let _ = this.update(cx, |this, cx| this.hover_bar(None, cx));
                    }
                });
            },
        )
        .absolute()
        .inset_0();
        let labels = self.chart.axis_labels(&self.tz).into_iter().map(|(f, s)| {
            div()
                .absolute()
                .left(relative(f))
                .pl(px(2.))
                .text_size(px(t.typography.caption))
                .text_color(p.secondary_label)
                .child(s)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .id("history-bars")
                    .debug_selector(|| "history-bars".into())
                    .relative()
                    .h(px(CHART_HEIGHT))
                    .flex()
                    .items_end()
                    .gap(gap)
                    .border_b_1()
                    .border_color(p.separator)
                    .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                        let index = this.bars_bounds.get().and_then(|b| {
                            if !b.contains(&e.position) {
                                return None;
                            }
                            let f = (e.position.x - b.origin.x) / b.size.width;
                            this.chart.index_at(f)
                        });
                        this.hover_bar(index, cx);
                    }))
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !*hovered {
                            this.hover_bar(None, cx);
                        }
                    }))
                    .children(bars)
                    .child(exit_watch)
                    .when(empty, |d| {
                        d.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(p.secondary_label)
                                .child(crate::empty::history().body),
                        )
                    })
                    .when_some(self.hovered.zip(self.hover.clone()), |d, (i, info)| {
                        d.child(self.render_hover(t, i, n, info))
                    }),
            )
            .child(div().relative().h(px(14.)).children(labels))
    }

    fn render_hover(&self, t: &Theme, index: usize, n: usize, info: HoverInfo) -> impl IntoElement {
        let p = &t.palette;
        let f = index as f32 / n.max(1) as f32;
        let apps = info.top_apps.into_iter().map(|a| {
            div()
                .flex()
                .gap(px(t.spacing.m))
                .child(div().flex_1().child(a.key))
                .child(
                    div()
                        .text_color(p.secondary_label)
                        .child(format_bytes(a.bytes_in + a.bytes_out)),
                )
        });
        div()
            .id("history-hover")
            .debug_selector(|| "history-hover".into())
            .absolute()
            .top(px(4.))
            .map(|d| {
                if f < 0.6 {
                    d.left(relative(f)).ml(px(12.))
                } else {
                    d.right(relative(1. - f)).mr(px(12.))
                }
            })
            .w(px(210.))
            .p(px(t.spacing.s))
            .flex()
            .flex_col()
            .gap(px(2.))
            .rounded(px(t.radius.popover))
            .bg(p.content_background)
            .border_1()
            .border_color(p.separator)
            .shadow_md()
            .text_size(px(t.typography.caption))
            .child(div().text_color(p.secondary_label).child(info.label))
            .child(
                div()
                    .flex()
                    .gap(px(t.spacing.m))
                    .child(
                        div()
                            .text_color(p.chart_in)
                            .child(format!("↓ {}", format_bytes(info.bytes_in))),
                    )
                    .child(
                        div()
                            .text_color(p.chart_out)
                            .child(format!("↑ {}", format_bytes(info.bytes_out))),
                    ),
            )
            .children(apps)
    }
}

impl Render for HistoryPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx).clone();
        let p = t.palette.clone();
        div()
            .id("history-panel")
            .debug_selector(|| "history-panel".into())
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(t.spacing.s))
            .px(px(t.spacing.l))
            .py(px(t.spacing.m))
            .border_b_1()
            .border_color(p.separator)
            .bg(p.window_background)
            .child(self.render_header(&t, cx))
            .map(|d| {
                if self.feed.is_some() {
                    d.child(self.render_chart(&t, cx))
                } else {
                    d.child(
                        div()
                            .id("history-unavailable")
                            .debug_selector(|| "history-unavailable".into())
                            .h(px(CHART_HEIGHT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(p.secondary_label)
                            .child("Traffic history is recorded from live capture only."),
                    )
                }
            })
    }
}

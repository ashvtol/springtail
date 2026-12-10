//! Draws the world map panel (S6-T5, R-MAP-01, R-MAP-02). Behaviour lives in `map`.

use crate::monitor::map::{ASPECT, LatLon, MapModel, World, arc_points, project};
use crate::theme::Theme;
use gpui::prelude::*;
use gpui::{Bounds, IntoElement, PathBuilder, Pixels, Point, canvas, div, fill, point, px, size};

const MAP_HEIGHT: f32 = 230.;

pub fn render_map(model: MapModel, t: &Theme) -> impl IntoElement {
    let p = t.palette.clone();
    let placed = model.destinations.len();
    let unplaced = model.unplaced;
    let selection = model.destinations.iter().any(|d| !d.highlighted);
    let caption = match (placed, unplaced) {
        (0, 0) => "No connections to show.".to_owned(),
        (n, 0) => format!("{n} location{}", if n == 1 { "" } else { "s" }),
        (n, u) => format!(
            "{n} location{} · {u} connection{} without a known location",
            if n == 1 { "" } else { "s" },
            if u == 1 { "" } else { "s" }
        ),
    };
    let hint = format!(
        "{}Locations: {}",
        if model.home.is_some() {
            "Points are country centres; arcs start from your time zone’s city. "
        } else {
            "Points are country centres. "
        },
        springtail_core::geo::BUNDLED_GEO_ATTRIBUTION
    );
    let label = p.label;
    div()
        .id("world-map")
        .debug_selector(|| "world-map".into())
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(t.spacing.xs))
        .px(px(t.spacing.l))
        .py(px(t.spacing.m))
        .border_b_1()
        .border_color(p.separator)
        .bg(p.window_background)
        .child(
            div()
                .h(px(MAP_HEIGHT))
                .rounded(px(t.radius.panel))
                .bg(p.content_background)
                .child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, window, _| {
                            let area = fit(bounds);
                            let to_px = |ll: LatLon| -> Point<Pixels> {
                                let (x, y) = project(ll);
                                point(
                                    area.origin.x + area.size.width * x,
                                    area.origin.y + area.size.height * y,
                                )
                            };
                            let land = p.secondary_label.with_alpha(0.22);
                            for ring in World::bundled().land() {
                                let mut path = PathBuilder::fill();
                                for (i, ll) in ring.iter().enumerate() {
                                    if i == 0 {
                                        path.move_to(to_px(*ll));
                                    } else {
                                        path.line_to(to_px(*ll));
                                    }
                                }
                                path.close();
                                if let Ok(path) = path.build() {
                                    window.paint_path(path, land);
                                }
                            }
                            // Quietest first, so busy points end up on top.
                            for d in model.destinations.iter().rev() {
                                let lit = d.highlighted;
                                if let Some(home) = model.home {
                                    let pts = arc_points(home, d.at, 24);
                                    let mut path =
                                        PathBuilder::stroke(px(if lit { 1.2 } else { 0.8 }));
                                    for (i, (x, y)) in pts.iter().enumerate() {
                                        let pt = point(
                                            area.origin.x + area.size.width * *x,
                                            area.origin.y + area.size.height * *y,
                                        );
                                        if i == 0 {
                                            path.move_to(pt);
                                        } else {
                                            path.line_to(pt);
                                        }
                                    }
                                    let color = if lit {
                                        p.chart_in.with_alpha(if selection { 0.8 } else { 0.45 })
                                    } else {
                                        p.tertiary_label.with_alpha(0.15)
                                    };
                                    if let Ok(path) = path.build() {
                                        window.paint_path(path, color);
                                    }
                                }
                                let r = px(d.radius);
                                let color = if lit {
                                    p.chart_in
                                } else {
                                    p.tertiary_label.with_alpha(0.4)
                                };
                                window.paint_quad(
                                    fill(
                                        Bounds::centered_at(to_px(d.at), size(r * 2., r * 2.)),
                                        color,
                                    )
                                    .corner_radii(r),
                                );
                            }
                            if let Some(home) = model.home {
                                let c = to_px(home);
                                window.paint_quad(
                                    fill(Bounds::centered_at(c, size(px(9.), px(9.))), label)
                                        .corner_radii(px(4.5)),
                                );
                                window.paint_quad(
                                    fill(Bounds::centered_at(c, size(px(5.), px(5.))), p.chart_out)
                                        .corner_radii(px(2.5)),
                                );
                            }
                        },
                    )
                    .size_full(),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(t.spacing.m))
                .text_size(px(t.typography.caption))
                .text_color(p.secondary_label)
                .child(div().child(caption))
                .child(div().flex_1())
                .child(div().child(hint)),
        )
}

/// The largest map rectangle with the map's aspect ratio, centred in `b`.
fn fit(b: Bounds<Pixels>) -> Bounds<Pixels> {
    let (w, h) = (b.size.width, b.size.height);
    let (mw, mh) = if w / h > ASPECT {
        (h * ASPECT, h)
    } else {
        (w, w / ASPECT)
    };
    Bounds::new(
        point(b.origin.x + (w - mw) / 2., b.origin.y + (h - mh) / 2.),
        size(mw, mh),
    )
}

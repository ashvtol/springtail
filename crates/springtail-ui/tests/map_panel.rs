//! S6-T5: the world map panel in the Network Monitor (R-MAP-01, R-MAP-02).

use gpui::{Entity, TestAppContext, VisualTestContext};
use springtail_ui::monitor::fixtures::small;
use springtail_ui::monitor::view::{MonitorFeed, MonitorWindow, key_bindings};
use springtail_ui::theme::{self, Appearance, FakeSystemAppearance, SystemAppearance};
use std::rc::Rc;

fn open(cx: &mut TestAppContext) -> (Entity<MonitorWindow>, &mut VisualTestContext) {
    let fake: Rc<dyn SystemAppearance> = Rc::new(FakeSystemAppearance(Appearance::dark()));
    cx.update(|cx| {
        theme::install(fake.as_ref(), cx);
        springtail_ui::menus::install(cx);
        cx.bind_keys(key_bindings());
    });
    let (view, vcx) = cx.add_window_view(move |window, cx| {
        MonitorWindow::new(MonitorFeed::default(), fake.clone(), window, cx)
    });
    view.update(vcx, |v, cx| v.apply_snapshot(&small(), cx));
    vcx.run_until_parked();
    (view, vcx)
}

/// R-MAP-01: ⇧⌘M shows the map under the toolbar with a point per location.
#[gpui::test]
fn r_map_01_map_toggles_and_shows_destinations(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    assert!(cx.debug_bounds("world-map").is_none());
    cx.simulate_keystrokes("shift-cmd-m");
    cx.run_until_parked();
    let map = cx.debug_bounds("world-map").expect("map drawn");
    let toolbar = cx.debug_bounds("toolbar").expect("toolbar");
    assert!(map.origin.y >= toolbar.origin.y + toolbar.size.height - gpui::px(1.));
    let model = view.read_with(cx, |v, _| v.map_model());
    assert!(
        !model.destinations.is_empty(),
        "points for the snapshot's countries"
    );
    assert!(model.destinations.iter().all(|d| d.highlighted));
    cx.simulate_keystrokes("shift-cmd-m");
    cx.run_until_parked();
    assert!(cx.debug_bounds("world-map").is_none());
}

/// R-MAP-02: selecting a row dims every point that isn't one of its destinations.
#[gpui::test]
fn r_map_02_selection_dims_other_points(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    let all = view.read_with(cx, |v, _| v.map_model()).destinations.len();
    assert!(all >= 2, "fixture spans countries: {all}");
    view.update(cx, |v, cx| {
        let mail = v
            .view_model()
            .rows()
            .iter()
            .find(|r| r.label == "Mail")
            .expect("Mail row")
            .id;
        v.view_model_mut().select(Some(mail));
        cx.notify();
    });
    let model = view.read_with(cx, |v, _| v.map_model());
    let lit: Vec<_> = model
        .destinations
        .iter()
        .filter(|d| d.highlighted)
        .map(|d| d.label.clone())
        .collect();
    assert_eq!(lit, ["IE"], "Mail only talks to Ireland in the fixture");
}

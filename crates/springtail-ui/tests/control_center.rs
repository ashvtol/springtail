use gpui::{TestAppContext, VisualTestContext};
use springtail_ui::control_center::{ControlCenter, ControlCenterSummary, LiveTraffic};
use springtail_ui::monitor::fixtures::small;
use springtail_ui::status_item::FakeStatusItem;
use springtail_ui::theme::{self, Appearance, FakeSystemAppearance};

/// R-FND-04: the popover summarises live traffic: current rates and the busiest apps first.
#[test]
fn r_fnd_04_summary_has_rates_and_top_apps() {
    let s = ControlCenterSummary::from_snapshot(Some(&small()));
    assert!((s.rate_in - 21_964.0).abs() < 0.5, "{}", s.rate_in);
    assert!((s.rate_out - 3_120.0).abs() < 0.5, "{}", s.rate_out);
    let names: Vec<_> = s.top_apps.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["Safari", "Mail", "Unknown Process"]);
    assert_eq!(s.top_apps[0].bytes, 20_500);
    assert_eq!(s.connections, 5);
}

/// R-FND-04: before any traffic the popover says it is waiting instead of showing nothing.
#[test]
fn r_fnd_04_summary_without_snapshot_is_empty() {
    let s = ControlCenterSummary::from_snapshot(None);
    assert!(s.top_apps.is_empty());
    assert_eq!(s.connections, 0);
}

/// R-FND-04: the opened popover draws themed content (background, rates, top apps), not a blank window.
#[gpui::test]
fn r_fnd_04_popover_draws_content(cx: &mut TestAppContext) {
    cx.update(|cx| {
        theme::install(&FakeSystemAppearance(Appearance::dark()), cx);
        LiveTraffic::publish(&small(), cx);
    });
    let mut item = FakeStatusItem::default();
    let _center = cx.update(|cx| ControlCenter::start(&mut item, cx));
    item.click();
    cx.run_until_parked();
    let window = cx.windows()[0];
    let mut vcx = VisualTestContext::from_window(window, cx);
    vcx.run_until_parked();
    for part in [
        "control-center",
        "control-center-rates",
        "control-center-top-apps",
    ] {
        assert!(vcx.debug_bounds(part).is_some(), "{part} drawn");
    }
}

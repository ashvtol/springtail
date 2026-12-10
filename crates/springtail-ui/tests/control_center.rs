use gpui::{TestAppContext, VisualTestContext};
use springtail_ui::control_center::{
    ControlCenter, ControlCenterSummary, GraphHover, LiveTraffic, graph_hover,
};
use springtail_ui::monitor::chart::TrafficSeries;
use springtail_ui::monitor::fixtures::{conn, small, snapshot};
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
    let _center = cx.update(|cx| ControlCenter::start(&mut item, None, cx));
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

fn open_popover(cx: &mut TestAppContext) -> (FakeStatusItem, gpui::Entity<ControlCenter>) {
    cx.update(|cx| {
        theme::install(&FakeSystemAppearance(Appearance::dark()), cx);
        LiveTraffic::publish(&small(), cx);
    });
    let mut item = FakeStatusItem::default();
    let center = cx.update(|cx| ControlCenter::start(&mut item, None, cx));
    item.click();
    cx.run_until_parked();
    assert!(center.read_with(cx, |c, _| c.is_open()), "opened");
    (item, center)
}

/// R-FND-04: like any menu bar popover, the panel closes when the user clicks elsewhere.
#[gpui::test]
fn r_fnd_04_popover_closes_when_focus_leaves(cx: &mut TestAppContext) {
    let (_item, center) = open_popover(cx);
    let window = cx.windows()[0];
    let mut vcx = VisualTestContext::from_window(window, cx);
    vcx.run_until_parked();
    vcx.deactivate_window();
    assert!(!center.read_with(cx, |c, _| c.is_open()), "closed on blur");
}

/// R-FND-04: the icon click that blurred the panel closes it; it must not reopen it.
#[gpui::test]
fn r_fnd_04_icon_click_after_blur_does_not_reopen(cx: &mut TestAppContext) {
    let (item, center) = open_popover(cx);
    let window = cx.windows()[0];
    let mut vcx = VisualTestContext::from_window(window, cx);
    vcx.run_until_parked();
    vcx.deactivate_window();
    item.click();
    cx.run_until_parked();
    assert!(!center.read_with(cx, |c, _| c.is_open()), "stays closed");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(1));
    item.click();
    cx.run_until_parked();
    assert!(
        center.read_with(cx, |c, _| c.is_open()),
        "a later click opens it"
    );
}

/// R-FND-04: "Open Network Monitor" closes the panel after showing the monitor.
#[gpui::test]
fn r_fnd_04_open_monitor_button_closes_popover(cx: &mut TestAppContext) {
    let (_item, center) = open_popover(cx);
    let window = cx.windows()[0];
    let mut vcx = VisualTestContext::from_window(window, cx);
    vcx.run_until_parked();
    let button = vcx
        .debug_bounds("control-center-open-monitor")
        .expect("button drawn");
    vcx.simulate_click(button.center(), gpui::Modifiers::none());
    assert!(
        !center.read_with(cx, |c, _| c.is_open()),
        "closed after action"
    );
}

/// R-CC-01: DNS lookups are the queries sent to port 53 (UDP or TCP) since capture started.
#[test]
fn r_cc_01_dns_lookup_count() {
    let mut udp = conn(
        None,
        Some("dns.google"),
        "8.8.8.8",
        53,
        Some("US"),
        (900, 300),
    );
    udp.traffic.packets_out = 7;
    udp.key.protocol = springtail_core::Protocol::Udp;
    let mut tcp = conn(None, None, "1.1.1.1", 53, Some("AU"), (100, 100));
    tcp.traffic.packets_out = 2;
    let mut other = conn(
        Some("Safari"),
        None,
        "140.82.112.6",
        443,
        Some("US"),
        (100, 100),
    );
    other.traffic.packets_out = 50;
    let s = ControlCenterSummary::from_snapshot(Some(&snapshot(1, vec![udp, tcp, other])));
    assert_eq!(s.dns_lookups, 9);
    assert_eq!(
        ControlCenterSummary::from_snapshot(Some(&small())).dns_lookups,
        0
    );
}

/// R-CC-01: the graph keeps one point per new snapshot (a repeated snapshot adds nothing).
#[gpui::test]
fn r_cc_01_graph_series_follows_snapshots(cx: &mut TestAppContext) {
    let mut a = small();
    a.seq = 1;
    let mut b = small();
    b.seq = 2;
    cx.update(|cx| {
        LiveTraffic::publish(&a, cx);
        LiveTraffic::publish(&a, cx);
        LiveTraffic::publish(&b, cx);
        let live = cx.global::<LiveTraffic>();
        assert_eq!(live.series.len(), 2);
        assert_eq!(live.summary.connections, 5);
    });
}

/// R-CC-01: hovering the graph reads out the point under the pointer and how long ago it was.
#[test]
fn r_cc_01_graph_hover_reads_point() {
    let mut s = TrafficSeries::default();
    for i in 0..11u64 {
        s.push(1_000_000 + i * 1000, i * 1000, i * 100, 1000);
    }
    assert_eq!(
        graph_hover(&s, 0.0),
        Some(GraphHover {
            seconds_ago: 10,
            in_per_sec: 0.0,
            out_per_sec: 0.0
        })
    );
    assert_eq!(
        graph_hover(&s, 0.52),
        Some(GraphHover {
            seconds_ago: 5,
            in_per_sec: 5000.0,
            out_per_sec: 500.0
        })
    );
    assert_eq!(graph_hover(&s, 1.0).map(|h| h.seconds_ago), Some(0));
    assert_eq!(
        graph_hover(&s, 7.0).map(|h| h.seconds_ago),
        Some(0),
        "clamped"
    );
    assert_eq!(graph_hover(&TrafficSeries::default(), 0.5), None);
}

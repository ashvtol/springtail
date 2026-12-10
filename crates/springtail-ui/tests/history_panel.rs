//! S6-T2: the traffic history panel in the Network Monitor (R-HIS-02).

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use springtail_core::clock::FakeClock;
use springtail_core::model::Timestamp;
use springtail_store::{Dimension, HistoryStore, Sample};
use springtail_ui::monitor::history::{HistoryRange, HistorySource};
use springtail_ui::monitor::history_view::HistoryFeed;
use springtail_ui::monitor::view::{MonitorFeed, MonitorWindow, key_bindings};
use springtail_ui::theme::{self, Appearance, FakeSystemAppearance, SystemAppearance};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

const HOUR: u64 = 3_600_000;
/// 10 Dec 2026 00:00 UTC.
const T0: u64 = 1_796_860_800_000;
const NOW: u64 = T0 + 14 * HOUR + 1_500_000;

fn history() -> HistoryFeed {
    let mut store = HistoryStore::open_in_memory().expect("open");
    store
        .record(&[
            Sample {
                at: Timestamp(T0 + 2 * HOUR),
                dim: Dimension::App,
                key: "Mail".into(),
                bytes_in: 5_000_000,
                bytes_out: 100_000,
            },
            Sample {
                at: Timestamp(T0 + 2 * HOUR),
                dim: Dimension::App,
                key: "Slack".into(),
                bytes_in: 9_000_000,
                bytes_out: 0,
            },
        ])
        .expect("record");
    let source: Arc<dyn HistorySource> = Arc::new(Mutex::new(store));
    HistoryFeed {
        source,
        clock: Arc::new(FakeClock::at(NOW)),
    }
}

fn open(
    cx: &mut TestAppContext,
    history: Option<HistoryFeed>,
) -> (Entity<MonitorWindow>, &mut VisualTestContext) {
    let fake: Rc<dyn SystemAppearance> = Rc::new(FakeSystemAppearance(Appearance::light()));
    cx.update(|cx| {
        theme::install(fake.as_ref(), cx);
        springtail_ui::menus::install(cx);
        cx.bind_keys(key_bindings());
    });
    let feed = MonitorFeed {
        history,
        ..Default::default()
    };
    let (view, vcx) =
        cx.add_window_view(move |window, cx| MonitorWindow::new(feed, fake.clone(), window, cx));
    vcx.run_until_parked();
    (view, vcx)
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let b = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} drawn"));
    cx.simulate_click(b.center(), Modifiers::none());
    cx.run_until_parked();
}

/// R-HIS-02: ⌘Y shows and hides the history panel under the toolbar.
#[gpui::test]
fn r_his_02_panel_toggles_with_shortcut(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx, Some(history()));
    assert!(
        cx.debug_bounds("history-panel").is_none(),
        "hidden at first"
    );
    cx.simulate_keystrokes("cmd-y");
    cx.run_until_parked();
    let panel = cx.debug_bounds("history-panel").expect("shown");
    let toolbar = cx.debug_bounds("toolbar").expect("toolbar");
    assert!(panel.origin.y >= toolbar.origin.y + toolbar.size.height - gpui::px(1.));
    assert!(cx.debug_bounds("history-bar-0").is_some(), "bars drawn");
    cx.simulate_keystrokes("cmd-y");
    cx.run_until_parked();
    assert!(cx.debug_bounds("history-panel").is_none());
}

/// R-HIS-02: clicking the live traffic chart opens the history.
#[gpui::test]
fn r_his_02_clicking_live_chart_opens_history(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx, Some(history()));
    click(cx, "traffic-chart");
    assert!(cx.debug_bounds("history-panel").is_some());
}

/// R-HIS-02: range buttons switch range; arrows page back and forward.
#[gpui::test]
fn r_his_02_range_buttons_and_paging(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, Some(history()));
    cx.simulate_keystrokes("cmd-y");
    cx.run_until_parked();
    let panel =
        |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.history_panel().expect("panel"));
    let p = panel(cx);
    assert_eq!(p.read_with(cx, |p, _| p.window().range), HistoryRange::Day);
    click(cx, "history-range-week");
    assert_eq!(p.read_with(cx, |p, _| p.window().range), HistoryRange::Week);
    assert_eq!(p.read_with(cx, |p, _| p.chart().bars().len()), 168);
    assert_eq!(p.read_with(cx, |p, _| p.title()), "Last 7 days");
    click(cx, "history-previous");
    assert_ne!(p.read_with(cx, |p, _| p.title()), "Last 7 days");
    click(cx, "history-next");
    assert_eq!(p.read_with(cx, |p, _| p.title()), "Last 7 days");
}

/// R-HIS-02: hovering a bar shows its values and top apps.
#[gpui::test]
fn r_his_02_hovering_bar_shows_details(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, Some(history()));
    cx.simulate_keystrokes("cmd-y");
    cx.run_until_parked();
    let p = view.read_with(cx, |v, _| v.history_panel().expect("panel"));
    let ix = p.read_with(cx, |p, _| {
        p.chart()
            .bars()
            .iter()
            .position(|b| b.start.0 == T0 + 2 * HOUR)
            .expect("bar")
    });
    let selector: &'static str = Box::leak(format!("history-bar-{ix}").into_boxed_str());
    let bar = cx.debug_bounds(selector).expect("bar drawn");
    cx.simulate_mouse_move(bar.center(), None, Modifiers::none());
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("history-hover").is_some(),
        "hover box drawn"
    );
    let hover = p
        .read_with(cx, |p, _| p.hover().cloned())
        .expect("hover info");
    assert_eq!(hover.bytes_in, 14_000_000);
    let names: Vec<_> = hover.top_apps.iter().map(|a| a.key.clone()).collect();
    assert_eq!(names, ["Slack", "Mail"]);
}

/// R-HIS-02: without a history database the panel says why it is empty.
#[gpui::test]
fn r_his_02_without_history_explains(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx, None);
    cx.simulate_keystrokes("cmd-y");
    cx.run_until_parked();
    assert!(cx.debug_bounds("history-unavailable").is_some());
}

/// R-HIS-02: the hover box goes away when the pointer leaves the window.
#[gpui::test]
fn r_his_02_hover_clears_when_pointer_leaves_window(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, Some(history()));
    cx.simulate_keystrokes("cmd-y");
    cx.run_until_parked();
    let bar = cx.debug_bounds("history-bar-3").expect("bar drawn");
    cx.simulate_mouse_move(bar.center(), None, Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("history-hover").is_some(), "hover shown");
    cx.simulate_event(gpui::MouseExitEvent {
        position: bar.center(),
        pressed_button: None,
        modifiers: Modifiers::none(),
    });
    cx.run_until_parked();
    let p = view.read_with(cx, |v, _| v.history_panel().expect("panel"));
    assert!(p.read_with(cx, |p, _| p.hover().is_none()));
    assert!(cx.debug_bounds("history-hover").is_none(), "hover gone");
}

use gpui::{Entity, TestAppContext, VisualTestContext};
use springtail_ui::monitor::fixtures::small;
use springtail_ui::monitor::view::{MonitorFeed, MonitorWindow, key_bindings};
use springtail_ui::theme::{self, Appearance, FakeSystemAppearance, SystemAppearance};
use std::rc::Rc;
use std::sync::mpsc;

fn open(
    cx: &mut TestAppContext,
    feed: MonitorFeed,
) -> (Entity<MonitorWindow>, &mut VisualTestContext) {
    let fake: Rc<dyn SystemAppearance> = Rc::new(FakeSystemAppearance(Appearance::light()));
    cx.update(|cx| {
        theme::install(fake.as_ref(), cx);
        springtail_ui::menus::install(cx);
        cx.bind_keys(key_bindings());
    });
    let (view, vcx) =
        cx.add_window_view(move |window, cx| MonitorWindow::new(feed, fake.clone(), window, cx));
    vcx.run_until_parked();
    (view, vcx)
}

/// R-MON-01: the window has a sidebar, a connection list and an inspector.
#[gpui::test]
fn r_mon_01_layout_has_sidebar_list_inspector(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, MonitorFeed::default());
    view.update(cx, |v, cx| v.apply_snapshot(&small(), cx));
    cx.run_until_parked();
    let sidebar = cx.debug_bounds("sidebar").expect("sidebar drawn");
    let list = cx.debug_bounds("connection-list").expect("list drawn");
    let inspector = cx.debug_bounds("inspector").expect("inspector drawn");
    assert!(cx.debug_bounds("toolbar").is_some());
    assert!(
        sidebar.origin.x < list.origin.x && list.origin.x < inspector.origin.x,
        "sidebar | list | inspector, left to right"
    );
}

/// R-MON-01 + R-UI-07: ⌥⌘I hides the inspector.
#[gpui::test]
fn r_mon_01_inspector_toggles_with_shortcut(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, MonitorFeed::default());
    cx.simulate_keystrokes("alt-cmd-i");
    assert!(!view.read_with(cx, |v, _| v.inspector_visible()));
    cx.run_until_parked();
    assert!(cx.debug_bounds("inspector").is_none());
}

/// R-MON-02: snapshots arriving on the feed update the list but keep the selection.
#[gpui::test]
fn r_mon_02_selection_survives_feed_update(cx: &mut TestAppContext) {
    let (tx, rx) = mpsc::channel();
    let (view, cx) = open(
        cx,
        MonitorFeed {
            snapshots: Some(rx),
            ..Default::default()
        },
    );
    tx.send(small()).expect("send");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(300));
    cx.run_until_parked();
    cx.simulate_keystrokes("down down");
    let selected = view
        .read_with(cx, |v, _| v.view_model().selected())
        .expect("selection");

    let mut next = small();
    next.seq = 2;
    next.connections[0].traffic.bytes_in += 1;
    tx.send(next).expect("send");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(300));
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.view_model().selected(), Some(selected));
        assert_eq!(
            v.view_model().chart().len(),
            2,
            "both snapshots reached the view model"
        );
    });
}

/// R-MON-05: selecting a row with the keyboard fills the inspector.
#[gpui::test]
fn r_mon_05_inspector_shows_selection(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, MonitorFeed::default());
    view.update(cx, |v, cx| v.apply_snapshot(&small(), cx));
    cx.simulate_keystrokes("down down right");
    let insp = view
        .read_with(cx, |v, _| v.view_model().inspector())
        .expect("inspector");
    assert_eq!(insp.title, "Safari");
}

/// R-MON-07: typing in the search field (after ⌘F) filters the list.
#[gpui::test]
fn r_mon_07_search_field_filters(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, MonitorFeed::default());
    view.update(cx, |v, cx| v.apply_snapshot(&small(), cx));
    cx.simulate_keystrokes("cmd-f");
    cx.simulate_input("mail");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.view_model().query(), "mail");
        let labels: Vec<_> = v
            .view_model()
            .rows()
            .iter()
            .map(|r| r.label.clone())
            .collect();
        assert_eq!(labels, ["Mail"]);
    });
}

/// R-MON-08: switching the system to dark mode re-themes the app.
#[gpui::test]
fn r_mon_08_follows_system_appearance(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx, MonitorFeed::default());
    assert!(!cx.update(|_, cx| theme::theme(cx).appearance.dark));
    let pink = theme::Color::rgb(0xF74F9E);
    let dark = FakeSystemAppearance(Appearance {
        accent: pink,
        ..Appearance::dark()
    });
    cx.update(|_, cx| theme::refresh(&dark, cx));
    cx.run_until_parked();
    cx.update(|_, cx| {
        let t = theme::theme(cx);
        assert!(t.appearance.dark);
        assert_eq!(t.palette.accent, pink);
    });
}

/// R-UI-14: with no data, the list explains why.
#[gpui::test]
fn r_mon_01_empty_state_explains(cx: &mut TestAppContext) {
    let (_view, cx) = open(
        cx,
        MonitorFeed {
            status: Some("no capture permission".into()),
            ..Default::default()
        },
    );
    assert!(cx.debug_bounds("empty-state").is_some());
}

/// R-MON-01: rows span the list and the byte columns line up under their headers at every depth.
#[gpui::test]
fn r_mon_01_rows_fill_width_and_columns_align(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, MonitorFeed::default());
    view.update(cx, |v, cx| {
        v.apply_snapshot(&small(), cx);
        v.view_model_mut().set_expand_all(true);
        cx.notify();
    });
    cx.run_until_parked();
    let list = cx.debug_bounds("connection-list").expect("list drawn");
    let header_in = cx.debug_bounds("header-bytes-in").expect("header drawn");
    let rows = view.read_with(cx, |v, _| v.view_model().rows().len());
    assert!(rows >= 3, "expanded fixture has nested rows");
    for ix in 0..rows {
        let leak = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        let Some(row) = cx.debug_bounds(leak(format!("row-{ix}"))) else {
            continue;
        };
        let cell = cx
            .debug_bounds(leak(format!("row-{ix}-bytes-in")))
            .expect("cell drawn");
        assert_eq!(row.size.width, list.size.width, "row {ix} spans the list");
        assert_eq!(
            cell.right(),
            header_in.right(),
            "row {ix} Data In aligns with header"
        );
    }
}

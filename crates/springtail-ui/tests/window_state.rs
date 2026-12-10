//! R-UI-11: the monitor window's layout comes back after a relaunch.
use gpui::{Bounds, TestAppContext, point, px, size};
use springtail_ui::monitor::view::{MonitorFeed, MonitorWindow, key_bindings};
use springtail_ui::monitor::view_model::SidebarItem;
use springtail_ui::theme::{self, Appearance, FakeSystemAppearance, SystemAppearance};
use springtail_ui::window_state::{
    LayoutStateFile, MonitorLayout, SavedBounds, SavedLayout, restore_bounds,
};
use std::rc::Rc;

fn display() -> Bounds<gpui::Pixels> {
    Bounds::new(point(px(0.), px(0.)), size(px(1440.), px(900.)))
}

/// R-UI-11: the saved layout round-trips; a missing or damaged file gives the default.
#[test]
fn r_ui_11_layout_state_roundtrip() {
    let dir = tempfile::tempdir().expect("dir");
    let file = LayoutStateFile(dir.path().join("sub/window.json"));
    assert_eq!(file.load(), MonitorLayout::default());
    let state = MonitorLayout {
        bounds: Some(SavedBounds {
            x: 40.,
            y: 60.,
            width: 900.,
            height: 600.,
        }),
        sidebar: SidebarItem::Countries,
        show_sidebar: false,
        show_inspector: false,
        show_history: true,
        show_map: true,
        sort: springtail_ui::monitor::view_model::Sort {
            column: springtail_ui::monitor::view_model::SortColumn::DataOut,
            ascending: false,
        },
    };
    file.save(&state).expect("save");
    assert_eq!(file.load(), state);
    std::fs::write(&file.0, r#"{"show_map": true, "something_new": 1}"#).expect("write");
    let partial = file.load();
    assert!(
        partial.show_map && partial.show_inspector,
        "missing fields default"
    );
    std::fs::write(&file.0, "{ nonsense").expect("write");
    assert_eq!(file.load(), MonitorLayout::default());
}

/// R-UI-11: saved bounds are used only when the window would be on a screen, and never
/// smaller than the minimum size.
#[test]
fn r_ui_11_restore_bounds_only_on_screen() {
    let min = size(px(760.), px(420.));
    let on = SavedBounds {
        x: 100.,
        y: 80.,
        width: 900.,
        height: 600.,
    };
    assert_eq!(
        restore_bounds(Some(on), &[display()], min),
        Some(Bounds::new(
            point(px(100.), px(80.)),
            size(px(900.), px(600.))
        ))
    );
    let off = SavedBounds {
        x: 5000.,
        y: 80.,
        width: 900.,
        height: 600.,
    };
    assert_eq!(
        restore_bounds(Some(off), &[display()], min),
        None,
        "display unplugged"
    );
    let tiny = SavedBounds {
        x: 10.,
        y: 10.,
        width: 100.,
        height: 50.,
    };
    assert_eq!(
        restore_bounds(Some(tiny), &[display()], min).map(|b| b.size),
        Some(min)
    );
    assert_eq!(restore_bounds(None, &[display()], min), None);
}

fn open(
    cx: &mut TestAppContext,
    layout: SavedLayout,
) -> (gpui::Entity<MonitorWindow>, &mut gpui::VisualTestContext) {
    let fake: Rc<dyn SystemAppearance> = Rc::new(FakeSystemAppearance(Appearance::light()));
    cx.update(|cx| {
        theme::install(fake.as_ref(), cx);
        springtail_ui::menus::install(cx);
        cx.bind_keys(key_bindings());
        cx.set_global(layout);
    });
    let (view, vcx) = cx.add_window_view(move |window, cx| {
        MonitorWindow::new(MonitorFeed::default(), fake.clone(), window, cx)
    });
    vcx.run_until_parked();
    (view, vcx)
}

/// R-UI-11: a new monitor window opens with the saved sidebar choice and panels.
#[gpui::test]
fn r_ui_11_monitor_restores_layout(cx: &mut TestAppContext) {
    let state = MonitorLayout {
        sidebar: SidebarItem::Countries,
        show_inspector: false,
        show_history: true,
        show_map: true,
        ..MonitorLayout::default()
    };
    let (view, vcx) = open(cx, SavedLayout::new(state, None));
    view.read_with(vcx, |v, _| {
        assert_eq!(v.view_model().sidebar(), SidebarItem::Countries);
        assert!(!v.inspector_visible());
        assert!(v.history_panel().is_some());
    });
    assert!(vcx.debug_bounds("world-map").is_some(), "map shown");
    assert!(vcx.debug_bounds("inspector").is_none());
}

/// R-UI-11: changing the layout saves it straight away.
#[gpui::test]
fn r_ui_11_monitor_saves_changes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("dir");
    let file = LayoutStateFile(dir.path().join("window.json"));
    let (view, vcx) = open(
        cx,
        SavedLayout::new(MonitorLayout::default(), Some(file.clone())),
    );
    vcx.simulate_keystrokes("alt-cmd-i shift-cmd-m");
    view.update(vcx, |v, cx| v.select_sidebar(SidebarItem::Domains, cx));
    vcx.run_until_parked();
    let saved = file.load();
    assert!(!saved.show_inspector, "inspector hidden");
    assert!(saved.show_map, "map shown");
    assert_eq!(saved.sidebar, SidebarItem::Domains);
    vcx.simulate_resize(size(px(1000.), px(700.)));
    vcx.run_until_parked();
    let b = file.load().bounds.expect("bounds saved");
    assert_eq!((b.width, b.height), (1000., 700.));
}

//! R-UI-14: empty states say what's missing and offer the next step.
use gpui::{Modifiers, TestAppContext};
use springtail_ui::empty::{self, EmptyAction};
use springtail_ui::monitor::fixtures::small;
use springtail_ui::monitor::view::{MonitorFeed, MonitorWindow, key_bindings};
use springtail_ui::monitor::view_model::SidebarItem;
use springtail_ui::theme::{self, Appearance, FakeSystemAppearance, SystemAppearance};
use std::rc::Rc;

/// R-UI-14: every empty state's words, in one reviewable snapshot.
#[test]
fn r_ui_14_empty_states() {
    let all = [
        (
            "list, nothing yet",
            empty::connections(SidebarItem::All, "", None),
        ),
        (
            "list, search",
            empty::connections(SidebarItem::All, "zoom", None),
        ),
        (
            "list, favourites",
            empty::connections(SidebarItem::Favourites, "", None),
        ),
        (
            "list, capture failed",
            empty::connections(
                SidebarItem::All,
                "",
                Some("Springtail can't read network traffic."),
            ),
        ),
        ("inspector", empty::inspector()),
        ("history", empty::history()),
    ];
    let text: String = all
        .iter()
        .map(|(what, e)| {
            let action = e.action.map(|a| a.label()).unwrap_or("—");
            format!("[{what}]\n{}\n{}\nnext step: {action}\n", e.title, e.body)
        })
        .collect::<Vec<_>>()
        .join("\n");
    insta::assert_snapshot!(text);
    for (what, e) in &all {
        assert!(!e.title.is_empty() && e.body.ends_with('.'), "{what}");
    }
}

fn open(cx: &mut TestAppContext) -> (gpui::Entity<MonitorWindow>, &mut gpui::VisualTestContext) {
    let fake: Rc<dyn SystemAppearance> = Rc::new(FakeSystemAppearance(Appearance::light()));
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

/// R-UI-14: the empty list's button does its next step.
#[gpui::test]
fn r_ui_14_empty_state_actions(cx: &mut TestAppContext) {
    let (view, cx) = open(cx);
    view.update(cx, |v, cx| v.set_search_text("no-such-host", cx));
    cx.run_until_parked();
    let at = cx
        .debug_bounds("empty-action")
        .expect("Clear Search shown")
        .center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    assert!(
        view.read_with(cx, |v, _| !v.view_model().rows().is_empty()),
        "search cleared"
    );

    view.update(cx, |v, cx| v.select_sidebar(SidebarItem::Favourites, cx));
    cx.run_until_parked();
    let at = cx
        .debug_bounds("empty-action")
        .expect("Show All shown")
        .center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        view.read_with(cx, |v, _| v.view_model().sidebar()),
        SidebarItem::All
    );
    assert_eq!(EmptyAction::ClearSearch.label(), "Clear Search");
}

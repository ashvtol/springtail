//! R-UI-09: everything works from the keyboard; focus is visible; Tab moves between panes.
use gpui::{Entity, TestAppContext, VisualTestContext};
use springtail_ui::desktop::{DesktopShell, MenuEntry};
use springtail_ui::monitor::fixtures::small;
use springtail_ui::monitor::view::{MonitorFeed, MonitorWindow, Pane, key_bindings};
use springtail_ui::monitor::view_model::{SidebarItem, SortColumn};
use springtail_ui::theme::{self, Appearance, FakeSystemAppearance, SystemAppearance};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Default)]
struct FakeShell {
    revealed: RefCell<Vec<PathBuf>>,
}

impl DesktopShell for FakeShell {
    fn pop_up_menu(&self, _: &[MenuEntry]) -> Option<usize> {
        None
    }
    fn reveal(&self, paths: &[PathBuf]) {
        self.revealed.borrow_mut().extend_from_slice(paths);
    }
}

fn open(cx: &mut TestAppContext) -> (Entity<MonitorWindow>, &mut VisualTestContext, Rc<FakeShell>) {
    let fake: Rc<dyn SystemAppearance> = Rc::new(FakeSystemAppearance(Appearance::light()));
    let shell = Rc::new(FakeShell::default());
    let s2: Rc<dyn DesktopShell> = shell.clone();
    cx.update(|cx| {
        theme::install(fake.as_ref(), cx);
        springtail_ui::menus::install(cx);
        cx.bind_keys(key_bindings());
        springtail_ui::desktop::install(s2, cx);
    });
    let (view, vcx) = cx.add_window_view(move |window, cx| {
        MonitorWindow::new(MonitorFeed::default(), fake.clone(), window, cx)
    });
    view.update(vcx, |v, cx| v.apply_snapshot(&small(), cx));
    vcx.run_until_parked();
    (view, vcx, shell)
}

fn pane(view: &Entity<MonitorWindow>, cx: &mut VisualTestContext) -> Option<Pane> {
    view.update_in(cx, |v, window, cx| v.focused_pane(window, cx))
}

/// R-UI-09: Tab goes search → sidebar → list and round again; ⇧Tab goes back; a hidden
/// sidebar is skipped. The focused pane draws a focus ring.
#[gpui::test]
fn r_ui_09_tab_cycles_panes(cx: &mut TestAppContext) {
    let (view, cx, _) = open(cx);
    assert_eq!(pane(&view, cx), Some(Pane::List), "the list starts focused");
    assert!(cx.debug_bounds("list-focus-ring").is_some());
    cx.simulate_keystrokes("tab");
    assert_eq!(pane(&view, cx), Some(Pane::Search));
    cx.simulate_keystrokes("tab");
    assert_eq!(pane(&view, cx), Some(Pane::Sidebar));
    cx.run_until_parked();
    assert!(cx.debug_bounds("sidebar-focus-ring").is_some());
    assert!(cx.debug_bounds("list-focus-ring").is_none());
    cx.simulate_keystrokes("tab");
    assert_eq!(pane(&view, cx), Some(Pane::List));
    cx.simulate_keystrokes("shift-tab");
    assert_eq!(pane(&view, cx), Some(Pane::Sidebar));
    cx.simulate_keystrokes("alt-cmd-s");
    assert_eq!(
        pane(&view, cx),
        Some(Pane::List),
        "focus leaves a sidebar being hidden"
    );
    cx.simulate_keystrokes("tab");
    assert_eq!(pane(&view, cx), Some(Pane::Search));
    cx.simulate_keystrokes("tab");
    assert_eq!(pane(&view, cx), Some(Pane::List), "hidden sidebar skipped");
}

/// R-UI-09: with the sidebar focused, the arrow keys choose the sidebar item.
#[gpui::test]
fn r_ui_09_sidebar_arrow_keys(cx: &mut TestAppContext) {
    let (view, cx, _) = open(cx);
    cx.simulate_keystrokes("tab tab down down");
    assert_eq!(
        view.read_with(cx, |v, _| v.view_model().sidebar()),
        SidebarItem::Domains
    );
    cx.simulate_keystrokes("up up up");
    assert_eq!(
        view.read_with(cx, |v, _| v.view_model().sidebar()),
        SidebarItem::All
    );
}

/// R-UI-09: the right-click and header actions have keyboard or menu routes too:
/// ⌘R reveals in Finder; View ▸ Sort By changes the sort.
#[gpui::test]
fn r_ui_09_actions_without_mouse(cx: &mut TestAppContext) {
    let (view, cx, shell) = open(cx);
    cx.simulate_keystrokes("down down cmd-r");
    assert_eq!(
        *shell.revealed.borrow(),
        [PathBuf::from("/Applications/Safari.app")]
    );
    cx.dispatch_action(springtail_ui::menus::SortByDataOut);
    assert_eq!(
        view.read_with(cx, |v, _| v.view_model().sort().column),
        SortColumn::DataOut
    );
    let menus = springtail_ui::menus::app_menus();
    let view_menu = menus.iter().find(|m| m.name == "View").expect("View menu");
    let has_sort = view_menu.items.iter().any(|i| match i {
        gpui::MenuItem::Submenu(m) => m.name == "Sort By",
        _ => false,
    });
    assert!(has_sort, "Sort By submenu");
}

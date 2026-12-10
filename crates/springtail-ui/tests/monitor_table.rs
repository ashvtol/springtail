//! R-UI-08: the connection list sorts by column, selects several rows, offers Copy and
//! Reveal in Finder, and selects by typing.
use springtail_ui::monitor::fixtures::small;
use springtail_ui::monitor::view_model::{MonitorViewModel, SortColumn};

fn vm() -> MonitorViewModel {
    let mut vm = MonitorViewModel::default();
    vm.apply_snapshot(&small());
    vm
}

fn top_labels(vm: &MonitorViewModel) -> Vec<String> {
    vm.rows()
        .iter()
        .filter(|r| r.depth == 0)
        .map(|r| r.label.clone())
        .collect()
}

fn id_of(vm: &MonitorViewModel, label: &str) -> springtail_ui::monitor::view_model::NodeId {
    vm.rows().iter().find(|r| r.label == label).expect(label).id
}

/// R-UI-08: clicking a header sorts by it; clicking again reverses. Traffic columns start
/// with the biggest first, Name with A–Z. Groups and their children both follow.
#[test]
fn r_ui_08_sort_by_column() {
    let mut vm = vm();
    assert_eq!(
        top_labels(&vm),
        ["Mail", "Safari", "Unknown Process"],
        "name A–Z"
    );
    vm.sort_by_column(SortColumn::DataIn);
    assert_eq!(
        top_labels(&vm),
        ["Safari", "Mail", "Unknown Process"],
        "most in first"
    );
    assert!(!vm.sort().ascending);
    vm.sort_by_column(SortColumn::DataIn);
    assert_eq!(
        top_labels(&vm),
        ["Unknown Process", "Mail", "Safari"],
        "reversed"
    );
    vm.sort_by_column(SortColumn::DataOut);
    assert_eq!(
        top_labels(&vm),
        ["Safari", "Unknown Process", "Mail"],
        "most out first"
    );
    vm.sort_by_column(SortColumn::Name);
    vm.sort_by_column(SortColumn::Name);
    assert_eq!(
        top_labels(&vm),
        ["Unknown Process", "Safari", "Mail"],
        "Z–A"
    );
    vm.set_expand_all(true);
    vm.sort_by_column(SortColumn::DataIn);
    let safari_children: Vec<_> = vm
        .rows()
        .iter()
        .skip_while(|r| r.label != "Safari")
        .skip(1)
        .take_while(|r| r.depth > 0)
        .filter(|r| r.depth == 1)
        .map(|r| r.label.clone())
        .collect();
    assert_eq!(
        safari_children,
        ["github.com", "apple.com"],
        "children sorted too"
    );
}

/// R-UI-08: ⌘-click adds or removes a row; ⇧-click selects the range from the last click.
#[test]
fn r_ui_08_multiple_selection() {
    let mut vm = vm();
    let (mail, safari, unknown) = (
        id_of(&vm, "Mail"),
        id_of(&vm, "Safari"),
        id_of(&vm, "Unknown Process"),
    );
    vm.select(Some(mail));
    vm.toggle_in_selection(unknown);
    assert_eq!(vm.selection(), [mail, unknown]);
    assert_eq!(
        vm.selected(),
        Some(unknown),
        "inspector follows the last click"
    );
    vm.toggle_in_selection(unknown);
    assert_eq!(vm.selection(), [mail]);
    vm.select(Some(mail));
    vm.extend_selection_to(unknown);
    assert_eq!(
        vm.selection(),
        [mail, safari, unknown],
        "range from the last click"
    );
    assert!(vm.is_selected(safari));
    vm.select(Some(safari));
    assert_eq!(vm.selection(), [safari], "a plain click selects one row");
    vm.extend_selection_to(mail);
    assert_eq!(
        vm.selection(),
        [mail, safari],
        "range upward, in list order"
    );
    let n = vm.selected_connections().expect("some").len();
    assert_eq!(n, 4, "map and copy cover every selected row");
}

/// R-UI-08: Copy gives one tab-separated line per selected row; Reveal in Finder gets
/// each selected app once.
#[test]
fn r_ui_08_copy_and_reveal_targets() {
    let mut vm = vm();
    vm.select(Some(id_of(&vm, "Mail")));
    vm.toggle_in_selection(id_of(&vm, "Safari"));
    assert_eq!(
        vm.selection_text(),
        "Mail\t1 connection\t4.0 KB\t200 bytes\nSafari\t3 connections\t17.9 KB\t2.6 KB"
    );
    let paths: Vec<String> = vm
        .selection_app_paths()
        .iter()
        .map(|p| p.display().to_string())
        .collect();
    assert_eq!(
        paths,
        [
            "/Applications/Mail.app/Contents/MacOS/Mail",
            "/Applications/Safari.app/Contents/MacOS/Safari"
        ]
    );
    vm.select(Some(id_of(&vm, "Unknown Process")));
    assert!(vm.selection_app_paths().is_empty(), "no app to reveal");
}

/// R-UI-08: typing a row's first letters selects it, case-insensitively.
#[test]
fn r_ui_08_type_to_select() {
    let mut vm = vm();
    assert!(vm.type_select("sa"));
    assert_eq!(vm.selected(), Some(id_of(&vm, "Safari")));
    assert!(vm.type_select("UNK"));
    assert_eq!(vm.selected(), Some(id_of(&vm, "Unknown Process")));
    assert!(!vm.type_select("zz"), "no match leaves the selection");
    assert_eq!(vm.selected(), Some(id_of(&vm, "Unknown Process")));
}

// ---- in the window ----

use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext};
use springtail_ui::desktop::{DesktopShell, MenuEntry};
use springtail_ui::monitor::view::{MonitorFeed, MonitorWindow, key_bindings};
use springtail_ui::theme::{self, Appearance, FakeSystemAppearance, SystemAppearance};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

/// Records what the window asked the desktop for, and picks a menu item.
#[derive(Default)]
struct FakeShell {
    menus: RefCell<Vec<Vec<MenuEntry>>>,
    pick: RefCell<Option<usize>>,
    revealed: RefCell<Vec<PathBuf>>,
}

impl DesktopShell for FakeShell {
    fn pop_up_menu(&self, entries: &[MenuEntry]) -> Option<usize> {
        self.menus.borrow_mut().push(entries.to_vec());
        *self.pick.borrow()
    }
    fn reveal(&self, paths: &[PathBuf]) {
        self.revealed.borrow_mut().extend_from_slice(paths);
    }
}

fn open(
    cx: &mut TestAppContext,
) -> (
    gpui::Entity<MonitorWindow>,
    &mut VisualTestContext,
    Rc<FakeShell>,
) {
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

fn click(cx: &mut VisualTestContext, selector: &'static str, modifiers: Modifiers) {
    let at = cx.debug_bounds(selector).expect(selector).center();
    cx.simulate_click(at, modifiers);
    cx.run_until_parked();
}

fn labels(view: &gpui::Entity<MonitorWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |v, _| top_labels(v.view_model()))
}

/// R-UI-08 + R-UI-11: clicking a header sorts; the sort is remembered.
#[gpui::test]
fn r_ui_08_header_click_sorts(cx: &mut TestAppContext) {
    let (view, cx, _) = open(cx);
    click(cx, "header-bytes-in", Modifiers::none());
    assert_eq!(labels(&view, cx), ["Safari", "Mail", "Unknown Process"]);
    let saved = cx.update(|_, cx| springtail_ui::window_state::SavedLayout::current(cx));
    assert_eq!(saved.sort.column, SortColumn::DataIn);
    click(cx, "header-name", Modifiers::none());
    assert_eq!(labels(&view, cx), ["Mail", "Safari", "Unknown Process"]);
}

/// R-UI-08: ⌘-click and ⇧-click select several rows; all of them are highlighted.
#[gpui::test]
fn r_ui_08_modifier_clicks_select_rows(cx: &mut TestAppContext) {
    let (view, cx, _) = open(cx);
    click(cx, "row-0", Modifiers::none());
    click(cx, "row-2", Modifiers::command());
    assert_eq!(
        view.read_with(cx, |v, _| v.view_model().selection().len()),
        2
    );
    click(cx, "row-0", Modifiers::none());
    click(cx, "row-2", Modifiers::shift());
    assert_eq!(
        view.read_with(cx, |v, _| v.view_model().selection().len()),
        3
    );
}

/// R-UI-08: ⌘C copies the selected rows; ⌘A selects every row.
#[gpui::test]
fn r_ui_08_copy_selected_rows(cx: &mut TestAppContext) {
    let (_view, cx, _) = open(cx);
    click(cx, "row-0", Modifiers::none());
    cx.simulate_keystrokes("cmd-a cmd-c");
    let text = cx.update(|_, cx| cx.read_from_clipboard().and_then(|c| c.text()));
    assert_eq!(text.expect("copied").lines().count(), 3);
}

/// R-UI-08: right-click shows Copy and Reveal in Finder for the row under the pointer;
/// choosing Reveal shows the app bundles in Finder.
#[gpui::test]
fn r_ui_08_context_menu(cx: &mut TestAppContext) {
    let (view, cx, shell) = open(cx);
    *shell.pick.borrow_mut() = Some(1);
    let at = cx.debug_bounds("row-1").expect("row").center();
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    cx.run_until_parked();
    let menus = shell.menus.borrow().clone();
    let titles: Vec<_> = menus
        .last()
        .expect("menu shown")
        .iter()
        .map(|e| e.title.clone())
        .collect();
    assert_eq!(titles, ["Copy", "Reveal in Finder"]);
    assert_eq!(
        view.read_with(cx, |v, _| v.view_model().rows()[1].label.clone()),
        "Safari"
    );
    assert_eq!(
        *shell.revealed.borrow(),
        [PathBuf::from("/Applications/Safari.app")],
        "the bundle, not the binary inside it"
    );
}

/// R-UI-08: typing in the list selects the first row that starts with the letters.
#[gpui::test]
fn r_ui_08_typing_selects_row(cx: &mut TestAppContext) {
    let (view, cx, _) = open(cx);
    click(cx, "row-0", Modifiers::none());
    cx.simulate_keystrokes("s a");
    let sel = view.read_with(cx, |v, _| {
        v.view_model()
            .selected_index()
            .map(|i| v.view_model().rows()[i].label.clone())
    });
    assert_eq!(sel.as_deref(), Some("Safari"));
    // "u" on its own would pick Unknown Process; "sau" matches nothing, so Safari stays.
    cx.simulate_keystrokes("u");
    let sel = view.read_with(cx, |v, _| {
        v.view_model()
            .selected_index()
            .map(|i| v.view_model().rows()[i].label.clone())
    });
    assert_eq!(sel.as_deref(), Some("Safari"), "letters build up a prefix");
}

use gpui::{
    Context, FocusHandle, IntoElement, ParentElement, Render, Styled, TestAppContext, Window, div,
    prelude::*,
};
use springtail_ui::menus::{self, ShowMonitor, ShowRules, ToggleInspector};
use std::cell::RefCell;
use std::rc::Rc;

struct Probe {
    focus: FocusHandle,
    log: Rc<RefCell<Vec<&'static str>>>,
}

impl Render for Probe {
    fn render(&mut self, _w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (a, b, c) = (self.log.clone(), self.log.clone(), self.log.clone());
        div()
            .track_focus(&self.focus)
            .on_action(cx.listener(move |_, _: &ShowMonitor, _, _| a.borrow_mut().push("monitor")))
            .on_action(cx.listener(move |_, _: &ShowRules, _, _| b.borrow_mut().push("rules")))
            .on_action(
                cx.listener(move |_, _: &ToggleInspector, _, _| c.borrow_mut().push("inspector")),
            )
            .size_full()
            .child("probe")
    }
}

/// R-UI-07: standard shortcuts dispatch their actions.
#[gpui::test]
fn r_ui_07_shortcuts_dispatch_actions(cx: &mut TestAppContext) {
    cx.update(|cx| cx.bind_keys(menus::key_bindings()));
    let log = Rc::new(RefCell::new(Vec::new()));
    let log2 = log.clone();
    let (view, cx) = cx.add_window_view(|_, cx| Probe {
        focus: cx.focus_handle(),
        log: log2,
    });
    let focus = cx.update(|_, cx| view.read(cx).focus.clone());
    cx.update(|window, cx| focus.focus(window, cx));
    cx.simulate_keystrokes("cmd-1 cmd-2 alt-cmd-i");
    assert_eq!(*log.borrow(), vec!["monitor", "rules", "inspector"]);
}

/// R-UI-07: the menu bar has the six standard menus, and every required shortcut is bound.
#[test]
fn r_ui_07_standard_menus_and_shortcuts() {
    let names: Vec<String> = menus::app_menus()
        .iter()
        .map(|m| m.name.to_string())
        .collect();
    assert_eq!(
        names,
        ["Springtail", "File", "Edit", "View", "Window", "Help"]
    );
    let keys: Vec<String> = menus::key_bindings()
        .iter()
        .map(|b| {
            b.keystrokes()
                .iter()
                .map(|k| k.unparse(gpui::OperatingSystem::Mac))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect();
    for want in [
        "cmd-,",
        "cmd-f",
        "cmd-n",
        "backspace",
        "cmd-z",
        "cmd-shift-z",
        "cmd-w",
        "cmd-1",
        "cmd-2",
        "alt-cmd-i",
        "alt-cmd-s",
    ] {
        assert!(
            keys.iter().any(|k| k == want),
            "missing shortcut {want}; have {keys:?}"
        );
    }
}

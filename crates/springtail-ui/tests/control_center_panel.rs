//! R-CC-01..03: the Control Center panel's widgets, Edit mode and detaching.
use gpui::{Modifiers, TestAppContext, VisualTestContext, WindowHandle};
use springtail_ui::control_center::layout::{LayoutFile, WidgetKind, WidgetSize};
use springtail_ui::control_center::panel::{ControlCenterLayout, ControlCenterPanel, PanelMode};
use springtail_ui::control_center::{ControlCenter, LiveTraffic};
use springtail_ui::monitor::fixtures::small;
use springtail_ui::status_item::FakeStatusItem;
use springtail_ui::theme::{self, Appearance, FakeSystemAppearance};

struct Opened {
    item: FakeStatusItem,
    center: gpui::Entity<ControlCenter>,
    window: WindowHandle<ControlCenterPanel>,
}

fn open(cx: &mut TestAppContext, file: Option<LayoutFile>) -> Opened {
    cx.update(|cx| {
        theme::install(&FakeSystemAppearance(Appearance::dark()), cx);
        for seq in 1..=10 {
            let mut s = small();
            s.seq = seq;
            s.taken_at.0 += seq * 1000;
            LiveTraffic::publish(&s, cx);
        }
    });
    let mut item = FakeStatusItem::default();
    let center = cx.update(|cx| ControlCenter::start(&mut item, file, cx));
    item.click();
    cx.run_until_parked();
    let window = cx.windows()[0]
        .downcast::<ControlCenterPanel>()
        .expect("panel window");
    Opened {
        item,
        center,
        window,
    }
}

fn click(vcx: &mut VisualTestContext, selector: &'static str) {
    let b = vcx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} drawn"));
    vcx.simulate_click(b.center(), Modifiers::none());
    vcx.run_until_parked();
}

fn layout_kinds(cx: &mut TestAppContext) -> Vec<(WidgetKind, WidgetSize)> {
    cx.update(|cx| {
        cx.global::<ControlCenterLayout>()
            .layout
            .widgets()
            .iter()
            .map(|w| (w.kind, w.size))
            .collect()
    })
}

/// R-CC-01: the popover shows the graph, top apps and DNS lookups (and the speed widget).
#[gpui::test]
fn r_cc_01_popover_shows_widgets(cx: &mut TestAppContext) {
    let o = open(cx, None);
    let mut vcx = VisualTestContext::from_window(o.window.into(), cx);
    vcx.run_until_parked();
    for part in [
        "cc-widget-rates",
        "cc-widget-graph",
        "cc-graph",
        "cc-widget-top-apps",
        "cc-widget-dns",
    ] {
        assert!(vcx.debug_bounds(part).is_some(), "{part} drawn");
    }
}

/// R-CC-01: pointing at the graph shows the values there; leaving the window clears it.
#[gpui::test]
fn r_cc_01_graph_hover(cx: &mut TestAppContext) {
    let o = open(cx, None);
    let mut vcx = VisualTestContext::from_window(o.window.into(), cx);
    vcx.run_until_parked();
    assert!(vcx.debug_bounds("cc-graph-hover").is_none());
    let g = vcx.debug_bounds("cc-graph").expect("graph");
    vcx.simulate_mouse_move(g.center(), None, Modifiers::none());
    vcx.run_until_parked();
    assert!(
        vcx.debug_bounds("cc-graph-hover").is_some(),
        "readout shown"
    );
    vcx.simulate_event(gpui::MouseExitEvent {
        position: g.center(),
        pressed_button: None,
        modifiers: Modifiers::none(),
    });
    vcx.run_until_parked();
    assert!(
        vcx.debug_bounds("cc-graph-hover").is_none(),
        "cleared on leaving"
    );
}

/// R-CC-02: Edit mode removes, re-adds, moves and resizes widgets, and saves the layout.
#[gpui::test]
fn r_cc_02_edit_widgets_in_panel(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("dir");
    let file = LayoutFile(dir.path().join("cc.json"));
    let o = open(cx, Some(file.clone()));
    let mut vcx = VisualTestContext::from_window(o.window.into(), cx);
    vcx.run_until_parked();
    assert!(
        vcx.debug_bounds("cc-remove-graph").is_none(),
        "no controls before Edit"
    );
    click(&mut vcx, "cc-edit");
    click(&mut vcx, "cc-remove-graph");
    assert!(
        vcx.debug_bounds("cc-widget-graph").is_none(),
        "graph removed"
    );
    click(&mut vcx, "cc-up-dns");
    click(&mut vcx, "cc-size-dns");
    click(&mut vcx, "cc-add-graph");
    let want = vec![
        (WidgetKind::Rates, WidgetSize::Full),
        (WidgetKind::DnsLookups, WidgetSize::Half),
        (WidgetKind::TopApps, WidgetSize::Full),
        (WidgetKind::Graph, WidgetSize::Full),
    ];
    assert_eq!(layout_kinds(cx), want);
    let saved: Vec<_> = file
        .load()
        .widgets()
        .iter()
        .map(|w| (w.kind, w.size))
        .collect();
    assert_eq!(saved, want, "saved to disk");
    click(&mut vcx, "cc-edit");
    assert!(
        vcx.debug_bounds("cc-remove-graph").is_none(),
        "Done hides controls"
    );
}

/// R-CC-03: Detach swaps the popover for a floating window that stays when focus leaves;
/// the icon brings it forward, and Attach closes it.
#[gpui::test]
fn r_cc_03_detach_to_floating_window(cx: &mut TestAppContext) {
    let o = open(cx, None);
    let mut vcx = VisualTestContext::from_window(o.window.into(), cx);
    vcx.run_until_parked();
    click(&mut vcx, "cc-detach");
    cx.run_until_parked();
    assert!(
        o.center
            .read_with(cx, |c, _| !c.is_open() && c.is_detached())
    );
    let floating = cx
        .windows()
        .into_iter()
        .filter_map(|w| w.downcast::<ControlCenterPanel>())
        .find(|w| {
            w.read_with(cx, |p, _| p.mode() == PanelMode::Detached)
                .unwrap_or(false)
        })
        .expect("floating window");
    let mut fcx = VisualTestContext::from_window(floating.into(), cx);
    fcx.run_until_parked();
    fcx.deactivate_window();
    cx.run_until_parked();
    assert!(
        o.center.read_with(cx, |c, _| c.is_detached()),
        "stays when focus leaves"
    );
    o.item.click();
    cx.run_until_parked();
    assert!(
        o.center.read_with(cx, |c, _| !c.is_open()),
        "icon doesn't open a popover too"
    );
    click(&mut fcx, "cc-attach");
    cx.run_until_parked();
    assert!(o.center.read_with(cx, |c, _| !c.is_detached()));
    o.item.click();
    cx.run_until_parked();
    assert!(
        o.center.read_with(cx, |c, _| c.is_open()),
        "popover again after attaching"
    );
}

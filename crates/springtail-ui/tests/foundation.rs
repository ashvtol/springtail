use gpui::TestAppContext;
use springtail_ui::app::{APP_NAME, main_window_options, open_main_window};
use springtail_ui::control_center::ControlCenter;
use springtail_ui::monitor::view::{MonitorFeed, MonitorWindow};
use springtail_ui::status_item::FakeStatusItem;
use springtail_ui::theme::{self, Appearance, FakeSystemAppearance};
use std::rc::Rc;

/// R-FND-03: launching opens a main window titled "Springtail".
#[gpui::test]
fn r_fnd_03_main_window_opens(cx: &mut TestAppContext) {
    let title = cx.update(|cx| main_window_options(cx).titlebar.and_then(|t| t.title));
    assert_eq!(title.as_deref(), Some(APP_NAME));
    assert_eq!(APP_NAME, "Springtail");

    let fake = Rc::new(FakeSystemAppearance(Appearance::light()));
    cx.update(|cx| {
        theme::install(fake.as_ref(), cx);
        open_main_window(MonitorFeed::default(), fake.clone(), cx).detach();
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    assert!(cx.windows()[0].downcast::<MonitorWindow>().is_some());
}

/// R-FND-04: clicking the status item opens the popover; clicking again closes it.
#[gpui::test]
fn r_fnd_04_status_item_toggles_popover(cx: &mut TestAppContext) {
    cx.update(|cx| theme::install(&FakeSystemAppearance(Appearance::light()), cx));
    let mut item = FakeStatusItem::default();
    let center = cx.update(|cx| ControlCenter::start(&mut item, None, cx));
    assert_eq!(cx.windows().len(), 0);

    item.click();
    cx.run_until_parked();
    assert!(center.read_with(cx, |c, _| c.is_open()));
    assert_eq!(cx.windows().len(), 1);

    item.click();
    cx.run_until_parked();
    assert!(!center.read_with(cx, |c, _| c.is_open()));
    assert_eq!(cx.windows().len(), 0);
}

/// R-FND-04 + R-UI-07: "Show Network Monitor" (⌘1, popover button) brings the monitor window forward.
#[gpui::test]
fn r_fnd_04_show_monitor_finds_window(cx: &mut TestAppContext) {
    let fake = Rc::new(FakeSystemAppearance(Appearance::light()));
    assert!(
        !cx.update(springtail_ui::app::show_monitor),
        "no window yet"
    );
    cx.update(|cx| {
        theme::install(fake.as_ref(), cx);
        open_main_window(MonitorFeed::default(), fake.clone(), cx).detach();
    });
    cx.run_until_parked();
    assert!(cx.update(springtail_ui::app::show_monitor));
}

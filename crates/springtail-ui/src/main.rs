use gpui::App;
use gpui::prelude::*;
use gpui_platform::application;
use springtail_ui::app::open_main_window;
use springtail_ui::control_center::ControlCenter;

fn main() {
    application().run(|cx: &mut App| {
        #[cfg(target_os = "macos")]
        springtail_ui::theme::install(&springtail_ui::theme::MacSystemAppearance, cx);
        #[cfg(not(target_os = "macos"))]
        springtail_ui::theme::install(
            &springtail_ui::theme::FakeSystemAppearance(springtail_ui::theme::Appearance::light()),
            cx,
        );
        springtail_ui::menus::install(cx);
        open_main_window(cx).detach_and_log_err(cx);
        #[cfg(target_os = "macos")]
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            let mut item = springtail_ui::status_item::MacStatusItem::new(mtm);
            let center = ControlCenter::start(&mut item, cx);
            // The status item and its target must live as long as the app.
            std::mem::forget(item);
            std::mem::forget(center);
        }
        cx.activate(true);
    });
}

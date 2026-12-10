use gpui::App;
use gpui::prelude::*;
use gpui_platform::application;
use springtail_ui::app::open_main_window;
use springtail_ui::capture;
use springtail_ui::control_center::ControlCenter;
use springtail_ui::theme::{self, SystemAppearance};
use std::rc::Rc;

fn appearance() -> Rc<dyn SystemAppearance> {
    #[cfg(target_os = "macos")]
    return Rc::new(theme::MacSystemAppearance);
    #[cfg(not(target_os = "macos"))]
    return Rc::new(theme::FakeSystemAppearance(theme::Appearance::light()));
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    application().run(move |cx: &mut App| {
        let appearance = appearance();
        theme::install(appearance.as_ref(), cx);
        springtail_ui::menus::install(cx);
        cx.bind_keys(springtail_ui::monitor::view::key_bindings());

        let feed = match args
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .as_slice()
        {
            ["--demo", ..] => capture::start_demo(),
            ["--pcap", path, ..] => capture::start_file(std::path::Path::new(path), vec![]),
            _ => capture::start_live(None),
        };
        open_main_window(feed, appearance, cx).detach_and_log_err(cx);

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

use gpui::App;
use gpui::prelude::*;
use gpui_platform::application;
use springtail_ui::app::open_main_window;
use springtail_ui::capture;
use springtail_ui::control_center::ControlCenter;
use springtail_ui::theme::{self, SystemAppearance};
use std::rc::Rc;

fn appearance() -> Rc<dyn SystemAppearance> {
    // Dev hook for screenshots: SPRINGTAIL_APPEARANCE=dark|light pins the theme.
    match std::env::var("SPRINGTAIL_APPEARANCE").as_deref() {
        Ok("dark") => return Rc::new(theme::FakeSystemAppearance(theme::Appearance::dark())),
        Ok("light") => return Rc::new(theme::FakeSystemAppearance(theme::Appearance::light())),
        _ => {}
    }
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
        capture::install_file_actions(appearance.clone(), cx);
        springtail_ui::app::install_window_actions(cx);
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
        let window = open_main_window(feed, appearance, cx);
        #[cfg(feature = "dev-screenshot")]
        if let Ok(path) = std::env::var("SPRINGTAIL_SCREENSHOT") {
            dev_screenshot(window, path, cx);
        } else {
            window.detach_and_log_err(cx);
        }
        #[cfg(not(feature = "dev-screenshot"))]
        window.detach_and_log_err(cx);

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

/// Dev hook (`--features dev-screenshot`): `SPRINGTAIL_SCREENSHOT=/path.png` lets the feed run,
/// expands the tree, selects a connection, renders the window to a PNG and quits.
/// `SPRINGTAIL_SCREENSHOT_PANELS=history,map` opens those panels first;
/// `SPRINGTAIL_SCREENSHOT_SELECT=<row label>` selects that row instead of the fourth;
/// `SPRINGTAIL_SCREENSHOT_QUERY=<text>` types that into search first.
#[cfg(feature = "dev-screenshot")]
fn dev_screenshot(
    window: gpui::Task<
        anyhow::Result<gpui::WindowHandle<springtail_ui::monitor::view::MonitorWindow>>,
    >,
    path: String,
    cx: &mut App,
) {
    use std::time::Duration;
    cx.spawn(async move |cx| {
        let handle = match window.await {
            Ok(h) => h,
            Err(e) => return eprintln!("window failed: {e:#}"),
        };
        cx.background_executor().timer(Duration::from_secs(4)).await;
        let panels = std::env::var("SPRINGTAIL_SCREENSHOT_PANELS").unwrap_or_default();
        let select = std::env::var("SPRINGTAIL_SCREENSHOT_SELECT").ok();
        let query = std::env::var("SPRINGTAIL_SCREENSHOT_QUERY").ok();
        let _ = handle.update(cx, |view, _, cx| {
            if let Some(q) = &query {
                view.set_search_text(q, cx);
            }
            let vm = view.view_model_mut();
            vm.set_expand_all(true);
            let row = select
                .as_deref()
                .and_then(|label| vm.rows().iter().find(|r| r.label == label).map(|r| r.id));
            match row {
                Some(id) => vm.select(Some(id)),
                None => vm.select_index(3),
            }
            if panels.split(',').any(|p| p == "history") {
                view.toggle_history(cx);
            }
            if panels.split(',').any(|p| p == "map") {
                view.toggle_map(cx);
            }
            cx.notify();
        });
        cx.background_executor().timer(Duration::from_secs(1)).await;
        let _ = cx.update_window(handle.into(), |_, window, cx| {
            // An occluded window gets no display-link frames, so draw one explicitly.
            window.draw(cx).clear(cx);
            let result = window.render_to_image();
            match result {
                Ok(img) => {
                    if let Err(e) = img.save(&path) {
                        eprintln!("screenshot save failed: {e}");
                    }
                }
                Err(e) => eprintln!("screenshot failed: {e:#}"),
            }
        });
        cx.update(|cx| cx.quit());
    })
    .detach();
}

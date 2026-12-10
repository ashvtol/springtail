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
        cx.bind_keys(springtail_ui::rules::window::key_bindings());
        // The demo shows sample rules and saves nothing; otherwise the user's library.
        if args.first().is_some_and(|a| a == "--demo") {
            springtail_ui::rules::install(springtail_ui::rules::demo_library(), None, cx);
        } else {
            let file = springtail_ui::rules::default_library_file();
            springtail_ui::rules::install(file.load(), Some(file), cx);
            // R-GRP-02 / R-BLK-03: keep subscriptions and blocklists current.
            springtail_ui::rules::refresh::install(
                std::sync::Arc::new(springtail_ui::net::HttpFetcher::default()),
                springtail_rules::sync::DirCopies(
                    springtail_ui::capture::support_dir().join("blocklists"),
                ),
                true,
                cx,
            );
        }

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
        // Screenshot runs start from the default layout and save nothing.
        if std::env::var("SPRINGTAIL_SCREENSHOT").is_err() {
            springtail_ui::window_state::SavedLayout::install(
                springtail_ui::window_state::LayoutStateFile::default_location(),
                cx,
            );
        }
        let window = open_main_window(feed, appearance, cx);
        #[cfg(feature = "dev-screenshot")]
        if let (Ok(path), Ok(how)) = (
            std::env::var("SPRINGTAIL_SCREENSHOT"),
            std::env::var("SPRINGTAIL_SCREENSHOT_RULES"),
        ) {
            window.detach_and_log_err(cx);
            dev_rules_screenshot(how, path, cx);
        } else if let Ok(path) = std::env::var("SPRINGTAIL_SCREENSHOT")
            && std::env::var("SPRINGTAIL_SCREENSHOT_CC").is_err()
        {
            dev_screenshot(window, path, cx);
        } else {
            window.detach_and_log_err(cx);
        }
        #[cfg(not(feature = "dev-screenshot"))]
        window.detach_and_log_err(cx);

        #[cfg(target_os = "macos")]
        if let Some(mtm) = objc2::MainThreadMarker::new() {
            let mut item = springtail_ui::status_item::MacStatusItem::new(mtm);
            let center = ControlCenter::start(
                &mut item,
                Some(springtail_ui::control_center::layout::LayoutFile::default_location()),
                cx,
            );
            #[cfg(feature = "dev-screenshot")]
            if let (Ok(path), Ok(how)) = (
                std::env::var("SPRINGTAIL_SCREENSHOT"),
                std::env::var("SPRINGTAIL_SCREENSHOT_CC"),
            ) {
                dev_cc_screenshot(center.clone(), how, path, cx);
            }
            // Dev: SPRINGTAIL_DEV_DETACHED=1 opens the Control Center detached at launch.
            #[cfg(feature = "dev-screenshot")]
            if std::env::var("SPRINGTAIL_DEV_DETACHED").is_ok() {
                center.update(cx, |c, cx| c.detach(cx));
            }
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
/// `SPRINGTAIL_SCREENSHOT_SELECT=<row label>[|<row label>…]` selects those rows instead of
/// the fourth; `SPRINGTAIL_SCREENSHOT_SORT=in|out|name` clicks that header;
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
            if let Ok(col) = std::env::var("SPRINGTAIL_SCREENSHOT_SORT") {
                use springtail_ui::monitor::view_model::SortColumn;
                let col = match col.as_str() {
                    "in" => SortColumn::DataIn,
                    "out" => SortColumn::DataOut,
                    _ => SortColumn::Name,
                };
                view.sort_by_column(col, cx);
            }
            let vm = view.view_model_mut();
            vm.set_expand_all(true);
            let rows: Vec<_> = select
                .as_deref()
                .unwrap_or("")
                .split('|')
                .filter_map(|label| vm.rows().iter().find(|r| r.label == label).map(|r| r.id))
                .collect();
            match rows.split_first() {
                Some((first, rest)) => {
                    vm.select(Some(*first));
                    for id in rest {
                        vm.toggle_in_selection(*id);
                    }
                }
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

/// Dev hook: `SPRINGTAIL_SCREENSHOT_RULES=<n>[,filter=<deny|disabled|redundant|recent>][,scope=<blocklists|group id>]`
/// opens the Rules window, selects the n-th rule (none if `-`), renders it and quits.
#[cfg(feature = "dev-screenshot")]
fn dev_rules_screenshot(how: String, path: String, cx: &mut App) {
    use springtail_ui::rules::view_model::QuickFilter;
    use std::time::Duration;
    let window = springtail_ui::rules::show_rules(cx);
    let mut parts = how.split(',');
    let pick: Option<usize> = parts.next().and_then(|n| n.parse().ok());
    let rest: Vec<&str> = parts.collect();
    let scope = rest
        .iter()
        .find_map(|p| p.strip_prefix("scope="))
        .map(str::to_owned);
    let filter = rest
        .iter()
        .find_map(|p| p.strip_prefix("filter="))
        .and_then(|f| match f {
            "deny" => Some(QuickFilter::Deny),
            "disabled" => Some(QuickFilter::Disabled),
            "redundant" => Some(QuickFilter::Redundant),
            "recent" => Some(QuickFilter::RecentlyChanged),
            _ => None,
        });
    cx.spawn(async move |cx| {
        let handle = match window.await {
            Ok(h) => h,
            Err(e) => return eprintln!("window failed: {e:#}"),
        };
        cx.update(|cx| {
            let model = springtail_ui::rules::RulesModel::get(cx);
            model.update(cx, |vm, cx| {
                use springtail_ui::rules::view_model::Scope;
                match scope.as_deref() {
                    Some("blocklists") => {
                        vm.set_catalogue_enabled("blp-ads", true);
                        vm.set_scope(Scope::Blocklists);
                    }
                    Some(g) => {
                        if let Ok(n) = g.parse() {
                            vm.set_scope(Scope::Group(springtail_rules::library::GroupId(n)));
                        }
                    }
                    None => {}
                }
                vm.set_filter(filter);
                let id = pick.and_then(|n| vm.rows().get(n).map(|r| r.id));
                vm.select(id);
                cx.notify();
            });
        });
        cx.background_executor().timer(Duration::from_secs(1)).await;
        let _ = cx.update_window(handle.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            match window.render_to_image() {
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

/// Dev hook: with `SPRINGTAIL_SCREENSHOT_CC=popover|detached` (optionally `,edit`), renders the
/// Control Center instead of the monitor. `SPRINGTAIL_SCREENSHOT_CC_HOVER=0.6` points at that
/// fraction of the graph.
#[cfg(feature = "dev-screenshot")]
fn dev_cc_screenshot(center: gpui::Entity<ControlCenter>, how: String, path: String, cx: &mut App) {
    use springtail_ui::control_center::panel::ControlCenterPanel;
    use std::time::Duration;
    let detached = how.split(',').any(|h| h == "detached");
    let edit = how.split(',').any(|h| h == "edit");
    if how.split(',').any(|h| h == "halves") {
        // A sample layout, not saved: Speed and DNS side by side.
        use springtail_ui::control_center::layout::{WidgetKind, WidgetSize};
        use springtail_ui::control_center::panel::ControlCenterLayout;
        ControlCenterLayout::install(None, cx);
        ControlCenterLayout::edit(cx, |l| {
            l.move_by(WidgetKind::DnsLookups, -2);
            l.set_size(WidgetKind::Rates, WidgetSize::Half);
            l.set_size(WidgetKind::DnsLookups, WidgetSize::Half);
        });
    }
    let hover: Option<f32> = std::env::var("SPRINGTAIL_SCREENSHOT_CC_HOVER")
        .ok()
        .and_then(|h| h.parse().ok());
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(4)).await;
        center.update(
            cx,
            |c, cx| {
                if detached { c.detach(cx) } else { c.toggle(cx) }
            },
        );
        cx.background_executor().timer(Duration::from_secs(1)).await;
        let Some(handle) = cx.update(|cx| {
            cx.windows()
                .into_iter()
                .filter_map(|w| w.downcast::<ControlCenterPanel>())
                .next()
        }) else {
            return eprintln!("no Control Center window");
        };
        let _ = handle.update(cx, |panel, _, cx| {
            panel.set_editing(edit, cx);
            panel.set_hover(hover, cx);
        });
        cx.background_executor()
            .timer(Duration::from_millis(500))
            .await;
        let _ = cx.update_window(handle.into(), |_, window, cx| {
            window.draw(cx).clear(cx);
            match window.render_to_image() {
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

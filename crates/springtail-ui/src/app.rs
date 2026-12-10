//! Main window (R-FND-03): the Network Monitor.

use crate::monitor::view::{MonitorFeed, MonitorWindow};
use crate::theme::SystemAppearance;
use gpui::{
    App, AppContext, Bounds, Task, TitlebarOptions, WindowBounds, WindowHandle, WindowOptions,
    point, px, size,
};
use std::rc::Rc;

pub const APP_NAME: &str = "Springtail";

/// Standard macOS window with traffic lights over a unified toolbar (R-UI-03).
pub fn main_window_options(cx: &App) -> WindowOptions {
    let min = size(px(760.), px(420.));
    // R-UI-11: reopen where the user left it, if that's still on a screen.
    let displays: Vec<_> = cx.displays().iter().map(|d| d.bounds()).collect();
    let bounds = crate::window_state::restore_bounds(
        crate::window_state::SavedLayout::current(cx).bounds,
        &displays,
        min,
    )
    .unwrap_or_else(|| Bounds::centered(None, size(px(1180.), px(740.)), cx));
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(18.), px(18.))),
        }),
        window_min_size: Some(min),
        ..Default::default()
    }
}

pub fn open_main_window(
    feed: MonitorFeed,
    appearance: Rc<dyn SystemAppearance>,
    cx: &mut App,
) -> Task<anyhow::Result<WindowHandle<MonitorWindow>>> {
    let options = main_window_options(cx);
    cx.open_window(options, move |window, cx| {
        window.set_window_title(APP_NAME);
        cx.new(|cx| MonitorWindow::new(feed, appearance, window, cx))
    })
}

/// Brings the first Network Monitor window to the front. Returns false if none is open.
pub fn show_monitor(cx: &mut App) -> bool {
    let Some(handle) = cx
        .windows()
        .into_iter()
        .find_map(|w| w.downcast::<crate::monitor::view::MonitorWindow>())
    else {
        return false;
    };
    cx.activate(true);
    handle
        .update(cx, |_, window, _| window.activate_window())
        .is_ok()
}

/// Handles app-level window actions (Show Network Monitor).
pub fn install_window_actions(cx: &mut App) {
    cx.on_action(|_: &crate::menus::ShowMonitor, cx| {
        show_monitor(cx);
    });
    cx.on_action(|_: &crate::menus::ShowRules, cx| {
        if crate::rules::RulesModel::try_get(cx).is_some() {
            gpui::TaskExt::detach_and_log_err(crate::rules::show_rules(cx), cx);
        }
    });
}

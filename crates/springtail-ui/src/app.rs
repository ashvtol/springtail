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
    let bounds = Bounds::centered(None, size(px(1180.), px(740.)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(18.), px(18.))),
        }),
        window_min_size: Some(size(px(760.), px(420.))),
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

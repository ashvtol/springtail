//! Main window (R-FND-03).

use gpui::{
    App, AppContext, Bounds, Context, IntoElement, ParentElement, Render, Styled, Task,
    TitlebarOptions, Window, WindowBounds, WindowHandle, WindowOptions, div, px, size,
};

pub const APP_NAME: &str = "Springtail";

/// Root view of the main window. Replaced by the Monitor layout in S2.
pub struct MainWindow;

impl Render for MainWindow {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(APP_NAME)
    }
}

/// Window options for the main window: standard title bar titled "Springtail".
pub fn main_window_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(1100.), px(720.)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            ..Default::default()
        }),
        window_min_size: Some(size(px(640.), px(400.))),
        ..Default::default()
    }
}

pub fn open_main_window(cx: &mut App) -> Task<anyhow::Result<WindowHandle<MainWindow>>> {
    let options = main_window_options(cx);
    cx.open_window(options, |_, cx| cx.new(|_| MainWindow))
}

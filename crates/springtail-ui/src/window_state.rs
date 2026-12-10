//! The monitor window's layout, restored on relaunch (R-UI-11).

use crate::monitor::view_model::{SidebarItem, Sort};
use gpui::{App, Bounds, Global, Pixels, Size, point, px, size};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Window frame in screen points.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SavedBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl SavedBounds {
    pub fn from_bounds(b: Bounds<Pixels>) -> Self {
        Self {
            x: f32::from(b.origin.x),
            y: f32::from(b.origin.y),
            width: f32::from(b.size.width),
            height: f32::from(b.size.height),
        }
    }
}

/// What the monitor window restores. Fields missing from an older file take their defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MonitorLayout {
    pub bounds: Option<SavedBounds>,
    pub sidebar: SidebarItem,
    pub show_sidebar: bool,
    pub show_inspector: bool,
    pub show_history: bool,
    pub show_map: bool,
    pub sort: Sort,
}

impl Default for MonitorLayout {
    fn default() -> Self {
        Self {
            bounds: None,
            sidebar: SidebarItem::All,
            show_sidebar: true,
            show_inspector: true,
            show_history: false,
            show_map: false,
            sort: Sort::default(),
        }
    }
}

/// Where the layout lives on disk.
#[derive(Debug, Clone)]
pub struct LayoutStateFile(pub PathBuf);

impl LayoutStateFile {
    /// `~/Library/Application Support/Springtail/window.json`.
    pub fn default_location() -> Self {
        Self(crate::capture::support_dir().join("window.json"))
    }

    pub fn load(&self) -> MonitorLayout {
        std::fs::read_to_string(&self.0)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, layout: &MonitorLayout) -> std::io::Result<()> {
        if let Some(dir) = self.0.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(layout).map_err(std::io::Error::other)?;
        std::fs::write(&self.0, text)
    }
}

/// The layout, app-wide; saved on every change when it has a file.
#[derive(Default)]
pub struct SavedLayout {
    pub layout: MonitorLayout,
    file: Option<LayoutStateFile>,
}

impl Global for SavedLayout {}

impl SavedLayout {
    pub fn new(layout: MonitorLayout, file: Option<LayoutStateFile>) -> Self {
        Self { layout, file }
    }

    /// Loads from `file` and makes it the app's saved layout.
    pub fn install(file: LayoutStateFile, cx: &mut App) {
        cx.set_global(Self::new(file.load(), Some(file)));
    }

    pub fn current(cx: &App) -> MonitorLayout {
        cx.try_global::<SavedLayout>()
            .map(|s| s.layout.clone())
            .unwrap_or_default()
    }

    /// Changes the layout and saves it if anything changed.
    pub fn update(cx: &mut App, f: impl FnOnce(&mut MonitorLayout)) {
        let this = cx.default_global::<SavedLayout>();
        let before = this.layout.clone();
        f(&mut this.layout);
        if this.layout != before
            && let Some(file) = &this.file
            && let Err(e) = file.save(&this.layout)
        {
            log::warn!("could not save window layout: {e}");
        }
    }
}

/// Saved bounds to open the window at, or `None` to centre it: the window has to overlap
/// a connected display by a usable amount (a display may have been unplugged), and it
/// never opens smaller than `min`.
pub fn restore_bounds(
    saved: Option<SavedBounds>,
    displays: &[Bounds<Pixels>],
    min: Size<Pixels>,
) -> Option<Bounds<Pixels>> {
    let s = saved?;
    let b = Bounds::new(
        point(px(s.x), px(s.y)),
        size(px(s.width).max(min.width), px(s.height).max(min.height)),
    );
    let visible = displays.iter().any(|d| {
        let i = d.intersect(&b);
        i.size.width >= px(120.) && i.size.height >= px(60.)
    });
    visible.then_some(b)
}

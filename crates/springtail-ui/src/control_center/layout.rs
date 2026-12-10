//! Which Control Center widgets show, in what order and at what width (R-CC-02).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WidgetKind {
    /// Current download and upload rates.
    Rates,
    /// Traffic over the last few minutes, with hover.
    Graph,
    /// Busiest apps since capture started.
    TopApps,
    /// DNS queries sent since capture started.
    DnsLookups,
}

impl WidgetKind {
    pub const ALL: [WidgetKind; 4] = [
        WidgetKind::Rates,
        WidgetKind::Graph,
        WidgetKind::TopApps,
        WidgetKind::DnsLookups,
    ];

    pub fn label(self) -> &'static str {
        match self {
            WidgetKind::Rates => "Speed",
            WidgetKind::Graph => "Traffic Graph",
            WidgetKind::TopApps => "Top Apps",
            WidgetKind::DnsLookups => "DNS Lookups",
        }
    }

    /// About how tall the widget draws, in points, for sizing the panel.
    pub fn height(self) -> f32 {
        match self {
            WidgetKind::Rates | WidgetKind::DnsLookups => 70.,
            WidgetKind::Graph => 112.,
            WidgetKind::TopApps => 186.,
        }
    }

    /// Stable id for debug selectors and tests, e.g. `top-apps`.
    pub fn id(self) -> &'static str {
        match self {
            WidgetKind::Rates => "rates",
            WidgetKind::Graph => "graph",
            WidgetKind::TopApps => "top-apps",
            WidgetKind::DnsLookups => "dns",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WidgetSize {
    /// Half the panel's width; two sit side by side.
    Half,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Widget {
    pub kind: WidgetKind,
    pub size: WidgetSize,
}

impl Widget {
    /// About how tall the widget draws, in points (a half-width Speed widget stacks).
    pub fn height(self) -> f32 {
        match (self.kind, self.size) {
            (WidgetKind::Rates, WidgetSize::Half) => 120.,
            (kind, _) => kind.height(),
        }
    }

    pub fn full(kind: WidgetKind) -> Self {
        Self {
            kind,
            size: WidgetSize::Full,
        }
    }

    pub fn half(kind: WidgetKind) -> Self {
        Self {
            kind,
            size: WidgetSize::Half,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetLayout {
    widgets: Vec<Widget>,
}

impl Default for WidgetLayout {
    fn default() -> Self {
        Self::new(vec![
            Widget::full(WidgetKind::Rates),
            Widget::full(WidgetKind::Graph),
            Widget::full(WidgetKind::TopApps),
            Widget::full(WidgetKind::DnsLookups),
        ])
    }
}

impl WidgetLayout {
    /// Keeps the first of any repeated widget.
    pub fn new(widgets: Vec<Widget>) -> Self {
        let mut out: Vec<Widget> = Vec::new();
        for w in widgets {
            if !out.iter().any(|o| o.kind == w.kind) {
                out.push(w);
            }
        }
        Self { widgets: out }
    }

    pub fn widgets(&self) -> &[Widget] {
        &self.widgets
    }

    /// Widgets not shown, in the standard order (for "add" buttons).
    pub fn hidden(&self) -> Vec<WidgetKind> {
        WidgetKind::ALL
            .into_iter()
            .filter(|k| !self.widgets.iter().any(|w| w.kind == *k))
            .collect()
    }

    fn position(&self, kind: WidgetKind) -> Option<usize> {
        self.widgets.iter().position(|w| w.kind == kind)
    }

    /// Shows `kind` at the end, full width. Does nothing if it is already shown.
    pub fn add(&mut self, kind: WidgetKind) {
        if self.position(kind).is_none() {
            self.widgets.push(Widget::full(kind));
        }
    }

    pub fn remove(&mut self, kind: WidgetKind) {
        self.widgets.retain(|w| w.kind != kind);
    }

    /// Moves `kind` by `delta` places (negative is up), stopping at the ends.
    pub fn move_by(&mut self, kind: WidgetKind, delta: isize) {
        let Some(from) = self.position(kind) else {
            return;
        };
        let last = self.widgets.len().saturating_sub(1) as isize;
        let to = (from as isize + delta).clamp(0, last) as usize;
        let w = self.widgets.remove(from);
        self.widgets.insert(to, w);
    }

    pub fn set_size(&mut self, kind: WidgetKind, size: WidgetSize) {
        if let Some(i) = self.position(kind) {
            self.widgets[i].size = size;
        }
    }

    pub fn toggle_size(&mut self, kind: WidgetKind) {
        if let Some(i) = self.position(kind) {
            self.widgets[i].size = match self.widgets[i].size {
                WidgetSize::Half => WidgetSize::Full,
                WidgetSize::Full => WidgetSize::Half,
            };
        }
    }

    /// Rows to draw: two half-width widgets in a row when they are next to each other;
    /// everything else alone.
    pub fn rows(&self) -> Vec<Vec<Widget>> {
        let mut rows: Vec<Vec<Widget>> = Vec::new();
        for w in &self.widgets {
            match rows.last_mut() {
                Some(row)
                    if w.size == WidgetSize::Half
                        && row.len() == 1
                        && row[0].size == WidgetSize::Half =>
                {
                    row.push(*w)
                }
                _ => rows.push(vec![*w]),
            }
        }
        rows
    }
}

/// Where the layout lives on disk.
#[derive(Debug, Clone)]
pub struct LayoutFile(pub PathBuf);

impl LayoutFile {
    /// `~/Library/Application Support/Springtail/control-center.json`.
    pub fn default_location() -> Self {
        Self(crate::capture::support_dir().join("control-center.json"))
    }

    /// The saved layout, or the default when the file is missing or unreadable.
    pub fn load(&self) -> WidgetLayout {
        std::fs::read_to_string(&self.0)
            .ok()
            .and_then(|s| serde_json::from_str::<WidgetLayout>(&s).ok())
            .map(|l| WidgetLayout::new(l.widgets))
            .unwrap_or_default()
    }

    pub fn save(&self, layout: &WidgetLayout) -> std::io::Result<()> {
        if let Some(dir) = Path::new(&self.0).parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(layout).map_err(std::io::Error::other)?;
        std::fs::write(&self.0, text)
    }
}

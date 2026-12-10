//! Traffic history chart (S6-T2, R-HIS-02): which bars to draw for a range, paging, and
//! what hovering a bar shows. Plain Rust; `history_view` draws it.

use jiff::Timestamp as JiffTs;
use jiff::tz::TimeZone;
use springtail_core::model::Timestamp;
use springtail_store::{Dimension, HistoryStore, Point, Ranked, Resolution};
use std::sync::Mutex;

const HOUR: u64 = 60 * 60_000;
const DAY: u64 = 24 * HOUR;

/// Where the chart reads totals from (the history database, or a test double).
pub trait HistorySource: Send + Sync {
    fn series(&self, res: Resolution, from: Timestamp, to: Timestamp) -> Vec<Point>;
    fn top_apps(&self, res: Resolution, from: Timestamp, to: Timestamp, n: usize) -> Vec<Ranked>;
}

impl HistorySource for Mutex<HistoryStore> {
    fn series(&self, res: Resolution, from: Timestamp, to: Timestamp) -> Vec<Point> {
        let Ok(store) = self.lock() else {
            return vec![];
        };
        store
            .series(res, Dimension::App, None, from, to)
            .unwrap_or_else(|e| {
                log::error!("could not read history: {e}");
                vec![]
            })
    }

    fn top_apps(&self, res: Resolution, from: Timestamp, to: Timestamp, n: usize) -> Vec<Ranked> {
        let Ok(store) = self.lock() else {
            return vec![];
        };
        store
            .top(res, Dimension::App, from, to, n)
            .unwrap_or_else(|e| {
                log::error!("could not read history: {e}");
                vec![]
            })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HistoryRange {
    Day,
    Week,
    Month,
    Year,
}

impl HistoryRange {
    pub const ALL: [HistoryRange; 4] = [
        HistoryRange::Day,
        HistoryRange::Week,
        HistoryRange::Month,
        HistoryRange::Year,
    ];

    pub fn label(self) -> &'static str {
        match self {
            HistoryRange::Day => "Day",
            HistoryRange::Week => "Week",
            HistoryRange::Month => "Month",
            HistoryRange::Year => "Year",
        }
    }

    fn span_ms(self) -> u64 {
        match self {
            HistoryRange::Day => DAY,
            HistoryRange::Week => 7 * DAY,
            HistoryRange::Month => 30 * DAY,
            HistoryRange::Year => 365 * DAY,
        }
    }

    /// Day and week bars are hours; month and year bars are days.
    pub fn resolution(self) -> Resolution {
        match self {
            HistoryRange::Day | HistoryRange::Week => Resolution::Hour,
            HistoryRange::Month | HistoryRange::Year => Resolution::Day,
        }
    }

    fn latest_title(self) -> &'static str {
        match self {
            HistoryRange::Day => "Last 24 hours",
            HistoryRange::Week => "Last 7 days",
            HistoryRange::Month => "Last 30 days",
            HistoryRange::Year => "Last 12 months",
        }
    }
}

/// One page of the chart: `[end - span, end)`, `end` on a bucket edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryWindow {
    pub range: HistoryRange,
    end: Timestamp,
}

impl HistoryWindow {
    /// The page that ends with the bucket holding `now`.
    pub fn latest(range: HistoryRange, now: Timestamp) -> Self {
        let res = range.resolution();
        Self {
            range,
            end: Timestamp(res.bucket(now).0 + res.bucket_ms()),
        }
    }

    pub fn with_range(self, range: HistoryRange, now: Timestamp) -> Self {
        Self::latest(range, now)
    }

    pub fn start(&self) -> Timestamp {
        Timestamp(self.end.0.saturating_sub(self.range.span_ms()))
    }

    pub fn end(&self) -> Timestamp {
        self.end
    }

    pub fn bucket_ms(&self) -> u64 {
        self.range.resolution().bucket_ms()
    }

    pub fn bar_count(&self) -> usize {
        (self.range.span_ms() / self.bucket_ms()) as usize
    }

    pub fn is_latest(&self, now: Timestamp) -> bool {
        *self == Self::latest(self.range, now)
    }

    /// The page before, while at least one of its bars is still kept.
    pub fn previous(&self, now: Timestamp) -> Option<Self> {
        let prev = Self {
            range: self.range,
            end: self.start(),
        };
        let kept_from = now.0.saturating_sub(self.range.resolution().retention_ms());
        (prev.end.0 > kept_from + self.bucket_ms()).then_some(prev)
    }

    /// The page after, unless this one already holds `now`.
    pub fn next(&self, now: Timestamp) -> Option<Self> {
        (!self.is_latest(now)).then(|| Self {
            range: self.range,
            end: Timestamp(self.end.0 + self.range.span_ms()),
        })
    }

    pub fn title(&self, now: Timestamp, tz: &TimeZone) -> String {
        if self.is_latest(now) {
            return self.range.latest_title().into();
        }
        match self.range.resolution() {
            Resolution::Day => format!(
                "{} – {}",
                fmt(self.start(), tz, "%-d %b %Y"),
                fmt(Timestamp(self.end.0 - DAY), tz, "%-d %b %Y")
            ),
            _ => format!(
                "{} – {}",
                fmt(self.start(), tz, "%a %-d %b %Y, %H:%M"),
                fmt(self.end, tz, "%a %-d %b %Y, %H:%M")
            ),
        }
    }
}

fn fmt(t: Timestamp, tz: &TimeZone, pattern: &str) -> String {
    i64::try_from(t.0)
        .ok()
        .and_then(|ms| JiffTs::from_millisecond(ms).ok())
        .map(|ts| ts.to_zoned(tz.clone()).strftime(pattern).to_string())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bar {
    pub start: Timestamp,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

/// What hovering a bar shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoverInfo {
    pub label: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub top_apps: Vec<Ranked>,
}

/// How many apps the hover lists.
pub const HOVER_TOP_APPS: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryChart {
    pub window: HistoryWindow,
    bars: Vec<Bar>,
}

impl HistoryChart {
    /// Reads the window's totals; buckets without data become zero bars.
    pub fn load(window: HistoryWindow, src: &dyn HistorySource) -> Self {
        let points = src.series(window.range.resolution(), window.start(), window.end());
        let step = window.bucket_ms();
        let mut bars: Vec<Bar> = (0..window.bar_count() as u64)
            .map(|i| Bar {
                start: Timestamp(window.start().0 + i * step),
                bytes_in: 0,
                bytes_out: 0,
            })
            .collect();
        for p in points {
            let i = ((p.bucket.0.saturating_sub(window.start().0)) / step) as usize;
            if let Some(b) = bars.get_mut(i) {
                b.bytes_in += p.bytes_in;
                b.bytes_out += p.bytes_out;
            }
        }
        Self { window, bars }
    }

    /// An empty chart for `window`, shown while data loads.
    pub fn empty(window: HistoryWindow) -> Self {
        struct Nothing;
        impl HistorySource for Nothing {
            fn series(&self, _: Resolution, _: Timestamp, _: Timestamp) -> Vec<Point> {
                vec![]
            }
            fn top_apps(&self, _: Resolution, _: Timestamp, _: Timestamp, _: usize) -> Vec<Ranked> {
                vec![]
            }
        }
        Self::load(window, &Nothing)
    }

    pub fn bars(&self) -> &[Bar] {
        &self.bars
    }

    /// Largest bar in either direction, at least 1.
    pub fn peak(&self) -> u64 {
        self.bars
            .iter()
            .map(|b| b.bytes_in.max(b.bytes_out))
            .max()
            .unwrap_or(0)
            .max(1)
    }

    pub fn total(&self) -> (u64, u64) {
        self.bars
            .iter()
            .fold((0, 0), |a, b| (a.0 + b.bytes_in, a.1 + b.bytes_out))
    }

    /// Bar under a pointer at `fraction` (0 = left edge, 1 = right edge) of the chart.
    pub fn index_at(&self, fraction: f32) -> Option<usize> {
        if !(0.0..1.0).contains(&fraction) {
            return None;
        }
        Some(((fraction * self.bars.len() as f32) as usize).min(self.bars.len().saturating_sub(1)))
    }

    /// Evenly spaced time labels, as (fraction of the width, text).
    pub fn axis_labels(&self, tz: &TimeZone) -> Vec<(f32, String)> {
        let (every, pattern) = match self.window.range {
            HistoryRange::Day => (6, "%H:%M"),
            HistoryRange::Week => (24, "%a %-d"),
            HistoryRange::Month => (7, "%-d %b"),
            HistoryRange::Year => (31, "%b"),
        };
        let n = self.bars.len();
        (0..n)
            .step_by(every)
            .filter(|i| n - i >= every / 2)
            .map(|i| (i as f32 / n as f32, fmt(self.bars[i].start, tz, pattern)))
            .collect()
    }

    pub fn hover(&self, index: usize, src: &dyn HistorySource, tz: &TimeZone) -> Option<HoverInfo> {
        let bar = self.bars.get(index)?;
        let res = self.window.range.resolution();
        let end = Timestamp(bar.start.0 + res.bucket_ms());
        let label = match res {
            Resolution::Day => fmt(bar.start, tz, "%a %-d %b %Y"),
            _ => format!(
                "{}–{}",
                fmt(bar.start, tz, "%a %-d %b %Y, %H:%M"),
                fmt(end, tz, "%H:%M")
            ),
        };
        Some(HoverInfo {
            label,
            bytes_in: bar.bytes_in,
            bytes_out: bar.bytes_out,
            top_apps: src.top_apps(res, bar.start, end, HOVER_TOP_APPS),
        })
    }
}

//! Live traffic chart series (R-MON-06): bytes/s in and out for the last 5 minutes.

use std::collections::VecDeque;

/// 300 one-second points = 5 minutes.
pub const CHART_POINTS: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RatePoint {
    /// Snapshot time, ms since epoch.
    pub at_ms: u64,
    pub in_per_sec: f64,
    pub out_per_sec: f64,
}

#[derive(Debug, Clone, Default)]
pub struct TrafficSeries {
    points: VecDeque<RatePoint>,
}

impl TrafficSeries {
    /// Adds one snapshot's delta. Oldest points drop off past `CHART_POINTS`.
    pub fn push(&mut self, at_ms: u64, bytes_in: u64, bytes_out: u64, delta_ms: u64) {
        let secs = (delta_ms.max(1)) as f64 / 1000.0;
        self.points.push_back(RatePoint {
            at_ms,
            in_per_sec: bytes_in as f64 / secs,
            out_per_sec: bytes_out as f64 / secs,
        });
        while self.points.len() > CHART_POINTS {
            self.points.pop_front();
        }
    }

    pub fn points(&self) -> impl ExactSizeIterator<Item = &RatePoint> {
        self.points.iter()
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// Largest rate in either direction (for the y axis), at least 1.
    pub fn peak(&self) -> f64 {
        self.points
            .iter()
            .map(|p| p.in_per_sec.max(p.out_per_sec))
            .fold(1.0, f64::max)
    }

    pub fn latest(&self) -> Option<RatePoint> {
        self.points.back().copied()
    }
}

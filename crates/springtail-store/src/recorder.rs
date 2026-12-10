//! Turns cumulative snapshot totals into per-key byte deltas for the history store.

use crate::{Dimension, Sample};
use springtail_core::snapshot::CoreSnapshot;
use std::collections::HashMap;

/// Label for traffic no app could be found for; matches the monitor's wording.
pub const UNKNOWN_APP: &str = "Unknown Process";

/// Remembers the last cumulative total per key. A key missing from a snapshot was
/// evicted by the core, so it is forgotten; when it comes back its whole total is new.
#[derive(Debug, Default)]
pub struct Recorder {
    last: HashMap<(Dimension, String), (u64, u64)>,
}

impl Recorder {
    pub fn ingest(&mut self, snap: &CoreSnapshot) -> Vec<Sample> {
        let mut current: HashMap<(Dimension, String), (u64, u64)> = HashMap::new();
        let mut add = |dim, key: String, i: u64, o: u64| {
            let e = current.entry((dim, key)).or_default();
            e.0 += i;
            e.1 += o;
        };
        for a in &snap.apps {
            let name = a
                .app
                .as_ref()
                .map_or_else(|| UNKNOWN_APP.to_owned(), |a| a.display_name.clone());
            add(
                Dimension::App,
                name,
                a.traffic.bytes_in,
                a.traffic.bytes_out,
            );
        }
        for h in &snap.hosts {
            let name = h.name.clone().unwrap_or_else(|| h.ip.to_string());
            add(
                Dimension::Host,
                name,
                h.traffic.bytes_in,
                h.traffic.bytes_out,
            );
        }
        for c in &snap.countries {
            add(
                Dimension::Country,
                c.country.to_string(),
                c.traffic.bytes_in,
                c.traffic.bytes_out,
            );
        }
        let mut out = Vec::new();
        for ((dim, key), (i, o)) in &current {
            let (pi, po) = self
                .last
                .get(&(*dim, key.clone()))
                .copied()
                .unwrap_or((0, 0));
            // A total that went down was reset; count it from zero.
            let di = if *i >= pi { i - pi } else { *i };
            let dout = if *o >= po { o - po } else { *o };
            if di > 0 || dout > 0 {
                out.push(Sample {
                    at: snap.taken_at,
                    dim: *dim,
                    key: key.clone(),
                    bytes_in: di,
                    bytes_out: dout,
                });
            }
        }
        self.last = current;
        out.sort_by(|a, b| (a.dim as u8, &a.key).cmp(&(b.dim as u8, &b.key)));
        out
    }
}

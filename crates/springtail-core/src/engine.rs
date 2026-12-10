//! Runs a `FlowSource` through accounting and publishes snapshots on a channel (R-CORE-08).

use crate::accounting::Accounting;
use crate::clock::Clock;
use crate::geo::GeoLookup;
use crate::model::{Timestamp, Traffic};
use crate::rdns::ReverseDns;
use crate::snapshot::CoreSnapshot;
use crate::source::{FlowSource, SourcePoll};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;

pub const DEFAULT_INTERVAL_MS: u64 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Continue,
    Finished,
}

pub struct Engine {
    source: Box<dyn FlowSource>,
    accounting: Accounting,
    geo: Arc<dyn GeoLookup>,
    rdns: Option<ReverseDns>,
    clock: Arc<dyn Clock>,
    interval_ms: u64,
    poll_wait: Duration,
    last_publish: Timestamp,
    last_totals: Traffic,
    seq: u64,
    tx: Sender<CoreSnapshot>,
}

impl Engine {
    pub fn new(
        source: Box<dyn FlowSource>,
        geo: Arc<dyn GeoLookup>,
        clock: Arc<dyn Clock>,
        tx: Sender<CoreSnapshot>,
    ) -> Self {
        let now = clock.now();
        Self {
            source,
            accounting: Accounting::default(),
            geo,
            rdns: None,
            clock,
            interval_ms: DEFAULT_INTERVAL_MS,
            poll_wait: Duration::from_millis(100),
            last_publish: now,
            last_totals: Traffic::default(),
            seq: 0,
            tx,
        }
    }

    pub fn with_interval_ms(mut self, ms: u64) -> Self {
        self.interval_ms = ms.max(1);
        self
    }

    pub fn with_reverse_dns(mut self, rdns: ReverseDns) -> Self {
        self.rdns = Some(rdns);
        self
    }

    pub fn accounting(&self) -> &Accounting {
        &self.accounting
    }

    /// One iteration: poll the source, account events, collect rDNS answers, and
    /// publish a snapshot when the interval has passed.
    pub fn step(&mut self) -> Step {
        let polled = self.source.poll(self.poll_wait);
        let finished = match polled {
            SourcePoll::Events(events) => {
                for ev in &events {
                    if let Some(ip) = self.accounting.apply(ev, self.geo.as_ref())
                        && let Some(r) = self.rdns.as_mut()
                    {
                        r.request(ip);
                    }
                }
                false
            }
            SourcePoll::Idle => false,
            SourcePoll::Finished => true,
            SourcePoll::Failed(err) => {
                log::error!("flow source failed: {err}");
                true
            }
        };
        if let Some(r) = self.rdns.as_mut() {
            for (ip, name) in r.drain() {
                self.accounting.set_host_name(ip, name);
            }
        }
        let now = self.clock.now();
        if finished || now.saturating_sub(self.last_publish) >= self.interval_ms {
            self.publish(now, finished);
        }
        if finished {
            Step::Finished
        } else {
            Step::Continue
        }
    }

    /// Runs until the source finishes or the receiver is dropped.
    pub fn run(mut self) {
        while self.step() == Step::Continue {}
    }

    pub fn spawn(self) -> std::io::Result<std::thread::JoinHandle<()>> {
        std::thread::Builder::new()
            .name("springtail-engine".into())
            .spawn(move || self.run())
    }

    fn publish(&mut self, now: Timestamp, finished: bool) {
        let totals = self.accounting.totals();
        let delta = Traffic {
            bytes_in: totals.bytes_in - self.last_totals.bytes_in,
            bytes_out: totals.bytes_out - self.last_totals.bytes_out,
            packets_in: totals.packets_in - self.last_totals.packets_in,
            packets_out: totals.packets_out - self.last_totals.packets_out,
        };
        self.seq += 1;
        let snapshot = CoreSnapshot {
            seq: self.seq,
            taken_at: now,
            totals,
            delta,
            delta_ms: now.saturating_sub(self.last_publish),
            finished,
            connections: self.accounting.connections(),
            hosts: self.accounting.hosts(),
            apps: self.accounting.apps(),
            services: self.accounting.services(),
            countries: self.accounting.countries(),
        };
        self.last_publish = now;
        self.last_totals = totals;
        let _ = self.tx.send(snapshot);
    }
}

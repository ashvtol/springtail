//! Writes history on its own thread, between the capture engine and the UI.

use crate::{HistoryStore, Recorder, Sample};
use springtail_core::model::Timestamp;
use springtail_core::snapshot::CoreSnapshot;
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;

/// Samples are written once this much snapshot time has passed.
pub const FLUSH_EVERY_MS: u64 = 5_000;
/// Old rollup rows are pruned this often.
pub const PRUNE_EVERY_MS: u64 = 60 * 60_000;

/// Turns snapshots into samples and hands them out in 5-second batches.
#[derive(Debug, Default)]
pub struct Batcher {
    recorder: Recorder,
    pending: Vec<Sample>,
    started: Option<Timestamp>,
}

impl Batcher {
    /// Adds a snapshot; returns a batch when one is due.
    pub fn push(&mut self, snap: &CoreSnapshot) -> Option<Vec<Sample>> {
        self.pending.extend(self.recorder.ingest(snap));
        let started = *self.started.get_or_insert(snap.taken_at);
        if snap.taken_at.saturating_sub(started) >= FLUSH_EVERY_MS {
            self.started = None;
            return Some(std::mem::take(&mut self.pending));
        }
        None
    }

    /// Whatever has not been handed out yet.
    pub fn take(&mut self) -> Vec<Sample> {
        self.started = None;
        std::mem::take(&mut self.pending)
    }
}

pub struct HistoryTee {
    /// Every snapshot from the input, unchanged, for the UI.
    pub snapshots: Receiver<CoreSnapshot>,
    pub handle: JoinHandle<()>,
}

/// Starts a thread that records `input` into `store` and passes each snapshot on.
/// History errors are logged and never stop the snapshots (fail open).
pub fn record_history(
    input: Receiver<CoreSnapshot>,
    mut store: HistoryStore,
) -> std::io::Result<HistoryTee> {
    let (tx, snapshots) = mpsc::channel();
    let handle = std::thread::Builder::new()
        .name("springtail-history".into())
        .spawn(move || {
            let mut batcher = Batcher::default();
            let mut last_prune: Option<Timestamp> = None;
            let mut forwarding = true;
            for snap in input {
                if let Some(batch) = batcher.push(&snap) {
                    write(&mut store, &batch);
                }
                if last_prune.is_none_or(|t| snap.taken_at.saturating_sub(t) >= PRUNE_EVERY_MS) {
                    if let Err(e) = store.prune(snap.taken_at) {
                        log::error!("could not prune history: {e}");
                    }
                    last_prune = Some(snap.taken_at);
                }
                // The UI may close its window; keep recording.
                if forwarding && tx.send(snap).is_err() {
                    forwarding = false;
                }
            }
            write(&mut store, &batcher.take());
        })?;
    Ok(HistoryTee { snapshots, handle })
}

fn write(store: &mut HistoryStore, batch: &[Sample]) {
    if let Err(e) = store.record(batch) {
        log::error!("could not write {} history samples: {e}", batch.len());
    }
}

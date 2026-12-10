//! S6-T1: history is written in batches every 5 s, off the UI thread (spec 006 design).

use springtail_core::model::{AppIdentity, Timestamp, Traffic};
use springtail_core::snapshot::{AppTotals, CoreSnapshot};
use springtail_store::{Batcher, Dimension, HistoryStore, Resolution, record_history};
use std::sync::mpsc;

fn snap(at: u64, mail_in: u64) -> CoreSnapshot {
    CoreSnapshot {
        seq: at,
        taken_at: Timestamp(at),
        totals: Traffic::default(),
        delta: Traffic::default(),
        delta_ms: 1000,
        finished: false,
        connections: vec![],
        hosts: vec![],
        apps: vec![AppTotals {
            app: Some(AppIdentity {
                pid: 1,
                path: "/Applications/Mail.app".into(),
                signing_id: None,
                team_id: None,
                display_name: "Mail".into(),
            }),
            traffic: Traffic {
                bytes_in: mail_in,
                bytes_out: 0,
                packets_in: 1,
                packets_out: 0,
            },
        }],
        services: vec![],
        countries: vec![],
    }
}

/// R-HIS-01: samples are held back and written once 5 s of snapshots have passed.
#[test]
fn r_his_01_batcher_flushes_every_five_seconds() {
    let mut b = Batcher::default();
    assert!(
        b.push(&snap(10_000, 100)).is_none(),
        "first snapshot starts the batch"
    );
    for t in 1..5 {
        assert!(
            b.push(&snap(10_000 + t * 1000, 100 + t * 10)).is_none(),
            "at {t}s"
        );
    }
    let batch = b.push(&snap(15_000, 200)).expect("flush at 5 s");
    let total: u64 = batch.iter().map(|s| s.bytes_in).sum();
    assert_eq!(total, 200, "everything since the start");
    assert!(b.push(&snap(16_000, 210)).is_none(), "a new batch starts");
    let rest = b.take();
    assert_eq!(rest.iter().map(|s| s.bytes_in).sum::<u64>(), 10);
    assert!(b.take().is_empty());
}

/// R-HIS-01: the writer thread passes every snapshot on and writes what is left when
/// the capture stops.
#[test]
fn r_his_01_writer_forwards_snapshots_and_flushes_on_stop() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("history.sqlite");
    let store = HistoryStore::open(&path).expect("open");
    let (tx, rx) = mpsc::channel();
    let tee = record_history(rx, store).expect("spawn");
    for (i, t) in [1_000u64, 2_000, 3_000].iter().enumerate() {
        tx.send(snap(*t, 100 * (i as u64 + 1))).expect("send");
    }
    drop(tx);
    let seen: Vec<u64> = tee.snapshots.iter().map(|s| s.taken_at.0).collect();
    assert_eq!(seen, vec![1_000, 2_000, 3_000]);
    tee.handle.join().expect("writer thread");
    let store = HistoryStore::open(&path).expect("reopen");
    let rows = store
        .series(
            Resolution::Minute,
            Dimension::App,
            Some("Mail"),
            Timestamp(0),
            Timestamp(60_000),
        )
        .expect("series");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].bytes_in, 300);
}

//! S6-T1: traffic history in SQLite with minute, hour and day rollups (spec 006).

use proptest::prelude::*;
use springtail_core::model::Timestamp;
use springtail_store::{
    Dimension, HistoryStore, Point, Ranked, Resolution, SCHEMA_VERSION, Sample,
};

const MIN: u64 = 60_000;
const HOUR: u64 = 60 * MIN;
const DAY: u64 = 24 * HOUR;
/// 10 Dec 2026 00:00 UTC.
const T0: u64 = 1_796_860_800_000;

fn s(at: u64, dim: Dimension, key: &str, bytes_in: u64, bytes_out: u64) -> Sample {
    Sample {
        at: Timestamp(at),
        dim,
        key: key.into(),
        bytes_in,
        bytes_out,
    }
}

fn p(bucket: u64, bytes_in: u64, bytes_out: u64) -> Point {
    Point {
        bucket: Timestamp(bucket),
        bytes_in,
        bytes_out,
    }
}

/// R-HIS-01: one write lands in the minute, hour and day rollups.
#[test]
fn r_his_01_samples_roll_up_per_minute_hour_and_day() {
    let mut store = HistoryStore::open_in_memory().expect("open");
    store
        .record(&[
            s(T0 + 10_000, Dimension::App, "Mail", 100, 10),
            s(T0 + 50_000, Dimension::App, "Mail", 100, 10),
            s(T0 + MIN + 5_000, Dimension::App, "Safari", 7, 1),
            s(T0 + HOUR + 30 * MIN, Dimension::App, "Mail", 1, 1),
        ])
        .expect("record");
    let all = |res| {
        store
            .series(
                res,
                Dimension::App,
                None,
                Timestamp(T0),
                Timestamp(T0 + DAY),
            )
            .expect("series")
    };
    assert_eq!(
        all(Resolution::Minute),
        vec![
            p(T0, 200, 20),
            p(T0 + MIN, 7, 1),
            p(T0 + HOUR + 30 * MIN, 1, 1)
        ]
    );
    assert_eq!(
        all(Resolution::Hour),
        vec![p(T0, 207, 21), p(T0 + HOUR, 1, 1)]
    );
    assert_eq!(all(Resolution::Day), vec![p(T0, 208, 22)]);
}

/// R-HIS-01: totals are kept per app, host and country, and can be read for one key.
#[test]
fn r_his_01_series_and_top_per_dimension() {
    let mut store = HistoryStore::open_in_memory().expect("open");
    store
        .record(&[
            s(T0, Dimension::App, "Mail", 100, 0),
            s(T0, Dimension::App, "Slack", 300, 0),
            s(T0, Dimension::Host, "imap.example.com", 100, 0),
            s(T0, Dimension::Country, "US", 400, 0),
            s(T0 + MIN, Dimension::App, "Mail", 50, 5),
        ])
        .expect("record");
    let mail = store
        .series(
            Resolution::Minute,
            Dimension::App,
            Some("Mail"),
            Timestamp(T0),
            Timestamp(T0 + HOUR),
        )
        .expect("series");
    assert_eq!(mail, vec![p(T0, 100, 0), p(T0 + MIN, 50, 5)]);
    let top = store
        .top(
            Resolution::Hour,
            Dimension::App,
            Timestamp(T0),
            Timestamp(T0 + HOUR),
            10,
        )
        .expect("top");
    assert_eq!(
        top,
        vec![
            Ranked {
                key: "Slack".into(),
                bytes_in: 300,
                bytes_out: 0
            },
            Ranked {
                key: "Mail".into(),
                bytes_in: 150,
                bytes_out: 5
            },
        ]
    );
    let hosts = store
        .top(
            Resolution::Day,
            Dimension::Host,
            Timestamp(T0),
            Timestamp(T0 + DAY),
            10,
        )
        .expect("top");
    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0].key, "imap.example.com");
}

/// R-HIS-01: `to` is exclusive and `from` is inclusive, so pages never overlap.
#[test]
fn r_his_01_range_is_half_open() {
    let mut store = HistoryStore::open_in_memory().expect("open");
    store
        .record(&[
            s(T0, Dimension::App, "Mail", 1, 0),
            s(T0 + HOUR, Dimension::App, "Mail", 2, 0),
        ])
        .expect("record");
    let page = store
        .series(
            Resolution::Hour,
            Dimension::App,
            None,
            Timestamp(T0),
            Timestamp(T0 + HOUR),
        )
        .expect("series");
    assert_eq!(page, vec![p(T0, 1, 0)]);
}

/// R-HIS-01: minutes kept 7 days, hours 90 days, days 12 months.
#[test]
fn r_his_01_retention_per_resolution() {
    let mut store = HistoryStore::open_in_memory().expect("open");
    let now = T0 + 400 * DAY;
    let ages = [6 * DAY, 8 * DAY, 89 * DAY, 91 * DAY, 364 * DAY, 366 * DAY];
    let samples: Vec<_> = ages
        .iter()
        .map(|age| s(now - age, Dimension::App, "Mail", 1, 0))
        .collect();
    store.record(&samples).expect("record");
    store.prune(Timestamp(now)).expect("prune");
    let count = |res| {
        store
            .series(res, Dimension::App, None, Timestamp(0), Timestamp(now))
            .expect("series")
            .len()
    };
    assert_eq!(count(Resolution::Minute), 1, "only the 6-day-old minute");
    assert_eq!(count(Resolution::Hour), 3, "6, 8 and 89 days");
    assert_eq!(count(Resolution::Day), 5, "all but 366 days");
    assert_eq!(Resolution::Minute.retention_ms(), 7 * DAY);
    assert_eq!(Resolution::Hour.retention_ms(), 90 * DAY);
    assert_eq!(Resolution::Day.retention_ms(), 365 * DAY);
}

/// R-HIS-01: pruning also drops keys that no rollup uses any more.
#[test]
fn r_his_01_prune_drops_unused_keys() {
    let mut store = HistoryStore::open_in_memory().expect("open");
    store
        .record(&[s(T0, Dimension::Host, "old.example", 1, 0)])
        .expect("record");
    store
        .record(&[s(T0 + 400 * DAY, Dimension::Host, "new.example", 1, 0)])
        .expect("record");
    assert_eq!(store.key_count().expect("count"), 2);
    store.prune(Timestamp(T0 + 400 * DAY)).expect("prune");
    assert_eq!(store.key_count().expect("count"), 1);
}

/// R-HIS-01: a new file gets the current schema; data survives reopening.
#[test]
fn r_his_01_schema_created_and_data_survives_reopen() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("history.sqlite");
    {
        let mut store = HistoryStore::open(&path).expect("open");
        assert_eq!(store.schema_version().expect("version"), SCHEMA_VERSION);
        store
            .record(&[s(T0, Dimension::App, "Mail", 5, 6)])
            .expect("record");
    }
    let store = HistoryStore::open(&path).expect("reopen");
    let rows = store
        .series(
            Resolution::Day,
            Dimension::App,
            None,
            Timestamp(T0),
            Timestamp(T0 + DAY),
        )
        .expect("series");
    assert_eq!(rows, vec![p(T0, 5, 6)]);
}

/// R-HIS-01: a file written by a newer Springtail is refused, never rewritten.
#[test]
fn r_his_01_newer_schema_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("history.sqlite");
    {
        let conn = rusqlite::Connection::open(&path).expect("open");
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .expect("set version");
    }
    let err = HistoryStore::open(&path).err().expect("refused");
    assert!(err.to_string().contains("newer"), "{err}");
}

proptest! {
    /// R-HIS-01: every resolution holds the same total bytes.
    #[test]
    fn r_his_01_rollups_agree_on_totals(
        samples in prop::collection::vec((0u64..3 * DAY, 0u8..3, 0u8..4, 0u64..1_000_000, 0u64..1_000_000), 0..60)
    ) {
        let mut store = HistoryStore::open_in_memory().expect("open");
        let samples: Vec<_> = samples
            .into_iter()
            .map(|(at, dim, key, i, o)| {
                let dim = [Dimension::App, Dimension::Host, Dimension::Country][dim as usize];
                s(T0 + at, dim, &format!("k{key}"), i, o)
            })
            .collect();
        store.record(&samples).expect("record");
        for dim in [Dimension::App, Dimension::Host, Dimension::Country] {
            let want: (u64, u64) = samples
                .iter()
                .filter(|x| x.dim == dim)
                .fold((0, 0), |a, x| (a.0 + x.bytes_in, a.1 + x.bytes_out));
            for res in [Resolution::Minute, Resolution::Hour, Resolution::Day] {
                let got = store
                    .series(res, dim, None, Timestamp(0), Timestamp(u64::MAX / 2))
                    .expect("series")
                    .iter()
                    .fold((0, 0), |a, x| (a.0 + x.bytes_in, a.1 + x.bytes_out));
                prop_assert_eq!(got, want);
            }
        }
    }
}

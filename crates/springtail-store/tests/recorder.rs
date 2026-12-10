//! S6-T1: snapshot totals become history samples (spec 006, R-HIS-01).

use springtail_core::geo::{CountryCode, GeoInfo};
use springtail_core::model::{AppIdentity, Timestamp, Traffic};
use springtail_core::snapshot::{AppTotals, CoreSnapshot, CountryTotals, HostInfo};
use springtail_store::{Dimension, Recorder, Sample};

fn traffic(bytes_in: u64, bytes_out: u64) -> Traffic {
    Traffic {
        bytes_in,
        bytes_out,
        packets_in: 1,
        packets_out: 1,
    }
}

fn app(name: &str, i: u64, o: u64) -> AppTotals {
    AppTotals {
        app: Some(AppIdentity {
            pid: 1,
            path: format!("/Applications/{name}.app").into(),
            signing_id: None,
            team_id: None,
            display_name: name.into(),
        }),
        traffic: traffic(i, o),
    }
}

fn snap(
    at: u64,
    apps: Vec<AppTotals>,
    hosts: Vec<HostInfo>,
    countries: Vec<CountryTotals>,
) -> CoreSnapshot {
    CoreSnapshot {
        seq: at,
        taken_at: Timestamp(at),
        totals: Traffic::default(),
        delta: Traffic::default(),
        delta_ms: 1000,
        finished: false,
        connections: vec![],
        hosts,
        apps,
        services: vec![],
        countries,
    }
}

fn sample(at: u64, dim: Dimension, key: &str, i: u64, o: u64) -> Sample {
    Sample {
        at: Timestamp(at),
        dim,
        key: key.into(),
        bytes_in: i,
        bytes_out: o,
    }
}

/// R-HIS-01: cumulative totals turn into the bytes moved since the last snapshot.
#[test]
fn r_his_01_recorder_emits_deltas() {
    let mut rec = Recorder::default();
    let first = rec.ingest(&snap(1000, vec![app("Mail", 100, 10)], vec![], vec![]));
    assert_eq!(first, vec![sample(1000, Dimension::App, "Mail", 100, 10)]);
    let second = rec.ingest(&snap(
        2000,
        vec![app("Mail", 150, 10), app("Slack", 5, 5)],
        vec![],
        vec![],
    ));
    assert_eq!(
        second,
        vec![
            sample(2000, Dimension::App, "Mail", 50, 0),
            sample(2000, Dimension::App, "Slack", 5, 5),
        ]
    );
    let idle = rec.ingest(&snap(3000, vec![app("Mail", 150, 10)], vec![], vec![]));
    assert!(idle.is_empty(), "nothing moved: {idle:?}");
}

/// R-HIS-01: a total that went down, or a key that left and came back, counts from zero.
#[test]
fn r_his_01_recorder_handles_resets_and_evictions() {
    let mut rec = Recorder::default();
    rec.ingest(&snap(1000, vec![app("Mail", 100, 10)], vec![], vec![]));
    let reset = rec.ingest(&snap(2000, vec![app("Mail", 30, 3)], vec![], vec![]));
    assert_eq!(reset, vec![sample(2000, Dimension::App, "Mail", 30, 3)]);
    rec.ingest(&snap(3000, vec![], vec![], vec![]));
    let back = rec.ingest(&snap(4000, vec![app("Mail", 40, 4)], vec![], vec![]));
    assert_eq!(back, vec![sample(4000, Dimension::App, "Mail", 40, 4)]);
}

/// R-HIS-01: hosts are keyed by name (else IP), countries by code, unknown apps by label.
#[test]
fn r_his_01_recorder_covers_hosts_countries_and_unknown_apps() {
    let host = |ip: &str, name: Option<&str>, i| HostInfo {
        ip: ip.parse().expect("ip"),
        name: name.map(str::to_owned),
        geo: GeoInfo::default(),
        traffic: traffic(i, 0),
        first_seen: Timestamp(0),
        last_seen: Timestamp(0),
    };
    let unknown = AppTotals {
        app: None,
        traffic: traffic(7, 0),
    };
    let us = CountryTotals {
        country: CountryCode::parse("us").expect("code"),
        traffic: traffic(9, 0),
    };
    let out = Recorder::default().ingest(&snap(
        1000,
        vec![unknown],
        vec![
            host("1.1.1.1", Some("one.one.one.one"), 3),
            host("8.8.8.8", None, 4),
        ],
        vec![us],
    ));
    assert_eq!(
        out,
        vec![
            sample(1000, Dimension::App, "Unknown Process", 7, 0),
            sample(1000, Dimension::Host, "8.8.8.8", 4, 0),
            sample(1000, Dimension::Host, "one.one.one.one", 3, 0),
            sample(1000, Dimension::Country, "US", 9, 0),
        ]
    );
}

//! R-HIS-03: a year of typical use stays under 200 MB.
//!
//! Typical use, per this model: each minute 12 apps (of 40), 60 hosts and 12 countries
//! (of 40) move data. Each day draws hosts from 1,500 regulars plus 300 hosts never seen
//! before; each hour uses 400 of them. Older days are written at the coarsest resolution
//! that still fills every rollup the same way (per hour, then per day), and the store is
//! pruned once per simulated day, as the app does. Release builds only: about 2 million
//! samples.

use springtail_core::model::Timestamp;
use springtail_store::{Dimension, HistoryStore, Resolution, Sample};

const MIN: u64 = 60_000;
const HOUR: u64 = 60 * MIN;
const DAY: u64 = 24 * HOUR;
const START: u64 = 1_765_324_800_000; // 10 Dec 2025, a year before the checks below.
const DAYS: u64 = 365;
const BUDGET: u64 = 200 * 1024 * 1024;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    /// `k` distinct values from `pool`.
    fn pick(&mut self, pool: &[u64], k: usize) -> Vec<u64> {
        let mut v = pool.to_vec();
        for i in 0..k.min(v.len()) {
            let j = i + self.below((v.len() - i) as u64) as usize;
            v.swap(i, j);
        }
        v.truncate(k);
        v
    }
}

fn host(id: u64) -> String {
    format!("edge-{id:06}.cdn{}.example.net", id % 17)
}

fn samples_at(
    rng: &mut Rng,
    at: u64,
    apps: &[u64],
    hosts: &[u64],
    countries: &[u64],
    scale: u64,
) -> Vec<Sample> {
    let mut out = Vec::new();
    let mut push = |rng: &mut Rng, dim, key: String| {
        out.push(Sample {
            at: Timestamp(at),
            dim,
            key,
            bytes_in: (1 + rng.below(2_000_000)) * scale,
            bytes_out: (1 + rng.below(200_000)) * scale,
        })
    };
    for a in apps {
        push(rng, Dimension::App, format!("Application {a}"));
    }
    for h in hosts {
        push(rng, Dimension::Host, host(*h));
    }
    for c in countries {
        let code = [b'A' + (*c / 26) as u8, b'A' + (*c % 26) as u8];
        push(
            rng,
            Dimension::Country,
            String::from_utf8_lossy(&code).into_owned(),
        );
    }
    out
}

#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "release only: cargo test --release -p springtail-store --test size"
)]
fn r_his_03_year_of_typical_use_stays_under_200mb() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("history.sqlite");
    let mut store = HistoryStore::open(&path).expect("open");
    let mut rng = Rng(0x5eed_1234_abcd_ef01);
    let all_apps: Vec<u64> = (0..40).collect();
    let all_countries: Vec<u64> = (0..40).collect();
    let mut written = 0usize;
    for day in 0..DAYS {
        let day_start = START + day * DAY;
        let mut day_hosts: Vec<u64> = (0..1500).collect();
        day_hosts.extend((0..300).map(|i| 10_000 + day * 300 + i));
        let age = DAYS - day;
        if age > 90 {
            // Only the day rollup survives: one write per key per day.
            let s = samples_at(
                &mut rng,
                day_start,
                &rng_clone_pick(&all_apps, 35, day),
                &day_hosts,
                &all_countries[..35],
                1440,
            );
            written += s.len();
            store.record(&s).expect("record");
        } else {
            for hour in 0..24 {
                let hour_start = day_start + hour * HOUR;
                let hour_hosts = rng.pick(&day_hosts, 400);
                let hour_apps = rng.pick(&all_apps, 25);
                let hour_countries = rng.pick(&all_countries, 25);
                if age > 7 {
                    let s = samples_at(
                        &mut rng,
                        hour_start,
                        &hour_apps,
                        &hour_hosts,
                        &hour_countries,
                        60,
                    );
                    written += s.len();
                    store.record(&s).expect("record");
                } else {
                    for minute in 0..60 {
                        let apps = rng.pick(&hour_apps, 12);
                        let hosts = rng.pick(&hour_hosts, 60);
                        let countries = rng.pick(&hour_countries, 12);
                        let s = samples_at(
                            &mut rng,
                            hour_start + minute * MIN,
                            &apps,
                            &hosts,
                            &countries,
                            1,
                        );
                        written += s.len();
                        store.record(&s).expect("record");
                    }
                }
            }
        }
        store.prune(Timestamp(day_start + DAY)).expect("prune");
    }
    let rows = |res| {
        store
            .series(
                res,
                Dimension::Host,
                None,
                Timestamp(0),
                Timestamp(u64::MAX / 2),
            )
            .expect("series")
            .len()
    };
    assert_eq!(
        rows(Resolution::Minute) as u64,
        7 * 24 * 60,
        "a full week of minutes"
    );
    assert_eq!(rows(Resolution::Hour) as u64, 90 * 24, "90 days of hours");
    assert_eq!(rows(Resolution::Day) as u64, DAYS, "a year of days");
    let used = store.size_bytes().expect("size");
    drop(store);
    let on_disk: u64 = std::fs::read_dir(dir.path())
        .expect("dir")
        .map(|e| e.expect("entry").metadata().expect("meta").len())
        .sum();
    eprintln!(
        "R-HIS-03: {written} samples, {:.1} MB used, {:.1} MB on disk (budget 200 MB)",
        used as f64 / 1e6,
        on_disk as f64 / 1e6
    );
    assert!(on_disk < BUDGET, "history is {on_disk} bytes on disk");
}

/// Apps active on an old day: the same 35 of 40 each day, rotated by the day.
fn rng_clone_pick(all: &[u64], k: usize, day: u64) -> Vec<u64> {
    (0..k as u64)
        .map(|i| all[((i + day) % all.len() as u64) as usize])
        .collect()
}

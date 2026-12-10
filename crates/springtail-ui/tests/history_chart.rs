//! S6-T2: the traffic history chart pages through day, week, month and year (R-HIS-02).

use jiff::tz::TimeZone;
use springtail_core::model::Timestamp;
use springtail_store::{Dimension, HistoryStore, Sample};
use springtail_ui::monitor::history::{HistoryChart, HistoryRange, HistoryWindow};
use std::sync::Mutex;

const MIN: u64 = 60_000;
const HOUR: u64 = 60 * MIN;
const DAY: u64 = 24 * HOUR;
/// 10 Dec 2026 00:00 UTC.
const T0: u64 = 1_796_860_800_000;
/// 10 Dec 2026 14:25 UTC.
const NOW: u64 = T0 + 14 * HOUR + 25 * MIN;

fn store(samples: &[(u64, &str, u64, u64)]) -> Mutex<HistoryStore> {
    let mut s = HistoryStore::open_in_memory().expect("open");
    let rows: Vec<Sample> = samples
        .iter()
        .map(|(at, app, i, o)| Sample {
            at: Timestamp(*at),
            dim: Dimension::App,
            key: (*app).into(),
            bytes_in: *i,
            bytes_out: *o,
        })
        .collect();
    s.record(&rows).expect("record");
    Mutex::new(s)
}

/// R-HIS-02: each range shows a fixed number of bars ending with the current one.
#[test]
fn r_his_02_ranges_have_fixed_bars_ending_now() {
    for (range, bars, bucket) in [
        (HistoryRange::Day, 24, HOUR),
        (HistoryRange::Week, 7 * 24, HOUR),
        (HistoryRange::Month, 30, DAY),
        (HistoryRange::Year, 365, DAY),
    ] {
        let w = HistoryWindow::latest(range, Timestamp(NOW));
        assert_eq!(w.bucket_ms(), bucket, "{range:?}");
        assert_eq!(w.bar_count(), bars, "{range:?}");
        assert!(
            w.start().0 <= NOW && NOW < w.end().0,
            "{range:?} contains now"
        );
        assert_eq!(w.end().0 % bucket, 0, "{range:?} ends on a bucket edge");
    }
}

/// R-HIS-02: paging moves by one whole range; it can't pass now or the data kept.
#[test]
fn r_his_02_paging_back_and_forward() {
    let now = Timestamp(NOW);
    let latest = HistoryWindow::latest(HistoryRange::Day, now);
    assert!(latest.next(now).is_none(), "nothing after now");
    let earlier = latest.previous(now).expect("yesterday");
    assert_eq!(earlier.end().0, latest.start().0);
    assert_eq!(earlier.next(now), Some(latest));
    // Hours are kept 90 days, so day pages stop there.
    let mut w = latest;
    let mut pages = 0;
    while let Some(p) = w.previous(now) {
        w = p;
        pages += 1;
    }
    assert_eq!(pages, 89, "90 day pages in all");
    // Days are kept a year.
    let year = HistoryWindow::latest(HistoryRange::Year, now);
    assert!(year.previous(now).is_none(), "one year is all there is");
    let month = HistoryWindow::latest(HistoryRange::Month, now);
    let mut w = month;
    let mut pages = 0;
    while let Some(p) = w.previous(now) {
        w = p;
        pages += 1;
    }
    assert_eq!(pages, 12, "13 month pages cover the year");
}

/// R-HIS-02: missing buckets are drawn as zero; values add up across apps.
#[test]
fn r_his_02_chart_fills_gaps_and_sums_apps() {
    let src = store(&[
        (T0 + 2 * HOUR + 5 * MIN, "Mail", 100, 10),
        (T0 + 2 * HOUR + 40 * MIN, "Slack", 50, 5),
        (T0 + 9 * HOUR, "Mail", 7, 0),
    ]);
    let w = HistoryWindow::latest(HistoryRange::Day, Timestamp(NOW));
    let chart = HistoryChart::load(w, &src);
    assert_eq!(chart.bars().len(), 24);
    let at = |t: u64| {
        chart
            .bars()
            .iter()
            .find(|b| b.start.0 == t)
            .map(|b| (b.bytes_in, b.bytes_out))
    };
    assert_eq!(at(T0 + 2 * HOUR), Some((150, 15)));
    assert_eq!(at(T0 + 9 * HOUR), Some((7, 0)));
    assert_eq!(at(T0 + 3 * HOUR), Some((0, 0)));
    assert_eq!(chart.peak(), 150);
    assert_eq!(chart.total(), (157, 15));
}

/// R-HIS-02: hovering a bar shows its time, values and the top apps in it.
#[test]
fn r_his_02_hover_shows_values_and_top_apps() {
    let src = store(&[
        (T0 + 2 * HOUR, "Mail", 100, 10),
        (T0 + 2 * HOUR, "Slack", 300, 5),
        (T0 + 2 * HOUR, "Music", 1, 0),
        (T0 + 2 * HOUR, "Notes", 2, 0),
        (T0 + 3 * HOUR, "Safari", 999, 0),
    ]);
    let w = HistoryWindow::latest(HistoryRange::Day, Timestamp(NOW));
    let chart = HistoryChart::load(w, &src);
    let ix = chart
        .bars()
        .iter()
        .position(|b| b.start.0 == T0 + 2 * HOUR)
        .expect("bar");
    let hover = chart.hover(ix, &src, &TimeZone::UTC).expect("hover");
    assert_eq!(hover.label, "Thu 10 Dec 2026, 02:00–03:00");
    assert_eq!((hover.bytes_in, hover.bytes_out), (403, 15));
    let names: Vec<_> = hover.top_apps.iter().map(|a| a.key.as_str()).collect();
    assert_eq!(
        names,
        ["Slack", "Mail", "Notes"],
        "top three, biggest first"
    );
    assert!(chart.hover(999, &src, &TimeZone::UTC).is_none());
}

/// R-HIS-02: a pointer position maps to the bar under it.
#[test]
fn r_his_02_pointer_maps_to_bar() {
    let w = HistoryWindow::latest(HistoryRange::Day, Timestamp(NOW));
    let chart = HistoryChart::load(w, &store(&[]));
    assert_eq!(chart.index_at(0.0), Some(0));
    assert_eq!(chart.index_at(0.999), Some(23));
    assert_eq!(chart.index_at(0.5), Some(12));
    assert_eq!(chart.index_at(1.0), None);
    assert_eq!(chart.index_at(-0.1), None);
}

/// R-HIS-02: the title names the range shown, in local time.
#[test]
fn r_his_02_titles() {
    let now = Timestamp(NOW);
    let utc = TimeZone::UTC;
    let day = HistoryWindow::latest(HistoryRange::Day, now);
    assert_eq!(day.title(now, &utc), "Last 24 hours");
    assert_eq!(
        day.previous(now).expect("page").title(now, &utc),
        "Tue 8 Dec 2026, 15:00 – Wed 9 Dec 2026, 15:00"
    );
    assert_eq!(
        HistoryWindow::latest(HistoryRange::Week, now).title(now, &utc),
        "Last 7 days"
    );
    assert_eq!(
        HistoryWindow::latest(HistoryRange::Month, now).title(now, &utc),
        "Last 30 days"
    );
    assert_eq!(
        HistoryWindow::latest(HistoryRange::Year, now).title(now, &utc),
        "Last 12 months"
    );
    assert_eq!(
        HistoryWindow::latest(HistoryRange::Month, now)
            .previous(now)
            .expect("page")
            .title(now, &utc),
        "12 Oct 2026 – 10 Nov 2026"
    );
}

/// R-HIS-02: switching range jumps to that range's latest page.
#[test]
fn r_his_02_switching_range_shows_latest() {
    let now = Timestamp(NOW);
    let old = HistoryWindow::latest(HistoryRange::Day, now)
        .previous(now)
        .expect("page");
    let w = old.with_range(HistoryRange::Week, now);
    assert_eq!(w, HistoryWindow::latest(HistoryRange::Week, now));
}

/// R-HIS-02: the time axis gets a handful of evenly spaced labels suited to the range.
#[test]
fn r_his_02_axis_labels() {
    let now = Timestamp(NOW);
    let utc = TimeZone::UTC;
    let chart = |r| HistoryChart::empty(HistoryWindow::latest(r, now));
    let day = chart(HistoryRange::Day).axis_labels(&utc);
    let texts: Vec<_> = day.iter().map(|(_, s)| s.as_str()).collect();
    assert_eq!(texts, ["15:00", "21:00", "03:00", "09:00"]);
    assert_eq!(day[0].0, 0.0);
    assert_eq!(day[1].0, 0.25);
    let week = chart(HistoryRange::Week).axis_labels(&utc);
    assert_eq!(week.len(), 7);
    assert_eq!(week[0].1, "Thu 3");
    assert_eq!(chart(HistoryRange::Month).axis_labels(&utc).len(), 4);
    let year = chart(HistoryRange::Year).axis_labels(&utc);
    assert_eq!(year.len(), 12);
    assert!(year.iter().all(|(f, _)| (0.0..1.0).contains(f)));
}

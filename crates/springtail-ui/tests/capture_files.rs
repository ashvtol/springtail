use springtail_ui::capture::export_recording;

/// R-MON-10: exporting copies the live recording to the chosen file.
#[test]
fn r_mon_10_export_copies_recording() {
    let dir = std::env::temp_dir().join(format!("springtail-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let src = dir.join("current.pcap");
    let dest = dir.join("saved.pcap");
    std::fs::write(&src, b"\xd4\xc3\xb2\xa1pcap-bytes").expect("write source");
    export_recording(&src, &dest).expect("export");
    assert_eq!(
        std::fs::read(&dest).expect("dest"),
        std::fs::read(&src).expect("src")
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// R-MON-10: with nothing recorded, export says so instead of failing silently.
#[test]
fn r_mon_10_export_without_recording_explains() {
    let missing = std::env::temp_dir().join("springtail-no-such-capture.pcap");
    let err = export_recording(&missing, &std::env::temp_dir().join("x.pcap"))
        .expect_err("missing recording");
    assert!(err.contains("No live capture"), "{err}");
}

/// R-HIS-01: live snapshots pass through to the window and land in the history file.
#[test]
fn r_his_01_live_feed_is_recorded_to_history() {
    use springtail_store::{Dimension, HistoryStore, Resolution};
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("nested/history.sqlite");
    let (tx, rx) = std::sync::mpsc::channel();
    let out = springtail_ui::capture::with_history(rx, &path);
    let snap = springtail_ui::monitor::fixtures::small();
    tx.send(snap.clone()).expect("send");
    drop(tx);
    assert_eq!(out.iter().count(), 1, "snapshot reached the window");
    // The writer finishes once its output side has drained and the input is closed.
    let mut rows = vec![];
    for _ in 0..100 {
        if let Ok(store) = HistoryStore::open(&path) {
            rows = store
                .series(
                    Resolution::Day,
                    Dimension::App,
                    None,
                    springtail_core::model::Timestamp(0),
                    springtail_core::model::Timestamp(u64::MAX / 2),
                )
                .expect("series");
            if !rows.is_empty() {
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let want: u64 = snap.apps.iter().map(|a| a.traffic.bytes_in).sum();
    assert_eq!(rows.iter().map(|r| r.bytes_in).sum::<u64>(), want);
}

/// R-HIS-01: if the history file can't be opened, the window still gets its snapshots.
#[test]
fn r_his_01_history_failure_keeps_feed() {
    let dir = tempfile::tempdir().expect("tempdir");
    let blocker = dir.path().join("file");
    std::fs::write(&blocker, "not a folder").expect("write");
    let (tx, rx) = std::sync::mpsc::channel();
    let out = springtail_ui::capture::with_history(rx, &blocker.join("history.sqlite"));
    tx.send(springtail_ui::monitor::fixtures::small())
        .expect("send");
    drop(tx);
    assert_eq!(out.iter().count(), 1);
}

/// R-HIS-02: demo mode gets a year of made-up history in its own file, seeded once.
#[test]
fn r_his_02_demo_history_is_seeded_once() {
    use springtail_core::model::Timestamp;
    use springtail_store::{Dimension, HistoryStore, Resolution};
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("demo-history.sqlite");
    let now = Timestamp(1_796_860_800_000);
    springtail_ui::capture::seed_demo_history(&path, now).expect("seed");
    let total = |path: &std::path::Path| {
        let store = HistoryStore::open(path).expect("open");
        let days = store
            .series(Resolution::Day, Dimension::App, None, Timestamp(0), now)
            .expect("series");
        let hours = store
            .series(Resolution::Hour, Dimension::App, None, Timestamp(0), now)
            .expect("series");
        (
            days.len(),
            hours.len(),
            days.iter().map(|d| d.bytes_in).sum::<u64>(),
        )
    };
    let (days, hours, bytes) = total(&path);
    assert!(days >= 364, "a year of days: {days}");
    assert!(hours >= 89 * 24, "90 days of hours: {hours}");
    springtail_ui::capture::seed_demo_history(&path, now).expect("seed again");
    assert_eq!(total(&path).2, bytes, "second seed adds nothing");
    assert_ne!(
        springtail_ui::capture::demo_history_path(),
        springtail_ui::capture::history_path(),
        "demo never writes the real history"
    );
}

/// R-SRC-01: in the demo this Mac opens every connection, so `incoming` stays meaningful.
#[test]
fn r_src_01_demo_connections_are_opened_locally() {
    use springtail_core::model::Direction;
    use springtail_core::source::SourcePoll;
    let mut source = springtail_ui::capture::demo_source();
    let mut first = std::collections::HashMap::new();
    for _ in 0..40 {
        if let SourcePoll::Events(events) = source.poll(std::time::Duration::ZERO) {
            for ev in events {
                first.entry(ev.key).or_insert(ev.direction);
            }
        }
    }
    assert!(first.len() > 5, "demo made {} connections", first.len());
    assert!(
        first.values().all(|d| *d == Direction::Outgoing),
        "{first:?}"
    );
}

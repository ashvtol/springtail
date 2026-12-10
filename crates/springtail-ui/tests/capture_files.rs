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

//! R-CORE-10: replaying a pcap gives the same totals as Sniffnet v1.6.0.
//! Golden files are produced by `cargo xtask gen-pcap` (see xtask/src/pcap_fixtures.rs).

use springtail_core::clock::FakeClock;
use springtail_core::engine::Engine;
use springtail_core::geo::NoGeo;
use springtail_core::model::Endpoint;
use springtail_core::snapshot::CoreSnapshot;
use springtail_core::source::{PacketClassifier, PcapFileSource};
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/pcap")
}

fn replay(name: &str) -> CoreSnapshot {
    let local: Vec<IpAddr> = vec![
        "192.168.1.10".parse().expect("v4"),
        "fd00::10".parse().expect("v6"),
    ];
    let src = PcapFileSource::open(
        &fixtures().join(format!("{name}.pcap")),
        PacketClassifier::new(local),
    )
    .expect("open pcap");
    let (tx, rx) = mpsc::channel();
    Engine::new(
        Box::new(src),
        Arc::new(NoGeo),
        Arc::new(FakeClock::at(0)),
        tx,
    )
    .run();
    rx.try_iter().last().expect("final snapshot")
}

fn port(p: Option<u16>) -> String {
    p.map_or("-".into(), |p| p.to_string())
}

fn pair(proto: &str, a: Endpoint, b: Endpoint) -> String {
    format!(
        "{proto} {} {} {} {}",
        a.ip,
        port(a.port),
        b.ip,
        port(b.port)
    )
}

fn check(name: &str) {
    let golden: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(fixtures().join(format!("{name}.golden.json"))).expect("golden"),
    )
    .expect("json");
    let snap = replay(name);
    assert!(snap.finished);
    assert_eq!(
        snap.totals.packets(),
        golden["packets"].as_u64().expect("packets"),
        "{name}: packets"
    );
    assert_eq!(
        snap.totals.bytes(),
        golden["bytes"].as_u64().expect("bytes"),
        "{name}: bytes"
    );

    let mut ours: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for c in &snap.connections {
        let proto = c.key.protocol.to_string();
        if c.traffic.packets_out > 0 {
            ours.insert(
                pair(&proto, c.key.local, c.key.remote),
                (c.traffic.bytes_out, c.traffic.packets_out),
            );
        }
        if c.traffic.packets_in > 0 {
            ours.insert(
                pair(&proto, c.key.remote, c.key.local),
                (c.traffic.bytes_in, c.traffic.packets_in),
            );
        }
    }
    let theirs: BTreeMap<String, (u64, u64)> = golden["pairs"]
        .as_array()
        .expect("pairs")
        .iter()
        .map(|p| {
            (
                p["pair"].as_str().expect("pair").to_owned(),
                (
                    p["bytes"].as_u64().expect("b"),
                    p["packets"].as_u64().expect("p"),
                ),
            )
        })
        .collect();
    assert_eq!(
        ours, theirs,
        "{name}: per address-port pair totals differ from Sniffnet's"
    );
}

#[test]
fn r_core_10_golden_pcap_web_session() {
    check("web_session");
}

#[test]
fn r_core_10_golden_pcap_mixed_protocols() {
    check("mixed");
}

#[test]
fn r_core_10_golden_pcap_many_hosts() {
    check("many_hosts");
}

/// R-MON-10: a capture recorded while monitoring can be exported and imported again
/// with identical totals.
#[test]
fn r_mon_10_pcap_roundtrip() {
    let local: Vec<IpAddr> = vec![
        "192.168.1.10".parse().expect("v4"),
        "fd00::10".parse().expect("v6"),
    ];
    let out = std::env::temp_dir().join(format!("springtail-export-{}.pcap", std::process::id()));
    let src = PcapFileSource::open(
        &fixtures().join("mixed.pcap"),
        PacketClassifier::new(local.clone()),
    )
    .expect("open")
    .with_recording(&out)
    .expect("record");
    let (tx, rx) = mpsc::channel();
    Engine::new(
        Box::new(src),
        Arc::new(NoGeo),
        Arc::new(FakeClock::at(0)),
        tx,
    )
    .run();
    let first = rx.try_iter().last().expect("snapshot");

    let again = PcapFileSource::open(&out, PacketClassifier::new(local)).expect("reimport");
    let (tx, rx) = mpsc::channel();
    Engine::new(
        Box::new(again),
        Arc::new(NoGeo),
        Arc::new(FakeClock::at(0)),
        tx,
    )
    .run();
    let second = rx.try_iter().last().expect("snapshot");
    let _ = std::fs::remove_file(&out);

    assert_eq!(first.totals, second.totals);
    assert_eq!(first.connections, second.connections);
}

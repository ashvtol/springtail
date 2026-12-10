use rstest::rstest;
use springtail_core::Protocol;
use springtail_core::accounting::Accounting;
use springtail_core::clock::{Clock, FakeClock};
use springtail_core::engine::{Engine, Step};
use springtail_core::geo::{CountryCode, GeoInfo, GeoLookup, NoGeo};
use springtail_core::model::{
    AppIdentity, Direction, Endpoint, FlowEvent, FlowKey, Timestamp, Traffic,
};
use springtail_core::rdns::{DnsResolver, ReverseDns};
use springtail_core::service::Service;
use springtail_core::source::{FakeFlowSource, FlowSource, SourcePoll};
use std::net::IpAddr;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

fn ip(s: &str) -> IpAddr {
    s.parse().expect("ip")
}

fn app(name: &str) -> AppIdentity {
    AppIdentity {
        pid: 100,
        path: format!("/Applications/{name}.app/Contents/MacOS/{name}").into(),
        signing_id: Some(format!("com.example.{}", name.to_lowercase())),
        team_id: Some("ABCDE12345".into()),
        display_name: name.into(),
    }
}

fn key(remote: &str, rport: u16) -> FlowKey {
    FlowKey {
        protocol: Protocol::Tcp,
        local: Endpoint {
            ip: ip("192.168.1.10"),
            port: Some(50000 + rport % 1000),
        },
        remote: Endpoint {
            ip: ip(remote),
            port: Some(rport),
        },
    }
}

fn ev(at: u64, k: FlowKey, dir: Direction, bytes: u64, app_name: Option<&str>) -> FlowEvent {
    FlowEvent {
        at: Timestamp(at),
        key: k,
        direction: dir,
        bytes,
        packets: 1,
        app: app_name.map(app),
    }
}

/// Geo stub: 8.8.x → US, 1.1.x → AU, anything else unknown.
struct StubGeo;
impl GeoLookup for StubGeo {
    fn lookup(&self, ip: IpAddr) -> GeoInfo {
        let s = ip.to_string();
        let country = if s.starts_with("8.8.") {
            CountryCode::parse("US")
        } else if s.starts_with("1.1.") {
            CountryCode::parse("AU")
        } else {
            None
        };
        GeoInfo {
            country,
            ..GeoInfo::default()
        }
    }
}

fn t(bin: u64, bout: u64, pin: u64, pout: u64) -> Traffic {
    Traffic {
        bytes_in: bin,
        bytes_out: bout,
        packets_in: pin,
        packets_out: pout,
    }
}

/// R-CORE-02: a fake source replays scripted batches, then finishes.
#[test]
fn r_core_02_fake_flow_source_replays_batches() {
    let e = ev(0, key("8.8.8.8", 443), Direction::Outgoing, 10, None);
    let mut src = FakeFlowSource::new([vec![e.clone()]]);
    src.push_idle();
    assert_eq!(src.poll(Duration::ZERO), SourcePoll::Events(vec![e]));
    assert_eq!(src.poll(Duration::ZERO), SourcePoll::Idle);
    assert_eq!(src.poll(Duration::ZERO), SourcePoll::Finished);
}

fn scripted() -> Vec<FlowEvent> {
    vec![
        ev(
            1,
            key("8.8.8.8", 443),
            Direction::Outgoing,
            100,
            Some("Safari"),
        ),
        ev(
            2,
            key("8.8.8.8", 443),
            Direction::Incoming,
            1000,
            Some("Safari"),
        ),
        ev(
            3,
            key("8.8.4.4", 53),
            Direction::Outgoing,
            60,
            Some("Safari"),
        ),
        ev(
            4,
            key("1.1.1.1", 443),
            Direction::Outgoing,
            200,
            Some("Mail"),
        ),
        ev(5, key("1.1.1.1", 443), Direction::Incoming, 2000, None),
        ev(6, key("10.0.0.5", 22), Direction::Incoming, 50, None),
    ]
}

fn accounted() -> Accounting {
    let mut acc = Accounting::default();
    for e in scripted() {
        acc.apply(&e, &StubGeo);
    }
    acc
}

/// R-CORE-03: totals per connection, host, app, service and country (rstest table).
#[rstest]
#[case::grand_total("total", t(3050, 360, 3, 3))]
#[case::connection_https("conn 8.8.8.8:443", t(1000, 100, 1, 1))]
#[case::host_google("host 8.8.8.8", t(1000, 100, 1, 1))]
#[case::host_cloudflare("host 1.1.1.1", t(2000, 200, 1, 1))]
#[case::app_safari("app Safari", t(1000, 160, 1, 2))]
// The Mail connection's second event has no app; the connection keeps Mail.
#[case::app_mail("app Mail", t(2000, 200, 1, 1))]
#[case::app_unknown("app none", t(50, 0, 1, 0))]
#[case::service_https("service https", t(3000, 300, 2, 2))]
#[case::service_dns("service domain", t(0, 60, 0, 1))]
#[case::country_us("country US", t(1000, 160, 1, 2))]
#[case::country_au("country AU", t(2000, 200, 1, 1))]
fn r_core_03_accounting_totals(#[case] what: &str, #[case] want: Traffic) {
    let acc = accounted();
    let got = match what {
        "total" => Some(acc.totals()),
        "conn 8.8.8.8:443" => acc.connection_traffic(&key("8.8.8.8", 443)),
        w if w.starts_with("host ") => acc.host_traffic(&ip(&w[5..])),
        "app none" => acc.app_traffic(None),
        w if w.starts_with("app ") => acc.app_traffic(Some(&app(&w[4..]).key())),
        "service https" => acc.service_traffic(Service::Name("https")),
        "service domain" => acc.service_traffic(Service::Name("domain")),
        w if w.starts_with("country ") => {
            acc.country_traffic(CountryCode::parse(&w[8..]).expect("cc"))
        }
        _ => unreachable!(),
    };
    assert_eq!(got, Some(want), "{what}");
}

/// R-CORE-03: hosts with no country are counted everywhere except per-country totals.
#[test]
fn r_core_03_accounting_unknown_country_skipped() {
    let acc = accounted();
    let sum: u64 = acc.countries().iter().map(|c| c.traffic.bytes()).sum();
    assert_eq!(sum, acc.totals().bytes() - 50);
}

/// Resolver that never answers.
struct HangingResolver(std::sync::Mutex<mpsc::Receiver<()>>);
impl DnsResolver for HangingResolver {
    fn reverse(&self, _ip: IpAddr) -> Option<String> {
        let _ = self.0.lock().map(|rx| rx.recv());
        None
    }
}

struct InstantResolver;
impl DnsResolver for InstantResolver {
    fn reverse(&self, ip: IpAddr) -> Option<String> {
        (ip == "8.8.8.8".parse::<IpAddr>().ok()?).then(|| "dns.google".to_owned())
    }
}

/// R-CORE-05: a resolver that never answers does not hold up accounting or snapshots.
#[test]
fn r_core_05_rdns_does_not_block() {
    let (_never_tx, never_rx) = mpsc::channel();
    let rdns = ReverseDns::new(
        Arc::new(HangingResolver(std::sync::Mutex::new(never_rx))),
        1,
    );
    let (tx, rx) = mpsc::channel();
    let clock = FakeClock::at(0);
    let src = FakeFlowSource::new([scripted()]);
    let mut engine = Engine::new(
        Box::new(src),
        Arc::new(StubGeo),
        Arc::new(clock.clone()),
        tx,
    )
    .with_reverse_dns(rdns);
    let started = Instant::now();
    clock.advance(1000);
    assert_eq!(engine.step(), Step::Continue);
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "step waited on DNS"
    );
    let snap = rx
        .try_recv()
        .expect("snapshot published while DNS is pending");
    assert_eq!(snap.totals.bytes(), 3410);
    assert!(snap.hosts.iter().all(|h| h.name.is_none()));
}

/// R-CORE-05: answers that arrive later are attached to the host.
#[test]
fn r_core_05_rdns_answer_attached_to_host() {
    let rdns = ReverseDns::new(Arc::new(InstantResolver), 2);
    let (tx, rx) = mpsc::channel();
    let clock = FakeClock::at(0);
    let mut src = FakeFlowSource::new([scripted()]);
    for _ in 0..50 {
        src.push_idle();
    }
    let mut engine = Engine::new(Box::new(src), Arc::new(NoGeo), Arc::new(clock.clone()), tx)
        .with_reverse_dns(rdns);
    let deadline = Instant::now() + Duration::from_secs(5);
    while engine.accounting().host_name(&ip("8.8.8.8")).is_none() && Instant::now() < deadline {
        engine.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        engine.accounting().host_name(&ip("8.8.8.8")),
        Some("dns.google")
    );
    drop(rx);
}

/// R-CORE-08: snapshots are published once per interval (fake clock), with deltas.
#[test]
fn r_core_08_snapshot_interval() {
    let (tx, rx) = mpsc::channel();
    let clock = FakeClock::at(10_000);
    let mut src = FakeFlowSource::default();
    let events = scripted();
    src.push(events[..2].to_vec());
    src.push(events[2..].to_vec());
    src.push_idle();
    let mut engine = Engine::new(Box::new(src), Arc::new(NoGeo), Arc::new(clock.clone()), tx);

    clock.advance(400);
    engine.step();
    assert!(rx.try_recv().is_err(), "no snapshot before 1 s");

    clock.advance(600);
    engine.step();
    let first = rx.try_recv().expect("snapshot at 1 s");
    assert_eq!(
        (first.seq, first.taken_at, first.delta_ms),
        (1, Timestamp(11_000), 1000)
    );
    assert_eq!(first.totals.bytes(), 3410);
    assert!(rx.try_recv().is_err(), "exactly one snapshot per interval");

    clock.advance(1000);
    engine.step();
    let second = rx.try_recv().expect("snapshot at 2 s");
    assert_eq!(second.seq, 2);
    assert_eq!(
        second.delta,
        Traffic::default(),
        "nothing new in the second interval"
    );

    assert_eq!(engine.step(), Step::Finished);
    assert!(rx.try_recv().expect("final snapshot").finished);
    assert!(clock.now() >= Timestamp(12_000));
}

/// R-CORE-08: the default interval is 1 s.
#[test]
fn r_core_08_snapshot_default_interval_is_one_second() {
    assert_eq!(springtail_core::engine::DEFAULT_INTERVAL_MS, 1000);
}

/// R-CORE-09: AppIdentity is plain data; its serialized form is pinned.
#[test]
fn r_core_09_app_identity_is_plain_data() {
    insta::assert_json_snapshot!(app("Safari"), @r#"
    {
      "pid": 100,
      "path": "/Applications/Safari.app/Contents/MacOS/Safari",
      "signing_id": "com.example.safari",
      "team_id": "ABCDE12345",
      "display_name": "Safari"
    }
    "#);
}

/// R-SRC-01 (`incoming`): a connection remembers which side sent its first packet.
#[test]
fn r_src_01_connection_records_who_opened_it() {
    let mut acc = Accounting::default();
    let out = key("8.8.8.8", 443);
    let inc = key("1.1.1.1", 22);
    acc.apply(&ev(1, out, Direction::Outgoing, 10, None), &NoGeo);
    acc.apply(&ev(2, out, Direction::Incoming, 10, None), &NoGeo);
    acc.apply(&ev(3, inc, Direction::Incoming, 10, None), &NoGeo);
    acc.apply(&ev(4, inc, Direction::Outgoing, 10, None), &NoGeo);
    // Packets can arrive out of order: the earliest one decides.
    let late = key("1.1.1.2", 8080);
    acc.apply(&ev(9, late, Direction::Outgoing, 10, None), &NoGeo);
    acc.apply(&ev(8, late, Direction::Incoming, 10, None), &NoGeo);
    let opened: Vec<_> = acc
        .connections()
        .into_iter()
        .map(|c| (c.key.remote.port, c.opened_by))
        .collect();
    assert!(
        opened.contains(&(Some(443), Direction::Outgoing)),
        "{opened:?}"
    );
    assert!(
        opened.contains(&(Some(22), Direction::Incoming)),
        "{opened:?}"
    );
    assert!(
        opened.contains(&(Some(8080), Direction::Incoming)),
        "{opened:?}"
    );
}

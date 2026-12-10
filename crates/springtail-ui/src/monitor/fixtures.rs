//! Sample snapshots for tests, benches and the demo source.
#![doc(hidden)]

use springtail_core::Protocol;
use springtail_core::geo::{Asn, CountryCode, GeoInfo};
use springtail_core::model::{AppIdentity, Direction, Endpoint, FlowKey, Timestamp, Traffic};
use springtail_core::service::Service;
use springtail_core::snapshot::{ConnectionInfo, CoreSnapshot};

pub fn app(name: &str) -> AppIdentity {
    AppIdentity {
        pid: 400 + name.len() as u32,
        path: format!("/Applications/{name}.app/Contents/MacOS/{name}").into(),
        signing_id: Some(format!("com.example.{}", name.to_lowercase())),
        team_id: Some("ABCDE12345".into()),
        display_name: name.into(),
    }
}

/// One connection. `remote` is an IPv4 string; `name` its rDNS name.
pub fn conn(
    app_name: Option<&str>,
    name: Option<&str>,
    remote: &str,
    port: u16,
    country: Option<&str>,
    bytes: (u64, u64),
) -> ConnectionInfo {
    let ip = remote.parse().expect("ip");
    let service = Service::for_connection(Protocol::Tcp, Some(50000), Some(port));
    ConnectionInfo {
        key: FlowKey {
            protocol: Protocol::Tcp,
            local: Endpoint {
                ip: "192.168.1.10".parse().expect("ip"),
                port: Some(50000 + (port % 997)),
            },
            remote: Endpoint {
                ip,
                port: Some(port),
            },
        },
        app: app_name.map(app),
        service,
        traffic: Traffic {
            bytes_in: bytes.0,
            bytes_out: bytes.1,
            packets_in: 1,
            packets_out: 1,
        },
        first_seen: Timestamp(1_765_340_000_000),
        last_seen: Timestamp(1_765_340_060_000),
        opened_by: Direction::Outgoing,
        remote_name: name.map(str::to_owned),
        geo: GeoInfo {
            country: country.and_then(CountryCode::parse),
            asn: Some(Asn {
                number: 15169,
                name: "Example AS".into(),
            }),
            city: None,
            coordinates: None,
        },
    }
}

pub fn snapshot(seq: u64, connections: Vec<ConnectionInfo>) -> CoreSnapshot {
    let mut totals = Traffic::default();
    for c in &connections {
        totals.bytes_in += c.traffic.bytes_in;
        totals.bytes_out += c.traffic.bytes_out;
    }
    CoreSnapshot {
        seq,
        taken_at: Timestamp(1_765_340_000_000 + seq * 1000),
        totals,
        delta: totals,
        delta_ms: 1000,
        finished: false,
        connections,
        hosts: vec![],
        apps: vec![],
        services: vec![],
        countries: vec![],
    }
}

/// Safari → github (2 hosts) and apple, Mail → icloud (IE), plus one unknown-process connection.
pub fn small() -> CoreSnapshot {
    snapshot(
        1,
        vec![
            conn(
                Some("Safari"),
                Some("api.github.com"),
                "140.82.112.6",
                443,
                Some("US"),
                (5000, 800),
            ),
            conn(
                Some("Safari"),
                Some("github.com"),
                "140.82.112.3",
                443,
                Some("US"),
                (12000, 1500),
            ),
            conn(
                Some("Safari"),
                Some("www.apple.com"),
                "17.253.144.10",
                443,
                Some("US"),
                (900, 300),
            ),
            conn(
                Some("Mail"),
                Some("imap.mail.me.com"),
                "17.42.251.41",
                993,
                Some("IE"),
                (4000, 200),
            ),
            conn(None, None, "203.0.113.7", 22, None, (64, 320)),
        ],
    )
}

/// `n` connections spread over 50 apps, 400 domains and 20 countries.
pub fn large(n: usize) -> CoreSnapshot {
    const CC: [&str; 20] = [
        "US", "DE", "FR", "GB", "IE", "NL", "JP", "AU", "CA", "BR", "IN", "SG", "SE", "CH", "IT",
        "ES", "PL", "KR", "MX", "ZA",
    ];
    let apps: Vec<String> = (0..50).map(|i| format!("App{i:02}")).collect();
    let conns = (0..n)
        .map(|i| {
            let host = format!("h{}.d{}.example.com", i % 7, i % 400);
            let ip = format!("10.{}.{}.{}", (i >> 16) & 255, (i >> 8) & 255, i & 255);
            conn(
                Some(&apps[i % 50]),
                Some(&host),
                &ip,
                [443, 80, 5223, 993][i % 4],
                Some(CC[i % 20]),
                (i as u64 * 13, i as u64 * 7),
            )
        })
        .collect();
    snapshot(1, conns)
}

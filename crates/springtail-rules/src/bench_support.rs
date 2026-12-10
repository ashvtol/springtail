//! A large, deterministic workload for the R-RULES-08 latency budget (test and bench).

use crate::engine::{Blocklist, Engine};
use crate::model::*;
use springtail_core::blocklist::{DomainBlocklist, IpBlocklist};
use springtail_core::clock::SystemClock;
use std::fmt::Write;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;

pub const RULES: usize = 10_000;
pub const BLOCKLIST_ENTRIES: usize = 1_000_000;
const APPS: usize = 500;

fn app(n: usize) -> String {
    format!("/Applications/App{n}.app/Contents/MacOS/App{n}")
}

fn v4(n: usize) -> IpAddr {
    let n = n as u32;
    IpAddr::V4(Ipv4Addr::new(
        20 + (n >> 16 & 0x3f) as u8,
        (n >> 8) as u8,
        n as u8,
        1,
    ))
}

/// 10,000 rules over 500 apps, mixing every remote kind.
pub fn large_ruleset() -> Ruleset {
    let rules = (0..RULES)
        .map(|i| {
            let process = if i % 7 == 0 {
                Process::Signed {
                    signing_id: format!("com.example.app{}", i % APPS),
                    team_id: None,
                }
            } else {
                Process::Path(app(i % APPS))
            };
            let (remote, ports) = match i % 5 {
                0 => (
                    Remote::Domain(format!("d{i}.example{}.com", i % 50)),
                    Ports::Any,
                ),
                1 => (Remote::Host(format!("h{i}.site.net")), Ports::Single(443)),
                2 => (Remote::Ip(v4(i)), Ports::Any),
                3 => (
                    Remote::Cidr(ipnet::IpNet::new(v4(i), 24).expect("prefix").trunc()),
                    Ports::Range(1, 1024),
                ),
                _ => (Remote::Any, Ports::Single(5_000 + (i % 1_000) as u16)),
            };
            Rule {
                id: RuleId(i as u64 + 1),
                action: if i % 3 == 0 {
                    Action::Deny
                } else {
                    Action::Allow
                },
                process,
                direction: Direction::Out,
                remote,
                ports,
                protocol: Protocol::Any,
                enabled: true,
                lifetime: Lifetime::Forever,
                note: None,
            }
        })
        .collect();
    Ruleset {
        rules,
        ..Ruleset::default()
    }
}

/// 900,000 domains and 100,000 IPs.
pub fn large_blocklist() -> Blocklist {
    let domains_n = BLOCKLIST_ENTRIES * 9 / 10;
    let mut domains = String::with_capacity(domains_n * 24);
    for i in 0..domains_n {
        let _ = writeln!(domains, "blk{i}.ads{}.net", i % 1_000);
    }
    let mut ips = String::with_capacity((BLOCKLIST_ENTRIES - domains_n) * 16);
    for i in 0..BLOCKLIST_ENTRIES - domains_n {
        let n = i as u32;
        let _ = writeln!(
            ips,
            "100.{}.{}.{}",
            (n >> 16) as u8,
            (n >> 8) as u8,
            n as u8
        );
    }
    Blocklist {
        name: "large".into(),
        ips: IpBlocklist::parse(&ips).0,
        domains: DomainBlocklist::parse(&domains).0,
    }
}

/// A mix of flows that hit rules, hit the blocklist, or match nothing.
pub fn flows(n: usize) -> Vec<Flow> {
    (0..n)
        .map(|k| {
            let case = k % 6;
            // Rule `i` has kind `i % 5`; pick one of the kind this case targets.
            let i = (k * 7_919) % (RULES / 5) * 5 + case.min(4);
            let (host, ip, port) = match case {
                0 => (
                    Some(format!("x.d{i}.example{}.com", i % 50)),
                    v4(i + 1),
                    443,
                ),
                1 => (Some(format!("h{i}.site.net")), v4(i + 1), 443),
                2 => (None, v4(i), 80),
                3 => (Some(format!("blk{k}.ads{}.net", k % 1_000)), v4(i + 3), 443),
                4 => (
                    None,
                    IpAddr::V4(Ipv4Addr::new(100, 0, (k >> 8) as u8, k as u8)),
                    443,
                ),
                // Any-remote rules only cover ports 5000-5999.
                _ => (Some(format!("nothing{k}.org")), v4(i + 2), 4_999),
            };
            Flow {
                app: AppIdentity {
                    path: app(i % APPS),
                    signing_id: Some(format!("com.example.app{}", i % APPS)),
                    team_id: None,
                    signature_valid: true,
                },
                direction: Direction::Out,
                remote_ip: ip,
                remote_host: host,
                port,
                protocol: Protocol::Tcp,
            }
        })
        .collect()
}

/// An engine loaded with [`large_ruleset`] and [`large_blocklist`], plus 2,000 flows.
pub fn large_engine() -> (Engine, Vec<Flow>) {
    let engine = Engine::new(large_ruleset(), Mode::Alert, Arc::new(SystemClock));
    engine.set_blocklists(vec![large_blocklist()]);
    (engine, flows(2_000))
}

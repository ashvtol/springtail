//! Shared test helpers: proptest generators and small builders.
#![allow(dead_code)]

use proptest::prelude::*;
use springtail_rules::model::*;
use std::collections::BTreeMap;

pub fn arb_action() -> impl Strategy<Value = Action> {
    prop_oneof![Just(Action::Allow), Just(Action::Deny)]
}

pub fn arb_process() -> impl Strategy<Value = Process> {
    prop_oneof![
        Just(Process::Any),
        "[a-c]".prop_map(|s| Process::Path(format!("/bin/{s}"))),
        ("[a-c]", proptest::option::of("[XY]")).prop_map(|(s, t)| Process::Signed {
            signing_id: format!("com.{s}"),
            team_id: t,
        }),
        Just(Process::Group("g".into())),
    ]
}

pub fn arb_remote() -> impl Strategy<Value = Remote> {
    prop_oneof![
        Just(Remote::Any),
        Just(Remote::LocalNetwork),
        "[ab]".prop_map(|s| Remote::Host(format!("{s}.example.com"))),
        prop_oneof![
            Just("example.com"),
            Just("a.example.com"),
            Just("other.org")
        ]
        .prop_map(|s| Remote::Domain(s.into())),
        (0u8..4).prop_map(|n| Remote::Ip(format!("10.0.0.{n}").parse().expect("ip"))),
        (8u8..=32).prop_map(|len| Remote::Cidr(
            format!("10.0.0.0/{len}")
                .parse::<ipnet::IpNet>()
                .expect("net")
                .trunc()
        )),
    ]
}

pub fn arb_ports() -> impl Strategy<Value = Ports> {
    prop_oneof![
        Just(Ports::Any),
        prop_oneof![Just(80u16), Just(443)].prop_map(Ports::Single),
        Just(Ports::Range(1, 1024)),
    ]
}

pub fn arb_rule(id: u64) -> impl Strategy<Value = Rule> {
    (
        arb_action(),
        arb_process(),
        prop_oneof![
            Just(Direction::Out),
            Just(Direction::In),
            Just(Direction::Both)
        ],
        arb_remote(),
        arb_ports(),
        prop_oneof![
            Just(Protocol::Any),
            Just(Protocol::Tcp),
            Just(Protocol::Udp),
            Just(Protocol::Icmp)
        ],
        any::<bool>(),
        proptest::option::of("[a-z]{0,4}"),
    )
        .prop_map(
            move |(action, process, direction, remote, ports, protocol, enabled, note)| Rule {
                id: RuleId(id),
                action,
                process,
                direction,
                remote,
                ports,
                protocol,
                enabled,
                lifetime: Lifetime::Forever,
                note,
            },
        )
}

pub fn arb_rules(max: usize) -> impl Strategy<Value = Vec<Rule>> {
    proptest::collection::vec(any::<u8>(), 0..max).prop_flat_map(|seeds| {
        seeds
            .iter()
            .enumerate()
            .map(|(i, _)| arb_rule(i as u64 + 1))
            .collect::<Vec<_>>()
    })
}

pub fn arb_ruleset() -> impl Strategy<Value = Ruleset> {
    arb_rules(12).prop_map(|rules| {
        let mut groups = BTreeMap::new();
        groups.insert("g".to_owned(), vec![Process::Path("/bin/a".into())]);
        Ruleset { rules, groups }
    })
}

pub fn arb_flow() -> impl Strategy<Value = Flow> {
    (
        prop_oneof![Just("a"), Just("b"), Just("z")],
        any::<bool>(),
        prop_oneof![Just(Direction::Out), Just(Direction::In)],
        0u8..4,
        prop_oneof![
            Just(None),
            Just(Some("a.example.com")),
            Just(Some("b.example.com")),
            Just(Some("x.other.org"))
        ],
        prop_oneof![Just(80u16), Just(443), Just(5000)],
        prop_oneof![Just(Protocol::Tcp), Just(Protocol::Udp)],
    )
        .prop_map(|(app, signed, direction, ip, host, port, protocol)| Flow {
            app: AppIdentity {
                path: format!("/bin/{app}"),
                signing_id: signed.then(|| format!("com.{app}")),
                team_id: signed.then(|| "X".to_owned()),
                signature_valid: signed,
            },
            direction,
            remote_ip: format!("10.0.0.{ip}").parse().expect("ip"),
            remote_host: host.map(str::to_owned),
            port,
            protocol,
        })
}

/// A flow from an unsigned `/bin/<app>` to `host`/`ip`:`port` over TCP, outgoing.
pub fn flow(app: &str, host: Option<&str>, ip: &str, port: u16) -> Flow {
    Flow {
        app: AppIdentity {
            path: format!("/bin/{app}"),
            signing_id: None,
            team_id: None,
            signature_valid: false,
        },
        direction: Direction::Out,
        remote_ip: ip.parse().expect("ip"),
        remote_host: host.map(str::to_owned),
        port,
        protocol: Protocol::Tcp,
    }
}

/// An enabled, forever, outgoing, any-protocol rule.
pub fn rule(id: u64, action: Action, process: Process, remote: Remote, ports: Ports) -> Rule {
    Rule {
        id: RuleId(id),
        action,
        process,
        direction: Direction::Out,
        remote,
        ports,
        protocol: Protocol::Any,
        enabled: true,
        lifetime: Lifetime::Forever,
        note: None,
    }
}

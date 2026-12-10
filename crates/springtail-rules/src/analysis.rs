//! Rule-list housekeeping: redundant and unused rules (R-RULES-10).

use crate::engine::RuleStats;
use crate::matcher::{in_domain, is_local_network, normalize_host, precedence};
use crate::model::*;
use ipnet::IpNet;
use std::collections::{BTreeMap, HashMap};

/// Rules count as unused after this long without a hit.
pub const UNUSED_AFTER_MS: u64 = 90 * 86_400_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Redundancy {
    pub rule: RuleId,
    pub covered_by: RuleId,
}

/// Rules that can be deleted without changing any verdict: each is fully covered by another
/// enabled rule with the same action, and no opposite-action rule ranked between the two
/// could take over its flows. Of two identical rules, the one with the higher ID is reported.
/// The check is conservative: when unsure whether rules overlap, it reports nothing.
pub fn redundant(set: &Ruleset) -> Vec<Redundancy> {
    let enabled: Vec<&Rule> = set.rules.iter().filter(|r| r.enabled).collect();
    let mut sorted = enabled.clone();
    sorted.sort_by_key(|r| r.id);
    let mut out = Vec::new();
    for a in &sorted {
        let cover = sorted.iter().find(|b| {
            b.id != a.id
                && b.action == a.action
                && covers(b, a, &set.groups)
                && (!covers(a, b, &set.groups) || b.id < a.id)
                && !enabled.iter().any(|c| {
                    c.action != a.action
                        && precedence(c) > precedence(b)
                        && precedence(c) < precedence(a)
                        && may_overlap(c, a)
                })
        });
        if let Some(b) = cover {
            out.push(Redundancy {
                rule: a.id,
                covered_by: b.id,
            });
        }
    }
    out
}

/// Rules with no hit and no creation in the last 90 days. Rules without stats are skipped,
/// since there's nothing to judge them by.
pub fn unused(set: &Ruleset, stats: &HashMap<RuleId, RuleStats>, now: Timestamp) -> Vec<RuleId> {
    let mut ids: Vec<RuleId> = set
        .rules
        .iter()
        .filter_map(|r| {
            let s = stats.get(&r.id)?;
            let last = s.last_hit.unwrap_or(s.since).max(s.since);
            (now.saturating_sub(last) > UNUSED_AFTER_MS).then_some(r.id)
        })
        .collect();
    ids.sort();
    ids
}

/// True when every flow that `a` matches is also matched by `b` (for as long as `a` lives).
pub fn covers(b: &Rule, a: &Rule, groups: &BTreeMap<String, Vec<Process>>) -> bool {
    covers_process(&b.process, &a.process, groups)
        && (b.direction == Direction::Both || b.direction == a.direction)
        && covers_remote(&b.remote, &a.remote)
        && covers_ports(b.ports, a.ports)
        && (b.protocol == Protocol::Any || b.protocol == a.protocol)
        && (b.lifetime == Lifetime::Forever || b.lifetime == a.lifetime)
}

fn covers_process(b: &Process, a: &Process, groups: &BTreeMap<String, Vec<Process>>) -> bool {
    match (b, a) {
        (Process::Any, _) => true,
        _ if b == a => true,
        (
            Process::Signed {
                signing_id: sb,
                team_id: None,
            },
            Process::Signed { signing_id: sa, .. },
        ) => sb == sa,
        (Process::Group(g), _) => groups.get(g).is_some_and(|m| m.contains(a)),
        _ => false,
    }
}

fn covers_remote(b: &Remote, a: &Remote) -> bool {
    match (b, a) {
        (Remote::Any, _) => true,
        (Remote::Host(x), Remote::Host(y)) => normalize_host(x) == normalize_host(y),
        (Remote::Domain(d), Remote::Host(h) | Remote::Domain(h)) => {
            in_domain(&normalize_host(h), &normalize_host(d))
        }
        (Remote::Ip(x), Remote::Ip(y)) => x == y,
        (Remote::Cidr(net), Remote::Ip(ip)) => net.contains(ip),
        (Remote::Cidr(x), Remote::Cidr(y)) => x.contains(y),
        (Remote::LocalNetwork, Remote::LocalNetwork) => true,
        (Remote::LocalNetwork, Remote::Ip(ip)) => is_local_network(ip),
        _ => false,
    }
}

fn covers_ports(b: Ports, a: Ports) -> bool {
    let (lo, hi) = match b {
        Ports::Any => return true,
        Ports::Single(p) => (p, p),
        Ports::Range(x, y) => (x.min(y), x.max(y)),
    };
    match a {
        Ports::Any => false,
        Ports::Single(p) => (lo..=hi).contains(&p),
        Ports::Range(x, y) => lo <= x.min(y) && x.max(y) <= hi,
    }
}

/// False only when no flow can match both rules.
pub fn may_overlap(c: &Rule, a: &Rule) -> bool {
    let process = match (&c.process, &a.process) {
        (Process::Path(x), Process::Path(y)) => x == y,
        (Process::Signed { signing_id: x, .. }, Process::Signed { signing_id: y, .. }) => x == y,
        _ => true,
    };
    let direction = c.direction == Direction::Both
        || a.direction == Direction::Both
        || c.direction == a.direction;
    let protocol =
        c.protocol == Protocol::Any || a.protocol == Protocol::Any || c.protocol == a.protocol;
    process
        && direction
        && protocol
        && ports_overlap(c.ports, a.ports)
        && remotes_overlap(&c.remote, &a.remote)
}

fn port_bounds(p: Ports) -> (u16, u16) {
    match p {
        Ports::Any => (0, u16::MAX),
        Ports::Single(x) => (x, x),
        Ports::Range(x, y) => (x.min(y), x.max(y)),
    }
}

fn ports_overlap(x: Ports, y: Ports) -> bool {
    let (a, b) = port_bounds(x);
    let (c, d) = port_bounds(y);
    a <= d && c <= b
}

fn as_net(r: &Remote) -> Option<IpNet> {
    match r {
        Remote::Ip(ip) => Some(IpNet::from(*ip)),
        Remote::Cidr(net) => Some(*net),
        _ => None,
    }
}

fn remotes_overlap(x: &Remote, y: &Remote) -> bool {
    let named = |r: &Remote| match r {
        Remote::Host(h) | Remote::Domain(h) => Some(normalize_host(h)),
        _ => None,
    };
    if let (Some(a), Some(b)) = (named(x), named(y)) {
        return match (x, y) {
            (Remote::Host(_), Remote::Host(_)) => a == b,
            (Remote::Domain(_), Remote::Host(_)) => in_domain(&b, &a),
            (Remote::Host(_), Remote::Domain(_)) => in_domain(&a, &b),
            _ => in_domain(&a, &b) || in_domain(&b, &a),
        };
    }
    if let (Some(a), Some(b)) = (as_net(x), as_net(y)) {
        return a.contains(&b) || b.contains(&a);
    }
    // Any, local network, or a name against an address: a host name can resolve to any address.
    true
}

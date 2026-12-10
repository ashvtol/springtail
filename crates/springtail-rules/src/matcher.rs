//! The reference matcher: a straight scan over every rule (R-RULES-02..06).
//!
//! It is the test oracle for the compiled index (S3-T4), so it favours being obviously
//! correct over being fast.

use crate::model::*;
use std::collections::{BTreeMap, HashSet};
use std::net::IpAddr;

/// Everything besides the rules and the flow that a verdict depends on.
#[derive(Debug, Clone, Copy)]
pub struct EvalContext<'a> {
    pub mode: Mode,
    pub now: Timestamp,
    /// "Until app quits" rules whose app has quit.
    pub dead: Option<&'a HashSet<RuleId>>,
}

impl EvalContext<'static> {
    pub fn new(mode: Mode, now: Timestamp) -> Self {
        Self {
            mode,
            now,
            dead: None,
        }
    }
}

impl<'a> EvalContext<'a> {
    pub fn with_dead<'b>(self, dead: &'b HashSet<RuleId>) -> EvalContext<'b> {
        EvalContext {
            mode: self.mode,
            now: self.now,
            dead: Some(dead),
        }
    }

    pub fn default_verdict(&self) -> Verdict {
        Verdict {
            outcome: match self.mode {
                Mode::Alert => Outcome::Ask,
                Mode::SilentAllow => Outcome::Allow,
                Mode::SilentDeny => Outcome::Deny,
            },
            decided_by: DecidedBy::Default,
        }
    }
}

/// How specific a rule is (R-RULES-03). Compared field by field, most significant first:
/// process, then remote, then port, then protocol, then direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Specificity {
    process: u8,
    remote: u8,
    /// Prefix length for CIDRs, label count for domains.
    remote_detail: u8,
    port: u8,
    /// Narrower ranges are more specific.
    port_detail: u32,
    protocol: u8,
    direction: u8,
}

pub fn specificity(rule: &Rule) -> Specificity {
    let process = match rule.process {
        Process::Any => 0,
        Process::Group(_) => 1,
        Process::Path(_) | Process::Signed { .. } => 2,
    };
    let (remote, remote_detail) = match &rule.remote {
        Remote::Any => (0, 0),
        Remote::LocalNetwork => (1, 0),
        Remote::Cidr(net) => (2, net.prefix_len()),
        Remote::Domain(d) => (3, normalize_host(d).split('.').count().min(255) as u8),
        Remote::Host(_) | Remote::Ip(_) => (4, 0),
    };
    let (port, port_detail) = match rule.ports {
        Ports::Any => (0, 0),
        Ports::Range(a, b) => (1, 65_536 - (u32::from(b.max(a)) - u32::from(a.min(b)) + 1)),
        Ports::Single(_) => (2, 0),
    };
    Specificity {
        process,
        remote,
        remote_detail,
        port,
        port_detail,
        protocol: u8::from(rule.protocol != Protocol::Any),
        direction: u8::from(rule.direction != Direction::Both),
    }
}

/// Ordering key for choosing among matching rules: most specific, then deny over allow,
/// then the lowest rule ID (so the result never depends on rule order).
pub fn precedence(rule: &Rule) -> (Specificity, bool, std::cmp::Reverse<RuleId>) {
    (
        specificity(rule),
        rule.action == Action::Deny,
        std::cmp::Reverse(rule.id),
    )
}

/// Host names compare case-insensitively and without a trailing dot.
pub fn normalize_host(h: &str) -> String {
    h.trim_end_matches('.').to_ascii_lowercase()
}

/// True when `host` (already normalised) is `domain` or one of its subdomains (R-RULES-05).
pub fn in_domain(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

pub fn is_local_network(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_multicast()
                || v4.is_broadcast()
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_local_network(&IpAddr::V4(v4));
            }
            v6.is_loopback()
                || v6.is_multicast()
                || v6.is_unique_local()
                || v6.is_unicast_link_local()
        }
    }
}

/// Whether `process` names `app`. Groups are expanded one level (groups don't nest).
pub fn process_matches(
    process: &Process,
    app: &AppIdentity,
    groups: &BTreeMap<String, Vec<Process>>,
) -> bool {
    match process {
        Process::Any => true,
        Process::Path(p) => app.path == *p,
        Process::Signed {
            signing_id,
            team_id,
        } => {
            app.signature_valid
                && app.signing_id.as_deref() == Some(signing_id.as_str())
                && team_id
                    .as_deref()
                    .is_none_or(|t| app.team_id.as_deref() == Some(t))
        }
        Process::Group(name) => groups.get(name).is_some_and(|members| {
            members
                .iter()
                .any(|m| !matches!(m, Process::Group(_)) && process_matches(m, app, groups))
        }),
    }
}

pub fn remote_matches(remote: &Remote, flow: &Flow) -> bool {
    match remote {
        Remote::Any => true,
        Remote::LocalNetwork => is_local_network(&flow.remote_ip),
        Remote::Ip(ip) => *ip == flow.remote_ip,
        Remote::Cidr(net) => net.contains(&flow.remote_ip),
        Remote::Host(h) => flow
            .remote_host
            .as_deref()
            .is_some_and(|fh| normalize_host(fh) == normalize_host(h)),
        Remote::Domain(d) => flow
            .remote_host
            .as_deref()
            .is_some_and(|fh| in_domain(&normalize_host(fh), &normalize_host(d))),
    }
}

/// Port, protocol and direction checks. ICMP has no ports, so only any-port rules match it.
pub fn shape_matches(rule: &Rule, flow: &Flow) -> bool {
    let ports = match rule.ports {
        Ports::Any => true,
        _ if flow.protocol == Protocol::Icmp => false,
        Ports::Single(p) => p == flow.port,
        Ports::Range(a, b) => (a.min(b)..=a.max(b)).contains(&flow.port),
    };
    ports
        && (rule.protocol == Protocol::Any || rule.protocol == flow.protocol)
        && (rule.direction == Direction::Both || rule.direction == flow.direction)
}

/// Whether the rule is enabled and has not expired (R-RULES-06).
pub fn alive(rule: &Rule, ctx: &EvalContext<'_>) -> bool {
    rule.enabled
        && match rule.lifetime {
            Lifetime::Forever => true,
            Lifetime::Until(t) => ctx.now <= t,
            Lifetime::UntilAppQuits => ctx.dead.is_none_or(|d| !d.contains(&rule.id)),
        }
}

pub fn rule_matches(
    rule: &Rule,
    flow: &Flow,
    groups: &BTreeMap<String, Vec<Process>>,
    ctx: &EvalContext<'_>,
) -> bool {
    alive(rule, ctx)
        && shape_matches(rule, flow)
        && remote_matches(&rule.remote, flow)
        && process_matches(&rule.process, &flow.app, groups)
}

/// The best matching rule, if any.
pub fn best_rule<'r>(set: &'r Ruleset, ctx: &EvalContext<'_>, flow: &Flow) -> Option<&'r Rule> {
    set.rules
        .iter()
        .filter(|r| rule_matches(r, flow, &set.groups, ctx))
        .max_by_key(|r| precedence(r))
}

/// Decides a flow against user rules only (R-RULES-02/03/04).
pub fn evaluate(set: &Ruleset, ctx: &EvalContext<'_>, flow: &Flow) -> Verdict {
    match best_rule(set, ctx, flow) {
        Some(r) => Verdict {
            outcome: r.action.into(),
            decided_by: DecidedBy::Rule(r.id),
        },
        None => ctx.default_verdict(),
    }
}

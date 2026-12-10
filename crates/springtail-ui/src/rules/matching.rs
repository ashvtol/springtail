//! Which rules match a connection the monitor shows (R-RUI-05).

use springtail_core::model::Direction as CoreDirection;
use springtail_core::snapshot::ConnectionInfo;
use springtail_rules::library::Library;
use springtail_rules::matcher::{EvalContext, best_rule, rule_matches};
use springtail_rules::model::{
    Action, AppIdentity, Direction, Flow, Lifetime, Protocol, RuleId, Timestamp,
};

/// A rule that matches the connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchingRule {
    pub id: RuleId,
    pub action: Action,
    /// "*.github.com · 443", plus "any app" when the rule isn't for one app.
    pub summary: String,
    /// Enabled, in a group that's on in the active profile, and not expired.
    pub active: bool,
    /// The rule the engine would pick for this connection.
    pub decides: bool,
}

/// The connection as the rule engine sees a flow.
pub fn flow_for(c: &ConnectionInfo) -> Flow {
    use springtail_core::Protocol as P;
    let protocol = match c.key.protocol {
        P::Tcp => Protocol::Tcp,
        P::Udp => Protocol::Udp,
        P::Icmpv4 | P::Icmpv6 => Protocol::Icmp,
        _ => Protocol::Any,
    };
    Flow {
        app: match &c.app {
            Some(a) => AppIdentity {
                path: a.path.to_string_lossy().into_owned(),
                signing_id: a.signing_id.clone(),
                team_id: a.team_id.clone(),
                // The monitor only reports a signing ID it could check.
                signature_valid: a.signing_id.is_some(),
            },
            None => AppIdentity {
                path: String::new(),
                signing_id: None,
                team_id: None,
                signature_valid: false,
            },
        },
        direction: match c.opened_by {
            CoreDirection::Outgoing => Direction::Out,
            CoreDirection::Incoming => Direction::In,
        },
        remote_ip: c.key.remote.ip,
        remote_host: c.remote_name.clone(),
        port: c.key.remote.port.unwrap_or(0),
        protocol,
    }
}

/// Every rule in the library that would match `flow` if it were on, in library order.
pub fn matching_rules(lib: &Library, flow: &Flow, now: Timestamp) -> Vec<MatchingRule> {
    let (set, mode) = lib.effective();
    let ctx = EvalContext::new(mode, now);
    let decider = best_rule(&set, &ctx, flow).map(|r| r.id);
    lib.rules()
        .filter_map(|(g, r)| {
            // Test the rule as if it were on, so switched-off rules still show.
            let mut on = r.clone();
            on.enabled = true;
            on.lifetime = Lifetime::Forever;
            if !rule_matches(&on, flow, lib.app_groups(), &ctx) {
                return None;
            }
            let active = lib.group_enabled(g.id)
                && set
                    .rules
                    .iter()
                    .any(|e| e.id == r.id && rule_matches(e, flow, &set.groups, &ctx));
            Some(MatchingRule {
                id: r.id,
                action: r.action,
                summary: summary(r),
                active,
                decides: decider == Some(r.id),
            })
        })
        .collect()
}

fn summary(r: &springtail_rules::model::Rule) -> String {
    use super::view_model::{port_text, remote_text};
    use springtail_rules::model::Process;
    let target = format!("{} · {}", remote_text(&r.remote), port_text(r.ports));
    match r.process {
        Process::Any => format!("{target} · any app"),
        _ => target,
    }
}

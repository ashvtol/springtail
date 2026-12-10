//! A short text form for rules and flows, used by tests and `springtail rules test`.
//!
//! Rule: `<id> <allow|deny> [app=any|/path|signed:ID[@TEAM]|group:NAME]
//!        [remote=any|local|host:H|domain:D|ip:IP|cidr:NET] [port=any|N|A-B]
//!        [proto=any|tcp|udp|icmp] [dir=out|in|both] [until=quit|MS] [disabled]`
//!
//! Flow: `path=/bin/x [signed=ID[@TEAM]] [invalid] ip=IP [host=H] [port=N]
//!        [proto=tcp|udp|icmp] [dir=out|in]`

use crate::model::*;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("{0}")]
pub struct TextError(String);

fn err<T>(msg: impl Into<String>) -> Result<T, TextError> {
    Err(TextError(msg.into()))
}

fn parse_num<T: std::str::FromStr>(what: &str, s: &str) -> Result<T, TextError> {
    s.parse()
        .map_err(|_| TextError(format!("bad {what}: {s:?}")))
}

fn parse_signed(s: &str) -> (String, Option<String>) {
    match s.split_once('@') {
        Some((id, team)) => (id.to_owned(), Some(team.to_owned())),
        None => (s.to_owned(), None),
    }
}

fn parse_protocol(s: &str) -> Result<Protocol, TextError> {
    Ok(match s {
        "any" => Protocol::Any,
        "tcp" => Protocol::Tcp,
        "udp" => Protocol::Udp,
        "icmp" => Protocol::Icmp,
        _ => return err(format!("bad proto: {s:?}")),
    })
}

fn parse_direction(s: &str) -> Result<Direction, TextError> {
    Ok(match s {
        "out" => Direction::Out,
        "in" => Direction::In,
        "both" => Direction::Both,
        _ => return err(format!("bad dir: {s:?}")),
    })
}

pub fn parse_process(s: &str) -> Result<Process, TextError> {
    Ok(if s == "any" {
        Process::Any
    } else if s.starts_with('/') {
        Process::Path(s.to_owned())
    } else if let Some(rest) = s.strip_prefix("signed:") {
        let (signing_id, team_id) = parse_signed(rest);
        Process::Signed {
            signing_id,
            team_id,
        }
    } else if let Some(name) = s.strip_prefix("group:") {
        Process::Group(name.to_owned())
    } else {
        return err(format!("bad app: {s:?}"));
    })
}

pub fn parse_remote(s: &str) -> Result<Remote, TextError> {
    Ok(match s.split_once(':') {
        _ if s == "any" => Remote::Any,
        _ if s == "local" => Remote::LocalNetwork,
        Some(("host", h)) => Remote::Host(h.to_owned()),
        Some(("domain", d)) => Remote::Domain(d.to_owned()),
        Some(("ip", ip)) => Remote::Ip(parse_num("ip", ip)?),
        Some(("cidr", net)) => Remote::Cidr(parse_num::<ipnet::IpNet>("cidr", net)?.trunc()),
        _ => return err(format!("bad remote: {s:?}")),
    })
}

pub fn parse_ports(s: &str) -> Result<Ports, TextError> {
    Ok(match s.split_once('-') {
        _ if s == "any" => Ports::Any,
        Some((a, b)) => Ports::Range(parse_num("port", a)?, parse_num("port", b)?),
        None => Ports::Single(parse_num("port", s)?),
    })
}

pub fn parse_rule(text: &str) -> Result<Rule, TextError> {
    let mut words = text.split_whitespace();
    let id = RuleId(parse_num("rule id", words.next().unwrap_or_default())?);
    let action = match words.next() {
        Some("allow") => Action::Allow,
        Some("deny") => Action::Deny,
        other => return err(format!("expected allow or deny, got {other:?}")),
    };
    let mut rule = Rule {
        id,
        action,
        process: Process::Any,
        direction: Direction::Out,
        remote: Remote::Any,
        ports: Ports::Any,
        protocol: Protocol::Any,
        enabled: true,
        lifetime: Lifetime::Forever,
        note: None,
    };
    for word in words {
        if word == "disabled" {
            rule.enabled = false;
            continue;
        }
        let Some((key, value)) = word.split_once('=') else {
            return err(format!("expected key=value, got {word:?}"));
        };
        match key {
            "app" => rule.process = parse_process(value)?,
            "remote" => rule.remote = parse_remote(value)?,
            "port" => rule.ports = parse_ports(value)?,
            "proto" => rule.protocol = parse_protocol(value)?,
            "dir" => rule.direction = parse_direction(value)?,
            "until" if value == "quit" => rule.lifetime = Lifetime::UntilAppQuits,
            "until" => rule.lifetime = Lifetime::Until(Timestamp(parse_num("until", value)?)),
            _ => return err(format!("unknown rule key {key:?}")),
        }
    }
    Ok(rule)
}

pub fn parse_flow(text: &str) -> Result<Flow, TextError> {
    let mut path = None;
    let mut signed = None;
    let mut invalid = false;
    let mut ip = None;
    let mut host = None;
    let mut port = 0;
    let mut protocol = Protocol::Tcp;
    let mut direction = Direction::Out;
    for word in text.split_whitespace() {
        if word == "invalid" {
            invalid = true;
            continue;
        }
        let Some((key, value)) = word.split_once('=') else {
            return err(format!("expected key=value, got {word:?}"));
        };
        match key {
            "path" => path = Some(value.to_owned()),
            "signed" => signed = Some(parse_signed(value)),
            "ip" => ip = Some(parse_num("ip", value)?),
            "host" => host = Some(value.to_owned()),
            "port" => port = parse_num("port", value)?,
            "proto" => protocol = parse_protocol(value)?,
            "dir" => direction = parse_direction(value)?,
            _ => return err(format!("unknown flow key {key:?}")),
        }
    }
    let Some(path) = path else {
        return err("flow needs path=");
    };
    let Some(remote_ip) = ip else {
        return err("flow needs ip=");
    };
    if protocol == Protocol::Any {
        return err("a flow's proto must be tcp, udp or icmp");
    }
    if direction == Direction::Both {
        return err("a flow's dir must be out or in");
    }
    let (signing_id, team_id) = signed.map_or((None, None), |(s, t)| (Some(s), t));
    Ok(Flow {
        app: AppIdentity {
            path,
            signature_valid: signing_id.is_some() && !invalid,
            signing_id,
            team_id,
        },
        direction,
        remote_ip,
        remote_host: host,
        port,
        protocol,
    })
}

/// The inverse of [`parse_rule`] (notes are not part of the text form).
pub fn format_rule(rule: &Rule) -> String {
    let action = match rule.action {
        Action::Allow => "allow",
        Action::Deny => "deny",
    };
    let app = match &rule.process {
        Process::Any => "any".to_owned(),
        Process::Path(p) => p.clone(),
        Process::Signed {
            signing_id,
            team_id: Some(t),
        } => format!("signed:{signing_id}@{t}"),
        Process::Signed {
            signing_id,
            team_id: None,
        } => format!("signed:{signing_id}"),
        Process::Group(g) => format!("group:{g}"),
    };
    let remote = match &rule.remote {
        Remote::Any => "any".to_owned(),
        Remote::LocalNetwork => "local".to_owned(),
        Remote::Host(h) => format!("host:{h}"),
        Remote::Domain(d) => format!("domain:{d}"),
        Remote::Ip(ip) => format!("ip:{ip}"),
        Remote::Cidr(net) => format!("cidr:{net}"),
    };
    let port = match rule.ports {
        Ports::Any => "any".to_owned(),
        Ports::Single(p) => p.to_string(),
        Ports::Range(a, b) => format!("{a}-{b}"),
    };
    let proto = match rule.protocol {
        Protocol::Any => "any",
        Protocol::Tcp => "tcp",
        Protocol::Udp => "udp",
        Protocol::Icmp => "icmp",
    };
    let dir = match rule.direction {
        Direction::Out => "out",
        Direction::In => "in",
        Direction::Both => "both",
    };
    let mut s = format!(
        "{} {action} app={app} remote={remote} port={port} proto={proto} dir={dir}",
        rule.id.0
    );
    match rule.lifetime {
        Lifetime::Forever => {}
        Lifetime::UntilAppQuits => s.push_str(" until=quit"),
        Lifetime::Until(t) => s.push_str(&format!(" until={}", t.0)),
    }
    if !rule.enabled {
        s.push_str(" disabled");
    }
    s
}

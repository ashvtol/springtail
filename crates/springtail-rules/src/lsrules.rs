//! Import of Little Snitch `.lsrules` rule group files (R-RULES-09), following the format
//! Objective Development documents publicly ("The .lsrules file format", Little Snitch 7 help).
//!
//! What maps: allow/deny rules for any process, an executable path, or a Code ID
//! (`identifier.TEAM/ID`); remote hosts, domains, addresses (IPs, CIDRs, `a-b` ranges),
//! `any` and `local-net`; port lists; TCP/UDP/ICMP; direction; disabled; notes. Each
//! remote × port entry becomes one Springtail rule. The short `denied-remote-*` lists become
//! a blocklist, which is what that form is for.
//!
//! What doesn't map, and is reported in `skipped` rather than dropped silently: `ask`
//! actions (the default when `action` is missing), `via` helper processes, the
//! `multicast`, `broadcast`, `bonjour` and `bpf` remotes, and other protocols.
//! `"priority": "high"` has no Springtail equivalent; those rules are imported with a warning.

use crate::engine::Blocklist;
use crate::model::*;
use ipnet::{IpNet, Ipv4Subnets, Ipv6Subnets};
use serde::Serialize;
use serde_json::{Map, Value};
use springtail_core::blocklist::{DomainBlocklist, IpBlocklist};
use std::net::IpAddr;

#[derive(Debug, thiserror::Error)]
pub enum LsrulesError {
    #[error("not valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("the top level of an .lsrules file must be a JSON object")]
    NotAnObject,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DeniedLists {
    pub domains: Vec<String>,
    pub hosts: Vec<String>,
    /// IPs and CIDRs; ranges are already split into CIDRs.
    pub addresses: Vec<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Skipped {
    /// Position in the file's `rules` array, or `None` for a top-level entry.
    pub index: Option<usize>,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LsrulesImport {
    pub name: Option<String>,
    pub description: Option<String>,
    pub rules: Vec<Rule>,
    pub denied: DeniedLists,
    pub skipped: Vec<Skipped>,
    pub warnings: Vec<String>,
}

impl LsrulesImport {
    /// The `denied-remote-*` lists as a blocklist named after the file.
    pub fn to_blocklist(&self) -> Blocklist {
        // Plain lines block a domain and its subdomains; hosts-file lines block one name.
        let mut text = self.denied.domains.join("\n");
        for h in &self.denied.hosts {
            text.push_str(&format!("\n0.0.0.0 {h}"));
        }
        let domains = DomainBlocklist::parse(&text).0;
        Blocklist {
            name: self.name.clone().unwrap_or_else(|| "lsrules".into()),
            ips: IpBlocklist::parse(&self.denied.addresses.join("\n")).0,
            domains,
        }
    }
}

/// Parses an `.lsrules` file. Rule IDs are assigned from `first_id` upwards.
pub fn import(text: &str, first_id: RuleId) -> Result<LsrulesImport, LsrulesError> {
    let value: Value = serde_json::from_str(text)?;
    let top = value.as_object().ok_or(LsrulesError::NotAnObject)?;
    let mut out = LsrulesImport {
        name: str_field(top, "name"),
        description: str_field(top, "description"),
        ..LsrulesImport::default()
    };
    let mut next_id = first_id.0;

    if let Some(rules) = top.get("rules") {
        let Some(rules) = rules.as_array() else {
            out.skipped.push(Skipped {
                index: None,
                reason: "\"rules\" is not an array".into(),
            });
            return Ok(out);
        };
        for (i, raw) in rules.iter().enumerate() {
            match convert_rule(raw, &mut next_id) {
                Ok((rules, warning)) => {
                    out.rules.extend(rules);
                    if let Some(w) = warning {
                        out.warnings.push(format!("rule {i}: {w}"));
                    }
                }
                Err(reason) => out.skipped.push(Skipped {
                    index: Some(i),
                    reason,
                }),
            }
        }
    }

    out.denied.domains = string_list(top.get("denied-remote-domains"));
    out.denied.hosts = string_list(top.get("denied-remote-hosts"));
    out.denied.notes = str_field(top, "denied-remote-notes");
    for entry in string_list(top.get("denied-remote-addresses")) {
        match parse_addresses(&entry) {
            Ok(nets) => out.denied.addresses.extend(nets.iter().map(net_text)),
            Err(reason) => out.skipped.push(Skipped {
                index: None,
                reason: format!("denied-remote-addresses: {reason}"),
            }),
        }
    }
    Ok(out)
}

fn str_field(obj: &Map<String, Value>, key: &str) -> Option<String> {
    obj.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// A string or an array of strings.
fn string_list(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

fn net_text(net: &IpNet) -> String {
    if net.prefix_len() == net.max_prefix_len() {
        net.addr().to_string()
    } else {
        net.to_string()
    }
}

/// One or more IPs, CIDRs or `a-b` ranges, separated by commas or spaces.
fn parse_addresses(text: &str) -> Result<Vec<IpNet>, String> {
    let mut nets = Vec::new();
    for part in text.split([',', ' ', '\t', '\n']).filter(|p| !p.is_empty()) {
        if let Ok(ip) = part.parse::<IpAddr>() {
            nets.push(IpNet::from(ip));
        } else if let Ok(net) = part.parse::<IpNet>() {
            nets.push(net.trunc());
        } else if let Some((a, b)) = part.split_once('-') {
            match (a.trim().parse::<IpAddr>(), b.trim().parse::<IpAddr>()) {
                (Ok(IpAddr::V4(a)), Ok(IpAddr::V4(b))) if a <= b => {
                    nets.extend(Ipv4Subnets::new(a, b, 0).map(IpNet::V4));
                }
                (Ok(IpAddr::V6(a)), Ok(IpAddr::V6(b))) if a <= b => {
                    nets.extend(Ipv6Subnets::new(a, b, 0).map(IpNet::V6));
                }
                _ => return Err(format!("bad address range {part:?}")),
            }
        } else {
            return Err(format!("bad address {part:?}"));
        }
    }
    Ok(nets)
}

fn parse_port_list(text: &str) -> Result<Vec<Ports>, String> {
    let text = text.trim();
    if text.eq_ignore_ascii_case("any") {
        return Ok(vec![Ports::Any]);
    }
    let port = |s: &str| {
        s.trim()
            .parse::<u16>()
            .map_err(|_| format!("bad port {s:?}"))
    };
    text.split(',')
        .map(|part| match part.split_once('-') {
            Some((a, b)) => Ok(Ports::Range(port(a)?, port(b)?)),
            None => Ok(Ports::Single(port(part)?)),
        })
        .collect()
}

fn parse_protocol(text: &str) -> Result<Protocol, String> {
    Ok(match text.trim().to_ascii_lowercase().as_str() {
        "6" | "tcp" => Protocol::Tcp,
        "17" | "udp" => Protocol::Udp,
        "1" | "58" | "icmp" | "icmpv6" | "ipv6-icmp" => Protocol::Icmp,
        other => return Err(format!("protocol {other:?} is not supported")),
    })
}

fn parse_process(text: &str) -> Result<Process, String> {
    if text == "any" {
        return Ok(Process::Any);
    }
    if let Some(code_id) = text.strip_prefix("identifier.") {
        return Ok(match code_id.split_once('/') {
            Some((team, id)) => Process::Signed {
                signing_id: id.to_owned(),
                team_id: Some(team.to_owned()),
            },
            None => Process::Signed {
                signing_id: code_id.to_owned(),
                team_id: None,
            },
        });
    }
    if text.starts_with('/') {
        return Ok(Process::Path(text.to_owned()));
    }
    Err(format!("process {text:?} is neither a path nor a Code ID"))
}

/// Turns one `.lsrules` rule into Springtail rules, or says why it can't.
fn convert_rule(raw: &Value, next_id: &mut u64) -> Result<(Vec<Rule>, Option<String>), String> {
    let obj = raw.as_object().ok_or("rule is not a JSON object")?;
    let text = |k: &str| obj.get(k).and_then(Value::as_str);

    let action = match text("action").unwrap_or("ask") {
        "allow" => Action::Allow,
        "deny" => Action::Deny,
        "ask" => return Err("action \"ask\" has no Springtail rule equivalent".into()),
        other => return Err(format!("unknown action {other:?}")),
    };
    if obj.contains_key("via") {
        return Err("\"via\" (helper process) rules are not supported".into());
    }
    let process = parse_process(text("process").unwrap_or("any"))?;
    let direction = match text("direction").unwrap_or("outgoing") {
        "outgoing" => Direction::Out,
        "incoming" => Direction::In,
        other => return Err(format!("unknown direction {other:?}")),
    };
    let protocol = match text("protocol") {
        None => Protocol::Any,
        Some(p) => parse_protocol(p)?,
    };
    let ports = parse_port_list(text("ports").unwrap_or("any"))?;
    let enabled = !obj
        .get("disabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let note = text("notes").map(str::to_owned);

    let remote_keys = [
        "remote",
        "remote-hosts",
        "remote-domains",
        "remote-addresses",
    ];
    let given: Vec<&str> = remote_keys
        .into_iter()
        .filter(|k| obj.contains_key(*k))
        .collect();
    let remotes = match given.as_slice() {
        [] => vec![Remote::Any],
        ["remote"] => match text("remote").unwrap_or_default() {
            "any" => vec![Remote::Any],
            "local-net" => vec![Remote::LocalNetwork],
            other => return Err(format!("remote {other:?} is not supported")),
        },
        ["remote-hosts"] => string_list(obj.get("remote-hosts"))
            .into_iter()
            .map(Remote::Host)
            .collect(),
        ["remote-domains"] => string_list(obj.get("remote-domains"))
            .into_iter()
            .map(Remote::Domain)
            .collect(),
        ["remote-addresses"] => parse_addresses(text("remote-addresses").unwrap_or_default())?
            .into_iter()
            .map(|net| {
                if net.prefix_len() == net.max_prefix_len() {
                    Remote::Ip(net.addr())
                } else {
                    Remote::Cidr(net)
                }
            })
            .collect(),
        _ => return Err(format!("more than one remote key: {}", given.join(", "))),
    };
    if remotes.is_empty() {
        return Err("rule names no remote".into());
    }

    let warning = (text("priority") == Some("high"))
        .then(|| "\"priority\": \"high\" is not supported; imported at normal precedence".into());
    let mut rules = Vec::with_capacity(remotes.len() * ports.len());
    for remote in &remotes {
        for &ports in &ports {
            rules.push(Rule {
                id: RuleId(*next_id),
                action,
                process: process.clone(),
                direction,
                remote: remote.clone(),
                ports,
                protocol,
                enabled,
                lifetime: Lifetime::Forever,
                note: note.clone(),
            });
            *next_id += 1;
        }
    }
    Ok((rules, warning))
}

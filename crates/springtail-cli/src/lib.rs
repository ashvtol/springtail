//! The `springtail` command line tool. S3 adds `springtail rules test`; S7 adds the rest.

use springtail_core::blocklist::{DomainBlocklist, IpBlocklist};
use springtail_core::clock::SystemClock;
use springtail_rules::engine::{Blocklist, Engine};
use springtail_rules::lsrules;
use springtail_rules::model::*;
use springtail_rules::text::{format_rule, parse_flow};
use std::path::Path;
use std::sync::Arc;

pub const USAGE: &str = "\
usage: springtail rules test --rules <rules.json|file.lsrules> --flow '<flow>'
                             [--mode alert|silent-allow|silent-deny] [--blocklist <file>]...

  <flow> is key=value pairs: path=/usr/bin/curl [signed=ID[@TEAM]] [invalid]
         ip=1.2.3.4 [host=example.com] [port=443] [proto=tcp|udp|icmp] [dir=out|in]";

/// A user error: printed with the usage text, exit status 2.
#[derive(Debug)]
pub struct UsageError(pub String);

fn usage<T>(msg: impl Into<String>) -> Result<T, UsageError> {
    Err(UsageError(msg.into()))
}

fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Alert => "alert",
        Mode::SilentAllow => "silent-allow",
        Mode::SilentDeny => "silent-deny",
    }
}

fn read(path: &str) -> Result<String, UsageError> {
    std::fs::read_to_string(path).map_err(|e| UsageError(format!("can't read {path}: {e}")))
}

/// Rules and any blocklist from a JSON ruleset or an `.lsrules` file.
fn load_rules(path: &str) -> Result<(Ruleset, Option<Blocklist>), UsageError> {
    let text = read(path)?;
    if Path::new(path).extension().is_some_and(|e| e == "lsrules") {
        let imported =
            lsrules::import(&text, RuleId(1)).map_err(|e| UsageError(format!("{path}: {e}")))?;
        for s in &imported.skipped {
            match s.index {
                Some(i) => eprintln!("{path}: skipped rule {i}: {}", s.reason),
                None => eprintln!("{path}: skipped: {}", s.reason),
            }
        }
        let list = imported.to_blocklist();
        let has_list = !list.domains.is_empty() || !list.ips.is_empty();
        let set = Ruleset {
            rules: imported.rules,
            ..Ruleset::default()
        };
        return Ok((set, has_list.then_some(list)));
    }
    let set = Ruleset::from_json(&text).map_err(|e| UsageError(format!("{path}: {e}")))?;
    Ok((set, None))
}

fn load_blocklist(path: &str) -> Result<Blocklist, UsageError> {
    let text = read(path)?;
    Ok(Blocklist {
        name: path.to_owned(),
        ips: IpBlocklist::parse(&text).0,
        domains: DomainBlocklist::parse(&text).0,
    })
}

/// `springtail rules test ...`: returns the line to print.
pub fn rules_test(args: &[String]) -> Result<String, UsageError> {
    let mut rules_path = None;
    let mut flow_text = None;
    let mut mode = Mode::Alert;
    let mut blocklist_paths = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| UsageError(format!("{arg} needs a value")))
        };
        match arg.as_str() {
            "--rules" => rules_path = Some(value()?),
            "--flow" => flow_text = Some(value()?),
            "--blocklist" => blocklist_paths.push(value()?),
            "--mode" => {
                mode = match value()?.as_str() {
                    "alert" => Mode::Alert,
                    "silent-allow" => Mode::SilentAllow,
                    "silent-deny" => Mode::SilentDeny,
                    other => return usage(format!("unknown mode {other:?}")),
                }
            }
            other => return usage(format!("unknown argument {other:?}")),
        }
    }
    let Some(rules_path) = rules_path else {
        return usage("--rules is required");
    };
    let Some(flow_text) = flow_text else {
        return usage("--flow is required");
    };
    let flow = parse_flow(&flow_text).map_err(|e| UsageError(e.to_string()))?;
    let (set, file_list) = load_rules(&rules_path)?;
    let mut lists: Vec<Blocklist> = file_list.into_iter().collect();
    for p in &blocklist_paths {
        lists.push(load_blocklist(p)?);
    }

    let engine = Engine::new(set.clone(), mode, Arc::new(SystemClock));
    engine.set_blocklists(lists);
    let verdict = engine.evaluate(&flow);
    let outcome = match verdict.outcome {
        Outcome::Allow => "allow",
        Outcome::Deny => "deny",
        Outcome::Ask => "ask",
    };
    let why = match &verdict.decided_by {
        DecidedBy::Rule(id) => {
            let rule = set
                .rules
                .iter()
                .find(|r| r.id == *id)
                .map(format_rule)
                .unwrap_or_default();
            format!("rule {}: {rule}", id.0)
        }
        DecidedBy::Blocklist(name) => format!("blocklist: {name}"),
        DecidedBy::Default => format!("no rule matched: {} mode default", mode_name(mode)),
    };
    Ok(format!("{outcome} ({why})"))
}

/// Dispatches a full command line (without the program name).
pub fn run(args: &[String]) -> Result<String, UsageError> {
    match args {
        [cmd, sub, rest @ ..] if cmd == "rules" && sub == "test" => rules_test(rest),
        [flag] if flag == "--version" => Ok(format!("springtail {}", env!("CARGO_PKG_VERSION"))),
        _ => usage("unknown command"),
    }
}

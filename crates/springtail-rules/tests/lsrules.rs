//! S3-T8: `.lsrules` import (R-RULES-09).

mod common;

use common::flow;
use springtail_core::clock::FakeClock;
use springtail_rules::engine::Engine;
use springtail_rules::lsrules::{LsrulesImport, import};
use springtail_rules::model::*;
use std::sync::Arc;

fn load(text: &str) -> LsrulesImport {
    import(text, RuleId(1)).expect("valid .lsrules")
}

/// R-RULES-09: a one-rule file becomes one allow rule for that executable and host.
#[test]
fn r_rules_09_lsrules_import_simple() {
    insta::assert_json_snapshot!(load(include_str!("fixtures/simple.lsrules")));
}

/// R-RULES-09: the short blocklist form becomes a blocklist (address ranges split into CIDRs).
#[test]
fn r_rules_09_lsrules_import_blocklist() {
    let imported = load(include_str!("fixtures/blocklist.lsrules"));
    insta::assert_json_snapshot!(imported);
    let engine = Engine::new(
        Ruleset::default(),
        Mode::SilentAllow,
        Arc::new(FakeClock::at(0)),
    );
    engine.set_blocklists(vec![imported.to_blocklist()]);
    for (host, ip, blocked) in [
        (Some("a.tracker.example"), "1.1.1.1", true),
        (Some("pixel.example.org"), "1.1.1.1", true),
        (Some("sub.pixel.example.org"), "1.1.1.1", false),
        (None, "192.0.2.12", true),
        (None, "192.0.2.14", false),
        (None, "198.51.100.200", true),
    ] {
        let v = engine.evaluate(&flow("a", host, ip, 443));
        assert_eq!(v.outcome == Outcome::Deny, blocked, "{host:?} {ip}");
    }
}

/// R-RULES-09: every mappable rule is imported (one per remote × port entry) and every
/// unmappable one is reported with its index and reason, never silently dropped.
#[test]
fn r_rules_09_lsrules_import_mixed() {
    let imported = load(include_str!("fixtures/mixed.lsrules"));
    insta::assert_json_snapshot!(imported);
    assert_eq!(imported.skipped.len(), 4, "{:?}", imported.skipped);
}

/// R-RULES-09: a file that isn't JSON, or has a malformed rule, is rejected with a message.
#[test]
fn r_rules_09_lsrules_import_rejects_bad_input() {
    assert!(import("not json", RuleId(1)).is_err());
    let bad_ports =
        r#"{"rules":[{"action":"deny","process":"any","remote":"any","ports":"80-x"}]}"#;
    let imported = import(bad_ports, RuleId(1)).expect("file parses");
    assert!(imported.rules.is_empty());
    assert_eq!(imported.skipped.len(), 1);
}

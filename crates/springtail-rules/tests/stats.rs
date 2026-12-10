//! S3-T6/T7: hit counts (R-RULES-07) and redundant/unused analysis (R-RULES-10).

mod common;

use common::flow;
use springtail_core::clock::FakeClock;
use springtail_rules::analysis::{Redundancy, redundant, unused};
use springtail_rules::engine::{Engine, RuleStats};
use springtail_rules::model::*;
use springtail_rules::text::parse_rule;
use std::collections::HashMap;
use std::sync::Arc;

const DAY: u64 = 86_400_000;

fn set(rules: &[&str]) -> Ruleset {
    Ruleset {
        rules: rules.iter().map(|r| parse_rule(r).expect("rule")).collect(),
        ..Ruleset::default()
    }
}

/// R-RULES-07: each verdict bumps the deciding rule's count and last-hit time, and nothing else.
#[test]
fn r_rules_07_hit_counts_and_last_hit() {
    let clock = FakeClock::at(1_000);
    let e = Engine::new(
        set(&["1 allow port=443", "2 deny port=80"]),
        Mode::Alert,
        Arc::new(clock.clone()),
    );
    e.evaluate(&flow("a", None, "1.1.1.1", 443));
    clock.set(5_000);
    e.evaluate(&flow("a", None, "1.1.1.1", 443));
    e.evaluate(&flow("a", None, "1.1.1.1", 9)); // default: no rule counted
    let s1 = e.stats(RuleId(1)).expect("rule 1");
    assert_eq!(s1.hits, 2);
    assert_eq!(s1.last_hit, Some(Timestamp(5_000)));
    let s2 = e.stats(RuleId(2)).expect("rule 2");
    assert_eq!((s2.hits, s2.last_hit), (0, None));
    assert_eq!(e.stats(RuleId(3)), None);
}

/// R-RULES-07: counts survive replacing the ruleset, for rules that are still there.
#[test]
fn r_rules_07_hit_counts_survive_rule_changes() {
    let e = Engine::new(
        set(&["1 allow port=443"]),
        Mode::Alert,
        Arc::new(FakeClock::at(7)),
    );
    e.evaluate(&flow("a", None, "1.1.1.1", 443));
    e.set_rules(set(&["1 allow port=443", "2 deny port=80"]));
    assert_eq!(e.stats(RuleId(1)).expect("kept").hits, 1);
    e.set_rules(set(&["2 deny port=80"]));
    assert_eq!(e.stats(RuleId(1)), None);
}

/// R-RULES-07: saved counts can be loaded back (for persistence across restarts).
#[test]
fn r_rules_07_hit_counts_restore() {
    let e = Engine::new(set(&["1 allow"]), Mode::Alert, Arc::new(FakeClock::at(0)));
    let saved = RuleStats {
        hits: 41,
        last_hit: Some(Timestamp(3)),
        since: Timestamp(1),
    };
    e.restore_stats(&HashMap::from([(RuleId(1), saved)]));
    e.evaluate(&flow("a", None, "1.1.1.1", 443));
    assert_eq!(e.stats(RuleId(1)).expect("rule").hits, 42);
    assert_eq!(e.all_stats()[&RuleId(1)].since, Timestamp(1));
}

fn redundant_pairs(s: &Ruleset) -> Vec<(u64, u64)> {
    redundant(s)
        .into_iter()
        .map(|Redundancy { rule, covered_by }| (rule.0, covered_by.0))
        .collect()
}

/// R-RULES-10: a rule fully covered by a broader rule with the same action is redundant.
#[test]
fn r_rules_10_redundant_covered_domain_rules() {
    let s = set(&[
        "1 deny remote=domain:example.com",
        "2 deny remote=host:a.example.com port=443", // covered by 1
        "3 allow remote=domain:other.org",           // other action, no overlap
        "4 deny app=/bin/a remote=domain:sub.example.com", // covered by 1
        "8 deny remote=domain:example.com",          // duplicate of 1: only the later one reported
    ]);
    assert_eq!(redundant_pairs(&s), vec![(2, 1), (4, 1), (8, 1)]);
}

/// R-RULES-10: IP rules inside a broader CIDR rule with the same action are redundant.
#[test]
fn r_rules_10_redundant_covered_ip_rules() {
    let s = set(&[
        "5 allow remote=cidr:10.0.0.0/8",
        "6 allow remote=ip:10.1.2.3 port=22", // covered by 5
        "7 allow remote=cidr:10.1.0.0/16 port=1-1024", // covered by 5
        "9 allow remote=cidr:11.0.0.0/8",     // not covered
    ]);
    assert_eq!(redundant_pairs(&s), vec![(6, 5), (7, 5)]);
}

/// R-RULES-10: a covered rule is not reported when removing it would let an opposite rule win.
#[test]
fn r_rules_10_redundant_respects_opposite_rules() {
    let s = set(&[
        "1 deny",
        "2 allow remote=domain:example.com",
        "3 deny remote=host:a.example.com port=443", // covered by 1, but 2 would win without it
    ]);
    assert!(redundant(&s).is_empty(), "{:?}", redundant(&s));
}

/// R-RULES-10: rules with no hit (or no creation) in the last 90 days are unused.
#[test]
fn r_rules_10_unused_after_90_days() {
    let s = set(&[
        "1 allow",
        "2 allow port=80",
        "3 allow port=443",
        "4 allow port=22 disabled",
    ]);
    let now = Timestamp(200 * DAY);
    let stats = HashMap::from([
        (
            RuleId(1),
            RuleStats {
                hits: 5,
                last_hit: Some(Timestamp(150 * DAY)),
                since: Timestamp(0),
            },
        ),
        (
            RuleId(2),
            RuleStats {
                hits: 5,
                last_hit: Some(Timestamp(100 * DAY)),
                since: Timestamp(0),
            },
        ),
        (
            RuleId(3),
            RuleStats {
                hits: 0,
                last_hit: None,
                since: Timestamp(190 * DAY),
            },
        ),
        (
            RuleId(4),
            RuleStats {
                hits: 0,
                last_hit: None,
                since: Timestamp(0),
            },
        ),
    ]);
    assert_eq!(unused(&s, &stats, now), vec![RuleId(2), RuleId(4)]);
}

//! S3-T2: matcher, precedence and mode defaults (R-RULES-02/03/04/05).

mod common;

use common::{arb_flow, arb_rule, arb_ruleset, flow, rule};
use proptest::prelude::*;
use rstest::rstest;
use serde::Deserialize;
use springtail_rules::matcher::{EvalContext, evaluate, specificity};
use springtail_rules::model::*;
use springtail_rules::text::{parse_flow, parse_rule};
use std::collections::BTreeMap;

fn ctx(mode: Mode) -> EvalContext<'static> {
    EvalContext::new(mode, Timestamp(0))
}

#[derive(Deserialize)]
struct Case {
    name: String,
    mode: Mode,
    rules: Vec<String>,
    #[serde(default)]
    groups: BTreeMap<String, Vec<Process>>,
    flow: String,
    expect: String,
}

fn parse_expect(s: &str) -> Verdict {
    let (outcome, by) = s.split_once(' ').expect("'<outcome> <by>'");
    let outcome = match outcome {
        "allow" => Outcome::Allow,
        "deny" => Outcome::Deny,
        "ask" => Outcome::Ask,
        other => panic!("bad outcome {other}"),
    };
    let decided_by = match by {
        "default" => DecidedBy::Default,
        id => DecidedBy::Rule(RuleId(id.parse().expect("rule id"))),
    };
    Verdict {
        outcome,
        decided_by,
    }
}

/// R-RULES-03: the precedence matrix fixture (~40 cases of flow + ruleset → verdict + rule ID).
#[test]
fn r_rules_03_precedence_matrix() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("fixtures/precedence.json")).expect("fixture");
    assert!(cases.len() >= 40, "only {} cases", cases.len());
    let mut failures = Vec::new();
    for case in &cases {
        let set = Ruleset {
            rules: case
                .rules
                .iter()
                .map(|r| parse_rule(r).unwrap_or_else(|e| panic!("{}: {e}", case.name)))
                .collect(),
            groups: case.groups.clone(),
        };
        let flow = parse_flow(&case.flow).unwrap_or_else(|e| panic!("{}: {e}", case.name));
        let got = evaluate(&set, &ctx(case.mode), &flow);
        let want = parse_expect(&case.expect);
        if got != want {
            failures.push(format!("{}: got {got:?}, want {want:?}", case.name));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// R-RULES-02: a verdict names the rule that decided it, or `Default`.
#[test]
fn r_rules_02_verdict_names_deciding_rule() {
    let set = Ruleset {
        rules: vec![rule(
            42,
            Action::Deny,
            Process::Any,
            Remote::Any,
            Ports::Single(443),
        )],
        ..Ruleset::default()
    };
    let hit = evaluate(&set, &ctx(Mode::Alert), &flow("a", None, "1.1.1.1", 443));
    assert_eq!(hit.outcome, Outcome::Deny);
    assert_eq!(hit.decided_by, DecidedBy::Rule(RuleId(42)));
    let miss = evaluate(&set, &ctx(Mode::Alert), &flow("a", None, "1.1.1.1", 80));
    assert_eq!(miss.decided_by, DecidedBy::Default);
}

/// R-RULES-04: with no matching rule, each mode returns its own default.
#[rstest]
#[case(Mode::Alert, Outcome::Ask)]
#[case(Mode::SilentAllow, Outcome::Allow)]
#[case(Mode::SilentDeny, Outcome::Deny)]
fn r_rules_04_mode_default(#[case] mode: Mode, #[case] want: Outcome) {
    let v = evaluate(
        &Ruleset::default(),
        &ctx(mode),
        &flow("a", None, "1.1.1.1", 443),
    );
    assert_eq!(
        v,
        Verdict {
            outcome: want,
            decided_by: DecidedBy::Default
        }
    );
}

/// R-RULES-05: a domain rule matches the domain and its subdomains, not look-alikes.
#[rstest]
#[case("example.com", true)]
#[case("www.example.com", true)]
#[case("a.b.example.com", true)]
#[case("EXAMPLE.com", true)]
#[case("example.com.", true)]
#[case("badexample.com", false)]
#[case("example.com.evil.net", false)]
#[case("example.co", false)]
#[case("com", false)]
fn r_rules_05_domain_matching(#[case] host: &str, #[case] matches: bool) {
    let set = Ruleset {
        rules: vec![rule(
            1,
            Action::Deny,
            Process::Any,
            Remote::Domain("example.com".into()),
            Ports::Any,
        )],
        ..Ruleset::default()
    };
    let v = evaluate(
        &set,
        &ctx(Mode::Alert),
        &flow("a", Some(host), "1.1.1.1", 443),
    );
    assert_eq!(
        v.decided_by == DecidedBy::Rule(RuleId(1)),
        matches,
        "{host}"
    );
}

fn modes() -> impl Strategy<Value = Mode> {
    prop_oneof![
        Just(Mode::Alert),
        Just(Mode::SilentAllow),
        Just(Mode::SilentDeny)
    ]
}

proptest! {
    /// R-RULES-04: an empty ruleset always returns the mode's default.
    #[test]
    fn r_rules_04_empty_ruleset_returns_mode_default(mode in modes(), f in arb_flow()) {
        let v = evaluate(&Ruleset::default(), &ctx(mode), &f);
        prop_assert_eq!(v.decided_by, DecidedBy::Default);
        let want = match mode {
            Mode::Alert => Outcome::Ask,
            Mode::SilentAllow => Outcome::Allow,
            Mode::SilentDeny => Outcome::Deny,
        };
        prop_assert_eq!(v.outcome, want);
    }

    /// R-RULES-03: adding a rule less specific than the deciding rule never changes the verdict.
    #[test]
    fn r_rules_03_adding_less_specific_rule_never_changes_verdict(
        set in arb_ruleset(),
        extra in arb_rule(10_000),
        f in arb_flow(),
        mode in modes(),
    ) {
        let before = evaluate(&set, &ctx(mode), &f);
        let DecidedBy::Rule(id) = before.decided_by else { return Ok(()) };
        let winner = set.rules.iter().find(|r| r.id == id).expect("winner exists");
        prop_assume!(specificity(&extra) < specificity(winner));
        let mut more = set.clone();
        more.rules.push(extra);
        prop_assert_eq!(evaluate(&more, &ctx(mode), &f), before);
    }
}

//! S3-T3 and later: the engine around the matcher (expiry, lifetimes, mode switches).

mod common;

use common::{flow, rule};
use springtail_core::clock::FakeClock;
use springtail_rules::engine::Engine;
use springtail_rules::model::*;
use std::sync::Arc;

fn one_rule(lifetime: Lifetime, process: Process) -> Ruleset {
    let mut r = rule(1, Action::Deny, process, Remote::Any, Ports::Any);
    r.lifetime = lifetime;
    Ruleset {
        rules: vec![r],
        ..Ruleset::default()
    }
}

/// R-RULES-06: a rule with an expiry time applies until then and is ignored afterwards.
#[test]
fn r_rules_06_expiry_time_passes() {
    let clock = FakeClock::at(1_000);
    let engine = Engine::new(
        one_rule(Lifetime::Until(Timestamp(2_000)), Process::Any),
        Mode::Alert,
        Arc::new(clock.clone()),
    );
    let f = flow("a", None, "1.1.1.1", 443);
    assert_eq!(engine.evaluate(&f).outcome, Outcome::Deny);
    clock.set(2_000);
    assert_eq!(
        engine.evaluate(&f).outcome,
        Outcome::Deny,
        "still valid at expiry"
    );
    clock.set(2_001);
    assert_eq!(engine.evaluate(&f).decided_by, DecidedBy::Default);
}

/// R-RULES-06: an "until app quits" rule stops applying once its app has quit.
#[test]
fn r_rules_06_expiry_until_app_quits() {
    let engine = Engine::new(
        one_rule(Lifetime::UntilAppQuits, Process::Path("/bin/a".into())),
        Mode::Alert,
        Arc::new(FakeClock::at(0)),
    );
    let f = flow("a", None, "1.1.1.1", 443);
    assert_eq!(engine.evaluate(&f).outcome, Outcome::Deny);
    engine.app_quit(&flow("b", None, "1.1.1.1", 443).app);
    assert_eq!(
        engine.evaluate(&f).outcome,
        Outcome::Deny,
        "another app quitting changes nothing"
    );
    engine.app_quit(&f.app);
    assert_eq!(engine.evaluate(&f).decided_by, DecidedBy::Default);
}

/// R-RULES-06: a forever rule never expires.
#[test]
fn r_rules_06_expiry_forever_rule_stays() {
    let clock = FakeClock::at(0);
    let engine = Engine::new(
        one_rule(Lifetime::Forever, Process::Any),
        Mode::Alert,
        Arc::new(clock.clone()),
    );
    clock.set(u64::MAX / 2);
    let f = flow("a", None, "1.1.1.1", 443);
    assert_eq!(engine.evaluate(&f).outcome, Outcome::Deny);
}

/// R-RULES-04: switching mode changes the default for unmatched flows straight away.
#[test]
fn r_rules_04_engine_mode_switch() {
    let engine = Engine::new(Ruleset::default(), Mode::Alert, Arc::new(FakeClock::at(0)));
    let f = flow("a", None, "1.1.1.1", 443);
    assert_eq!(engine.evaluate(&f).outcome, Outcome::Ask);
    engine.set_mode(Mode::SilentDeny);
    assert_eq!(engine.evaluate(&f).outcome, Outcome::Deny);
}

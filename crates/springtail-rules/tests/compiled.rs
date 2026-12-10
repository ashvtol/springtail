//! S3-T4/T5: compiled indexes (R-RULES-08) and blocklists (R-RULES-11).

mod common;

use common::{arb_flow, arb_ruleset, flow, rule};
use proptest::prelude::*;
use springtail_core::blocklist::{DomainBlocklist, IpBlocklist};
use springtail_core::clock::FakeClock;
use springtail_rules::compiled::CompiledRules;
use springtail_rules::engine::{Blocklist, Engine};
use springtail_rules::matcher::{self, EvalContext};
use springtail_rules::model::*;
use std::collections::HashSet;
use std::sync::Arc;

fn modes() -> impl Strategy<Value = Mode> {
    prop_oneof![
        Just(Mode::Alert),
        Just(Mode::SilentAllow),
        Just(Mode::SilentDeny)
    ]
}

fn lifetimes() -> impl Strategy<Value = Lifetime> {
    prop_oneof![
        Just(Lifetime::Forever),
        Just(Lifetime::UntilAppQuits),
        (0u64..20).prop_map(|t| Lifetime::Until(Timestamp(t))),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    /// R-RULES-08: the compiled index gives exactly the reference matcher's verdict.
    #[test]
    fn r_rules_08_compiled_equals_naive(
        mut set in arb_ruleset(),
        lifetimes in proptest::collection::vec(lifetimes(), 12),
        dead_mask in any::<u16>(),
        flows in proptest::collection::vec(arb_flow(), 1..8),
        mode in modes(),
        now in 0u64..20,
    ) {
        for (r, l) in set.rules.iter_mut().zip(lifetimes) {
            r.lifetime = l;
        }
        let dead: HashSet<RuleId> = set
            .rules
            .iter()
            .enumerate()
            .filter(|(i, _)| dead_mask & (1 << i) != 0)
            .map(|(_, r)| r.id)
            .collect();
        let ctx = EvalContext::new(mode, Timestamp(now)).with_dead(&dead);
        let compiled = CompiledRules::compile(&set);
        for f in &flows {
            prop_assert_eq!(compiled.evaluate(&ctx, f), matcher::evaluate(&set, &ctx, f));
        }
    }
}

fn blocklist(name: &str, ips: &str, domains: &str) -> Blocklist {
    Blocklist {
        name: name.into(),
        ips: IpBlocklist::parse(ips).0,
        domains: DomainBlocklist::parse(domains).0,
    }
}

fn engine(rules: Vec<Rule>, mode: Mode) -> Engine {
    Engine::new(
        Ruleset {
            rules,
            ..Ruleset::default()
        },
        mode,
        Arc::new(FakeClock::at(0)),
    )
}

/// R-RULES-11: a blocklisted domain or IP is denied when no user rule matches,
/// even in silent-allow mode, and the verdict names the blocklist.
#[test]
fn r_rules_11_blocklist_denies_unmatched_flows() {
    let e = engine(vec![], Mode::SilentAllow);
    e.set_blocklists(vec![blocklist("ads", "6.6.6.0/24", "tracker.net")]);
    let by_ip = e.evaluate(&flow("a", None, "6.6.6.6", 443));
    assert_eq!(
        by_ip,
        Verdict {
            outcome: Outcome::Deny,
            decided_by: DecidedBy::Blocklist("ads".into())
        }
    );
    let by_domain = e.evaluate(&flow("a", Some("cdn.tracker.net"), "1.1.1.1", 443));
    assert_eq!(by_domain.decided_by, DecidedBy::Blocklist("ads".into()));
    let clean = e.evaluate(&flow("a", Some("example.com"), "1.1.1.1", 443));
    assert_eq!(clean.decided_by, DecidedBy::Default);
}

/// R-RULES-11: any user rule that matches, even the broadest one, beats a blocklist.
#[test]
fn r_rules_11_any_user_rule_beats_blocklist() {
    let e = engine(
        vec![rule(
            1,
            Action::Allow,
            Process::Any,
            Remote::Any,
            Ports::Any,
        )],
        Mode::Alert,
    );
    e.set_blocklists(vec![blocklist("ads", "", "tracker.net")]);
    let v = e.evaluate(&flow("a", Some("tracker.net"), "1.1.1.1", 443));
    assert_eq!(v.decided_by, DecidedBy::Rule(RuleId(1)));
}

proptest! {
    /// R-RULES-11: a user allow rule for a domain always overrides a blocklist entry for it.
    #[test]
    fn r_rules_11_user_allow_beats_blocklist(
        set in arb_ruleset(),
        f in arb_flow(),
        mode in modes(),
    ) {
        let host = f.remote_host.clone().unwrap_or_else(|| "a.example.com".into());
        let mut f = f;
        f.remote_host = Some(host.clone());
        let mut set = set;
        let allow = rule(
            9_999,
            Action::Allow,
            Process::Path(f.app.path.clone()),
            Remote::Host(host.clone()),
            Ports::Single(f.port),
        );
        let mut allow = allow;
        allow.direction = f.direction;
        allow.protocol = f.protocol;
        // Drop user denies: this property is about the blocklist, not rule-vs-rule precedence.
        set.rules.retain(|r| r.action == Action::Allow);
        set.rules.push(allow);
        let e = Engine::new(set, mode, Arc::new(FakeClock::at(0)));
        e.set_blocklists(vec![blocklist("all", "0.0.0.0/0\n::/0", &host)]);
        let v = e.evaluate(&f);
        prop_assert_eq!(v.outcome, Outcome::Allow);
        prop_assert!(matches!(v.decided_by, DecidedBy::Rule(_)), "{:?}", v);
    }
}

/// R-RULES-08: p99 evaluation time stays under 50 µs with 10,000 rules and a 1,000,000-entry
/// blocklist. Timing is only meaningful in an optimised build, so this runs with `--release`.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "timing budget: run with cargo test --release"
)]
fn r_rules_08_eval_latency_budget() {
    let (e, flows) = springtail_rules::bench_support::large_engine();
    let mut times = Vec::with_capacity(flows.len() * 5);
    for _ in 0..5 {
        for f in &flows {
            let t = std::time::Instant::now();
            std::hint::black_box(e.evaluate(std::hint::black_box(f)));
            times.push(t.elapsed());
        }
    }
    times.sort();
    let p99 = times[times.len() * 99 / 100];
    eprintln!("p99 = {p99:?} over {} evaluations", times.len());
    assert!(p99 < std::time::Duration::from_micros(50), "p99 {p99:?}");
}

/// R-RULES-08: the latency workload exercises every path (rule hit, blocklist hit, default),
/// so the budget above is not measured on one easy case.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "builds a 1M-entry blocklist: run with cargo test --release"
)]
fn r_rules_08_latency_workload_covers_all_paths() {
    let (e, flows) = springtail_rules::bench_support::large_engine();
    let (mut rule, mut list, mut default) = (0, 0, 0);
    for f in &flows {
        match e.evaluate(f).decided_by {
            DecidedBy::Rule(_) => rule += 1,
            DecidedBy::Blocklist(_) => list += 1,
            DecidedBy::Default => default += 1,
        }
    }
    eprintln!("rule {rule}, blocklist {list}, default {default}");
    assert!(rule >= flows.len() / 4 && list >= flows.len() / 6 && default >= flows.len() / 10);
}

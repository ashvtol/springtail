//! R-RULES-08: evaluation latency with 10,000 rules and a 1,000,000-entry blocklist.
//! The budget itself is enforced by the `r_rules_08_eval_latency_budget` test.

use criterion::{Criterion, criterion_group, criterion_main};
use std::hint::black_box;

fn r_rules_08_eval_latency(c: &mut Criterion) {
    let (engine, flows) = springtail_rules::bench_support::large_engine();
    let mut i = 0;
    c.bench_function("r_rules_08_eval_latency", |b| {
        b.iter(|| {
            i = (i + 1) % flows.len();
            black_box(engine.evaluate(black_box(&flows[i])))
        })
    });
}

criterion_group!(benches, r_rules_08_eval_latency);
criterion_main!(benches);

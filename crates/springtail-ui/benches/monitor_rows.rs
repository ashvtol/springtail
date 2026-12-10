//! R-MON-03: view-model update cost with 10,000 connections.
use criterion::{Criterion, criterion_group, criterion_main};
use springtail_ui::monitor::fixtures::large;
use springtail_ui::monitor::view_model::MonitorViewModel;

fn r_mon_03_render_10k_rows(c: &mut Criterion) {
    let a = large(10_000);
    let mut b = large(10_000);
    b.seq = 2;
    let mut vm = MonitorViewModel::default();
    vm.set_expand_all(true);
    let mut flip = false;
    c.bench_function("r_mon_03_render_10k_rows", |bench| {
        bench.iter(|| {
            flip = !flip;
            vm.apply_snapshot(if flip { &a } else { &b });
        })
    });
}

criterion_group!(benches, r_mon_03_render_10k_rows);
criterion_main!(benches);

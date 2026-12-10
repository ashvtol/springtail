//! Keeps subscriptions and blocklists current in the background (R-GRP-02, R-BLK-03).
//! The library is only touched on the main thread; downloads, parsing and writing copies
//! run on the background executor.

use super::RulesModel;
use gpui::{App, AppContext, Global};
use springtail_rules::sync::{self, DirCopies, Fetcher};
use std::sync::Arc;
use std::time::Duration;

/// How often to look for something due. Each list has its own period; this only bounds
/// how late a refresh can start.
pub const CHECK_EVERY: Duration = Duration::from_secs(5 * 60);

struct Refresher {
    fetcher: Arc<dyn Fetcher + Send + Sync>,
    copies: DirCopies,
    running: bool,
}

impl Global for Refresher {}

/// Starts refreshing. With `periodic`, checks now and every [`CHECK_EVERY`]; otherwise
/// only when [`run_due`] is called (tests).
pub fn install(
    fetcher: Arc<dyn Fetcher + Send + Sync>,
    copies: DirCopies,
    periodic: bool,
    cx: &mut App,
) {
    cx.set_global(Refresher {
        fetcher,
        copies,
        running: false,
    });
    if periodic {
        cx.spawn(async move |cx| {
            loop {
                cx.update(run_due);
                cx.background_executor().timer(CHECK_EVERY).await;
            }
        })
        .detach();
    }
}

/// Downloads whatever is due now, unless a refresh is already running (it checks again
/// when it finishes, so a Refresh Now during a run isn't lost).
pub fn run_due(cx: &mut App) {
    let Some(model) = RulesModel::try_get(cx) else {
        return;
    };
    let Some(r) = cx.try_global::<Refresher>() else {
        return;
    };
    if r.running {
        return;
    }
    let (fetcher, copies) = (r.fetcher.clone(), r.copies.clone());
    let jobs = model.update(cx, |vm, _| {
        vm.set_now(super::now());
        vm.due_jobs()
    });
    if jobs.is_empty() {
        return;
    }
    cx.global_mut::<Refresher>().running = true;
    let work = cx.background_spawn(async move {
        jobs.iter()
            .map(|j| sync::run_job(j, fetcher.as_ref(), &copies))
            .collect::<Vec<_>>()
    });
    cx.spawn(async move |cx| {
        let results = work.await;
        cx.update(|cx| {
            model.update(cx, |vm, cx| {
                vm.set_now(super::now());
                vm.apply_results(results);
                cx.notify();
            });
            cx.global_mut::<Refresher>().running = false;
            run_due(cx);
        });
    })
    .detach();
}

/// Whether downloads happen in this run (not in the demo or tests without a refresher).
pub fn available(cx: &App) -> bool {
    cx.has_global::<Refresher>()
}

//! The engine: rules, mode and clock behind one `evaluate` call.
//!
//! Rules live behind an `ArcSwap`, so changing them never blocks an evaluation in flight.

use crate::matcher::{self, EvalContext};
use crate::model::*;
use arc_swap::ArcSwap;
use springtail_core::clock::Clock;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

struct State {
    ruleset: Ruleset,
    /// "Until app quits" rules whose app has quit.
    dead: HashSet<RuleId>,
}

pub struct Engine {
    state: ArcSwap<State>,
    mode: AtomicU8,
    clock: Arc<dyn Clock>,
}

fn mode_to_u8(m: Mode) -> u8 {
    match m {
        Mode::Alert => 0,
        Mode::SilentAllow => 1,
        Mode::SilentDeny => 2,
    }
}

fn mode_from_u8(v: u8) -> Mode {
    match v {
        1 => Mode::SilentAllow,
        2 => Mode::SilentDeny,
        _ => Mode::Alert,
    }
}

impl Engine {
    pub fn new(ruleset: Ruleset, mode: Mode, clock: Arc<dyn Clock>) -> Self {
        Self {
            state: ArcSwap::from_pointee(State {
                ruleset,
                dead: HashSet::new(),
            }),
            mode: AtomicU8::new(mode_to_u8(mode)),
            clock,
        }
    }

    pub fn mode(&self) -> Mode {
        mode_from_u8(self.mode.load(Ordering::Relaxed))
    }

    pub fn set_mode(&self, mode: Mode) {
        self.mode.store(mode_to_u8(mode), Ordering::Relaxed);
    }

    /// Replaces the rules. Rules already marked dead by [`Engine::app_quit`] stay dead.
    pub fn set_rules(&self, ruleset: Ruleset) {
        self.state.rcu(|old| {
            let ids: HashSet<RuleId> = ruleset.rules.iter().map(|r| r.id).collect();
            State {
                ruleset: ruleset.clone(),
                dead: old.dead.intersection(&ids).copied().collect(),
            }
        });
    }

    pub fn ruleset(&self) -> Ruleset {
        self.state.load().ruleset.clone()
    }

    /// Ends every "until app quits" rule that applies to `app` (R-RULES-06).
    pub fn app_quit(&self, app: &AppIdentity) {
        self.state.rcu(|old| {
            let mut dead = old.dead.clone();
            dead.extend(
                old.ruleset
                    .rules
                    .iter()
                    .filter(|r| r.lifetime == Lifetime::UntilAppQuits)
                    .filter(|r| matcher::process_matches(&r.process, app, &old.ruleset.groups))
                    .map(|r| r.id),
            );
            State {
                ruleset: old.ruleset.clone(),
                dead,
            }
        });
    }

    pub fn evaluate(&self, flow: &Flow) -> Verdict {
        let state = self.state.load();
        let ctx = EvalContext::new(self.mode(), self.clock.now()).with_dead(&state.dead);
        matcher::evaluate(&state.ruleset, &ctx, flow)
    }
}

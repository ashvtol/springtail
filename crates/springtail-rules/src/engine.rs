//! The engine: rules, mode and clock behind one `evaluate` call.
//!
//! Rules and blocklists live behind `ArcSwap`s, so changing them never blocks an evaluation
//! in flight: the engine compiles a new index and swaps the pointer.

use crate::compiled::CompiledRules;
use crate::matcher::{self, EvalContext};
use crate::model::*;
use arc_swap::ArcSwap;
use springtail_core::blocklist::{DomainBlocklist, IpBlocklist};
use springtail_core::clock::Clock;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

/// A named IP + domain blocklist. Its entries act as deny rules below every user rule (R-RULES-11).
#[derive(Debug, Clone, Default)]
pub struct Blocklist {
    pub name: String,
    pub ips: IpBlocklist,
    pub domains: DomainBlocklist,
}

impl Blocklist {
    pub fn blocks(&self, flow: &Flow) -> bool {
        self.ips.contains(&flow.remote_ip)
            || flow
                .remote_host
                .as_deref()
                .is_some_and(|h| self.domains.blocks(h))
    }
}

struct State {
    ruleset: Arc<Ruleset>,
    compiled: Arc<CompiledRules>,
    /// "Until app quits" rules whose app has quit.
    dead: HashSet<RuleId>,
}

impl State {
    fn new(ruleset: Ruleset, dead: HashSet<RuleId>) -> Self {
        Self {
            compiled: Arc::new(CompiledRules::compile(&ruleset)),
            ruleset: Arc::new(ruleset),
            dead,
        }
    }
}

pub struct Engine {
    state: ArcSwap<State>,
    blocklists: ArcSwap<Vec<Blocklist>>,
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
            state: ArcSwap::from_pointee(State::new(ruleset, HashSet::new())),
            blocklists: ArcSwap::from_pointee(Vec::new()),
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
            State::new(
                ruleset.clone(),
                old.dead.intersection(&ids).copied().collect(),
            )
        });
    }

    pub fn ruleset(&self) -> Ruleset {
        Ruleset::clone(&self.state.load().ruleset)
    }

    /// Ends every "until app quits" rule that applies to `app` (R-RULES-06).
    pub fn app_quit(&self, app: &AppIdentity) {
        let state = self.state.load();
        let ending: Vec<RuleId> = state
            .ruleset
            .rules
            .iter()
            .filter(|r| r.lifetime == Lifetime::UntilAppQuits)
            .filter(|r| matcher::process_matches(&r.process, app, &state.ruleset.groups))
            .map(|r| r.id)
            .collect();
        if ending.is_empty() {
            return;
        }
        self.state.rcu(|old| {
            let mut dead = old.dead.clone();
            dead.extend(ending.iter().copied());
            // Same rules, so the compiled index is shared rather than rebuilt.
            State {
                ruleset: old.ruleset.clone(),
                compiled: old.compiled.clone(),
                dead,
            }
        });
    }

    pub fn set_blocklists(&self, lists: Vec<Blocklist>) {
        self.blocklists.store(Arc::new(lists));
    }

    pub fn evaluate(&self, flow: &Flow) -> Verdict {
        let state = self.state.load();
        let ctx = EvalContext::new(self.mode(), self.clock.now()).with_dead(&state.dead);
        let verdict = state.compiled.evaluate(&ctx, flow);
        if verdict.decided_by != DecidedBy::Default {
            return verdict;
        }
        if let Some(list) = self.blocklists.load().iter().find(|b| b.blocks(flow)) {
            return Verdict {
                outcome: Outcome::Deny,
                decided_by: DecidedBy::Blocklist(list.name.clone()),
            };
        }
        verdict
    }
}

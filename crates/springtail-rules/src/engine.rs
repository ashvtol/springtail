//! The engine: rules, mode and clock behind one `evaluate` call.
//!
//! Rules and blocklists live behind `ArcSwap`s, so changing them never blocks an evaluation
//! in flight: the engine compiles a new index and swaps the pointer.

use crate::compiled::CompiledRules;
use crate::matcher::{self, EvalContext};
use crate::model::*;
use arc_swap::ArcSwap;
use serde::{Deserialize, Serialize};
use springtail_core::blocklist::{DomainBlocklist, IpBlocklist};
use springtail_core::clock::Clock;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

/// How often a rule has decided a verdict (R-RULES-07).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleStats {
    pub hits: u64,
    pub last_hit: Option<Timestamp>,
    /// When the engine first saw the rule; "unused" is measured from here if it never hit.
    pub since: Timestamp,
}

const NEVER: u64 = u64::MAX;

/// Lock-free counters for one rule. Shared between rebuilt states so counts carry over.
#[derive(Debug)]
struct HitCell {
    hits: AtomicU64,
    last_hit: AtomicU64,
    since: AtomicU64,
}

impl HitCell {
    fn new(since: Timestamp) -> Self {
        Self {
            hits: AtomicU64::new(0),
            last_hit: AtomicU64::new(NEVER),
            since: AtomicU64::new(since.0),
        }
    }

    fn record(&self, now: Timestamp) {
        self.hits.fetch_add(1, Ordering::Relaxed);
        self.last_hit.store(now.0, Ordering::Relaxed);
    }

    fn get(&self) -> RuleStats {
        let last = self.last_hit.load(Ordering::Relaxed);
        RuleStats {
            hits: self.hits.load(Ordering::Relaxed),
            last_hit: (last != NEVER).then_some(Timestamp(last)),
            since: Timestamp(self.since.load(Ordering::Relaxed)),
        }
    }

    fn set(&self, s: &RuleStats) {
        self.hits.store(s.hits, Ordering::Relaxed);
        self.last_hit
            .store(s.last_hit.map_or(NEVER, |t| t.0), Ordering::Relaxed);
        self.since.store(s.since.0, Ordering::Relaxed);
    }
}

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
    /// Counters for every rule in `ruleset`.
    cells: Arc<HashMap<RuleId, Arc<HitCell>>>,
    /// The same counters, in `compiled.rules()` order, for the hot path.
    slots: Arc<Vec<Arc<HitCell>>>,
}

impl State {
    /// Compiles `ruleset`, reusing counters from `old` for rules that are still there.
    fn new(
        ruleset: Ruleset,
        dead: HashSet<RuleId>,
        old: Option<&HashMap<RuleId, Arc<HitCell>>>,
        now: Timestamp,
    ) -> Self {
        let cells: HashMap<RuleId, Arc<HitCell>> = ruleset
            .rules
            .iter()
            .map(|r| {
                let cell = old
                    .and_then(|o| o.get(&r.id).cloned())
                    .unwrap_or_else(|| Arc::new(HitCell::new(now)));
                (r.id, cell)
            })
            .collect();
        let compiled = CompiledRules::compile(&ruleset);
        let slots = compiled
            .rules()
            .iter()
            .map(|r| cells[&r.id].clone())
            .collect();
        Self {
            compiled: Arc::new(compiled),
            ruleset: Arc::new(ruleset),
            dead,
            cells: Arc::new(cells),
            slots: Arc::new(slots),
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
            state: ArcSwap::from_pointee(State::new(ruleset, HashSet::new(), None, clock.now())),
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
        let now = self.clock.now();
        self.state.rcu(|old| {
            let ids: HashSet<RuleId> = ruleset.rules.iter().map(|r| r.id).collect();
            State::new(
                ruleset.clone(),
                old.dead.intersection(&ids).copied().collect(),
                Some(&old.cells),
                now,
            )
        });
    }

    /// Hit counts for one rule, or `None` if the rule isn't loaded (R-RULES-07).
    pub fn stats(&self, id: RuleId) -> Option<RuleStats> {
        self.state.load().cells.get(&id).map(|c| c.get())
    }

    pub fn all_stats(&self) -> HashMap<RuleId, RuleStats> {
        self.state
            .load()
            .cells
            .iter()
            .map(|(id, c)| (*id, c.get()))
            .collect()
    }

    /// Loads saved counts (from a previous run) for rules that are loaded now.
    pub fn restore_stats(&self, saved: &HashMap<RuleId, RuleStats>) {
        let state = self.state.load();
        for (id, s) in saved {
            if let Some(cell) = state.cells.get(id) {
                cell.set(s);
            }
        }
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
                cells: old.cells.clone(),
                slots: old.slots.clone(),
            }
        });
    }

    pub fn set_blocklists(&self, lists: Vec<Blocklist>) {
        self.blocklists.store(Arc::new(lists));
    }

    pub fn evaluate(&self, flow: &Flow) -> Verdict {
        let state = self.state.load();
        let now = self.clock.now();
        let ctx = EvalContext::new(self.mode(), now).with_dead(&state.dead);
        if let Some(i) = state.compiled.best_index(&ctx, flow) {
            state.slots[i].record(now);
            let rule = &state.compiled.rules()[i];
            return Verdict {
                outcome: rule.action.into(),
                decided_by: DecidedBy::Rule(rule.id),
            };
        }
        if let Some(list) = self.blocklists.load().iter().find(|b| b.blocks(flow)) {
            return Verdict {
                outcome: Outcome::Deny,
                decided_by: DecidedBy::Blocklist(list.name.clone()),
            };
        }
        ctx.default_verdict()
    }
}

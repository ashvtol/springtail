//! Rules compiled into lookup indexes, so a flow only checks rules that could match (R-RULES-08).
//!
//! Each rule is filed under its remote (host, domain suffix, IP, CIDR prefix, local network or
//! any). The any-remote and local-network buckets are also split by process, since those are
//! the ones that grow with the number of apps. A lookup gathers the candidate rules and runs
//! the reference matcher's checks on just those, so the result is the same by construction;
//! `r_rules_08_compiled_equals_naive` checks it.

use crate::matcher::{self, EvalContext, Specificity};
use crate::model::*;
use ipnet::IpNet;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::net::IpAddr;

type Idx = u32;
type Key = (Specificity, bool, Reverse<RuleId>);

/// Rules split by the process they name, for buckets that hold many rules.
#[derive(Debug, Default)]
struct ByProcess {
    path: HashMap<String, Vec<Idx>>,
    signing_id: HashMap<String, Vec<Idx>>,
    /// `Any` and group rules.
    other: Vec<Idx>,
}

impl ByProcess {
    fn insert(&mut self, process: &Process, i: Idx) {
        match process {
            Process::Path(p) => self.path.entry(p.clone()).or_default().push(i),
            Process::Signed { signing_id, .. } => {
                self.signing_id
                    .entry(signing_id.clone())
                    .or_default()
                    .push(i);
            }
            Process::Any | Process::Group(_) => self.other.push(i),
        }
    }

    fn candidates<'a>(&'a self, app: &AppIdentity) -> impl Iterator<Item = Idx> + 'a {
        let by_path = self.path.get(&app.path);
        let by_sig = app.signing_id.as_ref().and_then(|s| self.signing_id.get(s));
        by_path
            .into_iter()
            .chain(by_sig)
            .flatten()
            .chain(self.other.iter())
            .copied()
    }
}

#[derive(Debug, Default)]
pub struct CompiledRules {
    rules: Vec<Rule>,
    keys: Vec<Key>,
    groups: BTreeMap<String, Vec<Process>>,
    any: ByProcess,
    local: ByProcess,
    hosts: HashMap<String, Vec<Idx>>,
    domains: HashMap<String, Vec<Idx>>,
    ips: HashMap<IpAddr, Vec<Idx>>,
    cidrs: HashMap<IpNet, Vec<Idx>>,
    /// Prefix lengths present in `cidrs`, longest first, per address family.
    v4_lens: Vec<u8>,
    v6_lens: Vec<u8>,
}

impl CompiledRules {
    /// Builds the indexes. Disabled rules are left out entirely.
    pub fn compile(set: &Ruleset) -> Self {
        let mut c = CompiledRules {
            groups: set.groups.clone(),
            ..Self::default()
        };
        let mut v4 = BTreeSet::new();
        let mut v6 = BTreeSet::new();
        for rule in set.rules.iter().filter(|r| r.enabled) {
            let i = c.rules.len() as Idx;
            match &rule.remote {
                Remote::Any => c.any.insert(&rule.process, i),
                Remote::LocalNetwork => c.local.insert(&rule.process, i),
                Remote::Host(h) => c
                    .hosts
                    .entry(matcher::normalize_host(h))
                    .or_default()
                    .push(i),
                Remote::Domain(d) => c
                    .domains
                    .entry(matcher::normalize_host(d))
                    .or_default()
                    .push(i),
                Remote::Ip(ip) => c.ips.entry(*ip).or_default().push(i),
                Remote::Cidr(net) => {
                    let net = net.trunc();
                    match net {
                        IpNet::V4(_) => v4.insert(net.prefix_len()),
                        IpNet::V6(_) => v6.insert(net.prefix_len()),
                    };
                    c.cidrs.entry(net).or_default().push(i);
                }
            }
            c.keys.push(matcher::precedence(rule));
            c.rules.push(rule.clone());
        }
        c.v4_lens = v4.into_iter().rev().collect();
        c.v6_lens = v6.into_iter().rev().collect();
        c
    }

    pub fn len(&self) -> usize {
        self.rules.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    pub fn rules(&self) -> &[Rule] {
        &self.rules
    }

    /// Index (into [`CompiledRules::rules`]) of the best matching rule.
    pub fn best_index(&self, ctx: &EvalContext<'_>, flow: &Flow) -> Option<usize> {
        let mut best: Option<Idx> = None;
        let mut consider = |i: Idx| {
            if best.is_some_and(|b| self.keys[b as usize] >= self.keys[i as usize]) {
                return;
            }
            let r = &self.rules[i as usize];
            if matcher::alive(r, ctx)
                && matcher::shape_matches(r, flow)
                && matcher::process_matches(&r.process, &flow.app, &self.groups)
            {
                best = Some(i);
            }
        };

        self.any.candidates(&flow.app).for_each(&mut consider);
        if matcher::is_local_network(&flow.remote_ip) {
            self.local.candidates(&flow.app).for_each(&mut consider);
        }
        if let Some(v) = self.ips.get(&flow.remote_ip) {
            v.iter().copied().for_each(&mut consider);
        }
        if !self.cidrs.is_empty() {
            let lens = match flow.remote_ip {
                IpAddr::V4(_) => &self.v4_lens,
                IpAddr::V6(_) => &self.v6_lens,
            };
            for &len in lens {
                if let Ok(net) = IpNet::new(flow.remote_ip, len)
                    && let Some(v) = self.cidrs.get(&net.trunc())
                {
                    v.iter().copied().for_each(&mut consider);
                }
            }
        }
        if let Some(host) = flow.remote_host.as_deref() {
            let host = matcher::normalize_host(host);
            if let Some(v) = self.hosts.get(&host) {
                v.iter().copied().for_each(&mut consider);
            }
            if !self.domains.is_empty() {
                let mut suffix = host.as_str();
                loop {
                    if let Some(v) = self.domains.get(suffix) {
                        v.iter().copied().for_each(&mut consider);
                    }
                    match suffix.split_once('.') {
                        Some((_, rest)) => suffix = rest,
                        None => break,
                    }
                }
            }
        }
        best.map(|i| i as usize)
    }

    /// Same contract as [`matcher::evaluate`].
    pub fn evaluate(&self, ctx: &EvalContext<'_>, flow: &Flow) -> Verdict {
        match self.best_index(ctx, flow) {
            Some(i) => Verdict {
                outcome: self.rules[i].action.into(),
                decided_by: DecidedBy::Rule(self.rules[i].id),
            },
            None => ctx.default_verdict(),
        }
    }
}

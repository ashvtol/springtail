//! `RulesViewModel`: the rule library as the Rules window shows and edits it. Plain Rust,
//! no GPUI. Every edit is saved at once (R-RUI-02) and can be undone (R-RUI-04).

use springtail_rules::analysis::redundant;
use springtail_rules::library::{GroupId, Library, LibraryError, LibraryFile};
use springtail_rules::model::{
    Action, Direction, Ports, Process, Protocol, Remote, Rule, RuleId, Timestamp,
};
use std::collections::HashSet;

/// "Recently changed" means within this long.
pub const RECENT_MS: u64 = 7 * 86_400_000;

/// Which rules the table shows, from the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    All,
    Group(GroupId),
}

/// The search field's quick filters (R-RUI-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickFilter {
    RecentlyChanged,
    Deny,
    Disabled,
    Redundant,
}

impl QuickFilter {
    pub const ALL: [QuickFilter; 4] = [
        Self::RecentlyChanged,
        Self::Deny,
        Self::Disabled,
        Self::Redundant,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::RecentlyChanged => "Recently Changed",
            Self::Deny => "Deny Rules",
            Self::Disabled => "Disabled",
            Self::Redundant => "Redundant",
        }
    }
}

/// One row of the rules table, as text (R-RUI-01).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRow {
    pub id: RuleId,
    pub group: GroupId,
    pub group_name: String,
    pub action: Action,
    pub enabled: bool,
    /// From a subscription: shown, not editable.
    pub read_only: bool,
    pub process: String,
    pub remote: String,
    pub port_protocol: String,
    pub note: Option<String>,
}

/// One undoable step, holding what's needed to apply it either way.
#[derive(Debug, Clone)]
enum Edit {
    /// A rule went in at `index` of `group`.
    Insert {
        group: GroupId,
        index: usize,
        rule: Rule,
    },
    /// A rule came out of `index` of `group`.
    Remove {
        group: GroupId,
        index: usize,
        rule: Rule,
    },
    Replace {
        before: Rule,
        after: Rule,
    },
}

pub struct RulesViewModel {
    lib: Library,
    file: Option<LibraryFile>,
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    now: Timestamp,
    scope: Scope,
    query: String,
    filter: Option<QuickFilter>,
    selected: Option<RuleId>,
    /// Why the last save failed, until one succeeds.
    save_error: Option<String>,
}

impl RulesViewModel {
    pub fn new(lib: Library, file: Option<LibraryFile>) -> Self {
        Self {
            lib,
            file,
            undo: Vec::new(),
            redo: Vec::new(),
            now: Timestamp::default(),
            scope: Scope::All,
            query: String::new(),
            filter: None,
            selected: None,
            save_error: None,
        }
    }

    pub fn library(&self) -> &Library {
        &self.lib
    }

    /// Direct access for tests and for changes that aren't rule edits yet.
    #[doc(hidden)]
    pub fn library_mut_for_test(&mut self) -> &mut Library {
        &mut self.lib
    }

    pub fn set_now(&mut self, now: Timestamp) {
        self.now = now;
    }

    pub fn save_error(&self) -> Option<&str> {
        self.save_error.as_deref()
    }

    fn save(&mut self) {
        let Some(file) = &self.file else { return };
        self.save_error = file.save(&self.lib).err().map(|e| e.to_string());
    }

    // ---- view state ----

    pub fn scope(&self) -> Scope {
        self.scope
    }

    pub fn set_scope(&mut self, scope: Scope) {
        self.scope = scope;
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn set_query(&mut self, q: &str) {
        self.query = q.to_owned();
    }

    pub fn filter(&self) -> Option<QuickFilter> {
        self.filter
    }

    pub fn set_filter(&mut self, f: Option<QuickFilter>) {
        self.filter = f;
    }

    pub fn selected(&self) -> Option<RuleId> {
        self.selected.filter(|id| self.lib.rule(*id).is_some())
    }

    pub fn select(&mut self, id: Option<RuleId>) {
        self.selected = id;
    }

    /// The rules the table shows: in scope, passing the quick filter and the search.
    pub fn rows(&self) -> Vec<RuleRow> {
        let redundant: HashSet<RuleId> = if self.filter == Some(QuickFilter::Redundant) {
            redundant(&self.lib.effective().0)
                .into_iter()
                .map(|r| r.rule)
                .collect()
        } else {
            HashSet::new()
        };
        let q = self.query.trim().to_lowercase();
        self.lib
            .rules()
            .filter(|(g, _)| match self.scope {
                Scope::All => true,
                Scope::Group(id) => g.id == id,
            })
            .filter(|(_, r)| match self.filter {
                None => true,
                Some(QuickFilter::Deny) => r.action == Action::Deny,
                Some(QuickFilter::Disabled) => !r.enabled,
                Some(QuickFilter::Redundant) => redundant.contains(&r.id),
                Some(QuickFilter::RecentlyChanged) => self
                    .lib
                    .changed_at(r.id)
                    .is_some_and(|t| self.now.saturating_sub(t) <= RECENT_MS),
            })
            .map(|(g, r)| RuleRow {
                id: r.id,
                group: g.id,
                group_name: g.name.clone(),
                action: r.action,
                enabled: r.enabled,
                read_only: !g.is_local(),
                process: process_text(&r.process),
                remote: remote_text(&r.remote),
                port_protocol: port_protocol_text(r),
                note: r.note.clone(),
            })
            .filter(|row| q.is_empty() || row_matches(row, &q))
            .collect()
    }

    // ---- edits ----

    fn apply(&mut self, edit: &Edit, forward: bool) -> Result<(), LibraryError> {
        match (edit, forward) {
            (Edit::Insert { group, index, rule }, true)
            | (Edit::Remove { group, index, rule }, false) => {
                self.lib.insert_rule(*group, *index, rule.clone())
            }
            (Edit::Insert { rule, .. }, false) | (Edit::Remove { rule, .. }, true) => {
                self.lib.remove_rule(rule.id).map(|_| ())
            }
            (Edit::Replace { after, .. }, true) => self.lib.replace_rule(after.clone()).map(|_| ()),
            (Edit::Replace { before, .. }, false) => {
                self.lib.replace_rule(before.clone()).map(|_| ())
            }
        }
    }

    /// Records a done edit: marks the rule changed, clears redo, saves.
    fn done(&mut self, edit: Edit) {
        let id = match &edit {
            Edit::Insert { rule, .. } | Edit::Remove { rule, .. } => rule.id,
            Edit::Replace { after, .. } => after.id,
        };
        if !matches!(edit, Edit::Remove { .. }) {
            self.lib.mark_changed(id, self.now);
        }
        self.undo.push(edit);
        self.redo.clear();
        self.save();
    }

    /// Adds `rule` at the end of `group` under a fresh ID and selects it.
    pub fn create(&mut self, group: GroupId, rule: Rule) -> Result<RuleId, LibraryError> {
        let id = self.lib.add_rule(group, rule)?;
        let g = self.lib.group(group).ok_or(LibraryError::NoGroup)?;
        let index = g.rules.len() - 1;
        let rule = g.rules[index].clone();
        self.done(Edit::Insert { group, index, rule });
        self.selected = Some(id);
        Ok(id)
    }

    /// Replaces the rule with the same ID.
    pub fn update(&mut self, rule: Rule) -> Result<(), LibraryError> {
        let after = rule.clone();
        let before = self.lib.replace_rule(rule)?;
        if before != after {
            self.done(Edit::Replace { before, after });
        }
        Ok(())
    }

    /// A copy of the rule, right after it, under a fresh ID; the copy is selected.
    pub fn duplicate(&mut self, id: RuleId) -> Result<RuleId, LibraryError> {
        let group = self.lib.group_of(id).ok_or(LibraryError::NoRule)?;
        let g = self.lib.group(group).ok_or(LibraryError::NoGroup)?;
        let index = g
            .rules
            .iter()
            .position(|r| r.id == id)
            .ok_or(LibraryError::NoRule)?
            + 1;
        let mut rule = g.rules[index - 1].clone();
        rule.id = self.lib.next_rule_id();
        self.lib.insert_rule(group, index, rule.clone())?;
        let new = rule.id;
        self.done(Edit::Insert { group, index, rule });
        self.selected = Some(new);
        Ok(new)
    }

    pub fn set_enabled(&mut self, id: RuleId, on: bool) -> Result<(), LibraryError> {
        let mut rule = self.lib.rule(id).ok_or(LibraryError::NoRule)?.clone();
        rule.enabled = on;
        self.update(rule)
    }

    pub fn delete(&mut self, id: RuleId) -> Result<(), LibraryError> {
        let (group, index, rule) = self.lib.remove_rule(id)?;
        self.done(Edit::Remove { group, index, rule });
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Undoes the last edit. Returns false when there is nothing to undo.
    pub fn undo(&mut self) -> bool {
        let Some(edit) = self.undo.pop() else {
            return false;
        };
        if let Err(e) = self.apply(&edit, false) {
            // The library changed underneath (e.g. a group was removed): drop the history.
            log::warn!("can't undo: {e}");
            self.undo.clear();
            return false;
        }
        self.redo.push(edit);
        self.save();
        true
    }

    /// Redoes the last undone edit. Returns false when there is nothing to redo.
    pub fn redo(&mut self) -> bool {
        let Some(edit) = self.redo.pop() else {
            return false;
        };
        if let Err(e) = self.apply(&edit, true) {
            log::warn!("can't redo: {e}");
            self.redo.clear();
            return false;
        }
        self.undo.push(edit);
        self.save();
        true
    }
}

fn row_matches(row: &RuleRow, q: &str) -> bool {
    let action = match row.action {
        Action::Allow => "allow",
        Action::Deny => "deny",
    };
    [
        action,
        &row.group_name,
        &row.process,
        &row.remote,
        &row.port_protocol,
        row.note.as_deref().unwrap_or(""),
    ]
    .iter()
    .any(|s| s.to_lowercase().contains(q))
}

/// How the table shows a rule's process.
pub fn process_text(p: &Process) -> String {
    match p {
        Process::Any => "Any process".into(),
        Process::Signed { signing_id, .. } => signing_id.clone(),
        Process::Path(path) => path.clone(),
        Process::Group(g) => format!("Group: {g}"),
    }
}

/// How the table shows a rule's remote end; a domain rule covers its subdomains.
pub fn remote_text(r: &Remote) -> String {
    match r {
        Remote::Any => "Anywhere".into(),
        Remote::LocalNetwork => "Local network".into(),
        Remote::Host(h) => h.clone(),
        Remote::Domain(d) => format!("*.{d}"),
        Remote::Ip(ip) => ip.to_string(),
        Remote::Cidr(net) => net.to_string(),
    }
}

/// Port and protocol, plus the direction when it isn't outgoing.
pub fn port_protocol_text(r: &Rule) -> String {
    let port = match r.ports {
        Ports::Any => "Any port".to_owned(),
        Ports::Single(p) => p.to_string(),
        Ports::Range(a, b) => format!("{a}–{b}"),
    };
    let proto = match r.protocol {
        Protocol::Any => "",
        Protocol::Tcp => " · TCP",
        Protocol::Udp => " · UDP",
        Protocol::Icmp => " · ICMP",
    };
    let dir = match r.direction {
        Direction::Out => "",
        Direction::In => " · incoming",
        Direction::Both => " · both ways",
    };
    format!("{port}{proto}{dir}")
}

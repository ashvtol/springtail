//! `RulesViewModel`: the rule library as the Rules window shows and edits it. Plain Rust,
//! no GPUI. Every edit is saved at once (R-RUI-02) and can be undone (R-RUI-04).

use springtail_rules::analysis::redundant;
use springtail_rules::library::{
    BlocklistId, BlocklistSource, GroupId, GroupSource, Library, LibraryError, LibraryFile,
    ProfileId, Refresh, RemovedGroup,
};
use springtail_rules::model::{
    Action, Direction, Mode, Ports, Process, Protocol, Remote, Rule, RuleId, Timestamp,
};
use springtail_rules::sync::{self, Job, JobResult, Target};
use std::collections::HashSet;

/// "Recently changed" means within this long.
pub const RECENT_MS: u64 = 7 * 86_400_000;

/// Which rules the table shows, from the sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    All,
    Group(GroupId),
    /// The blocklists view instead of the rules table.
    Blocklists,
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

/// One blocklist in the blocklists view: a catalogue list (added or not) or a custom one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlocklistRow {
    /// The catalogue key, or `custom-<id>`.
    pub key: String,
    pub id: Option<BlocklistId>,
    pub name: String,
    /// Categories and licence, or the URL or file.
    pub detail: String,
    pub enabled: bool,
    /// "235,901 entries · 3 lines skipped · updated 2 h ago", "Downloading…", …
    pub status: String,
    pub error: Option<String>,
    /// Downloaded lists: how often they're checked.
    pub refresh: Option<Refresh>,
    pub removable: bool,
}

impl BlocklistRow {
    /// On, but no copy yet and nothing went wrong: waiting for its first download.
    pub fn entries_pending(&self) -> bool {
        self.status == "Downloading…"
    }
}

/// What the subscription panel shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionStatus {
    pub url: String,
    pub refresh: Refresh,
    pub rules: usize,
    pub updated: Option<String>,
    pub error: Option<String>,
}

/// "1,234,567".
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "just now", "5 min ago", "3 h ago", "2 days ago".
pub fn ago(now: Timestamp, then: Timestamp) -> String {
    let mins = now.saturating_sub(then) / 60_000;
    match mins {
        0 => "just now".into(),
        1..=59 => format!("{mins} min ago"),
        60..=1439 => format!("{} h ago", mins / 60),
        1440..=2879 => "1 day ago".into(),
        _ => format!("{} days ago", mins / 1440),
    }
}

fn https_url(url: &str) -> Result<String, String> {
    let u = url.trim();
    let rest = u.strip_prefix("https://").unwrap_or("");
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() || host.contains(' ') || !host.contains('.') {
        return Err("Enter an https:// address, such as https://example.com/list.txt.".into());
    }
    Ok(u.to_owned())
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
    /// A whole group was deleted.
    RemoveGroup(RemovedGroup),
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

    /// Shows all rules or one group's; a selected rule outside it is deselected.
    pub fn set_scope(&mut self, scope: Scope) {
        self.scope = scope;
        if let (Scope::Group(g), Some(id)) = (scope, self.selected)
            && self.lib.group_of(id) != Some(g)
        {
            self.selected = None;
        }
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
                Scope::All | Scope::Blocklists => true,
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

    /// A new local group, on in the active profile; the view moves to it.
    pub fn add_group(&mut self, name: &str) -> GroupId {
        let id = self.lib.add_group(name);
        self.set_scope(Scope::Group(id));
        self.save();
        id
    }

    pub fn rename_group(&mut self, id: GroupId, name: &str) {
        if self.lib.rename_group(id, name).is_ok() {
            self.save();
        }
    }

    /// Deletes a group and its rules; undoable.
    pub fn delete_group(&mut self, id: GroupId) {
        let Some(removed) = self.lib.take_group(id) else {
            return;
        };
        if self.scope == Scope::Group(id) {
            self.scope = Scope::All;
        }
        self.done(Edit::RemoveGroup(removed));
    }

    /// A new profile with the active one's groups, made active (R-PRF-01).
    pub fn add_profile(&mut self, name: &str) -> ProfileId {
        let mode = self.lib.active_profile().mode;
        let id = self.lib.add_profile(name, mode);
        let _ = self.lib.activate(id);
        self.save();
        id
    }

    pub fn activate_profile(&mut self, id: ProfileId) {
        if self.lib.activate(id).is_ok() {
            self.save();
        }
    }

    pub fn rename_profile(&mut self, id: ProfileId, name: &str) {
        if self.lib.rename_profile(id, name).is_ok() {
            self.save();
        }
    }

    /// The active profile's mode: what happens when no rule matches.
    pub fn set_mode(&mut self, mode: Mode) {
        let id = self.lib.active_profile().id;
        if self.lib.set_mode(id, mode).is_ok() {
            self.save();
        }
    }

    /// Deletes a profile that isn't active.
    pub fn delete_profile(&mut self, id: ProfileId) -> Result<(), LibraryError> {
        self.lib.remove_profile(id)?;
        self.save();
        Ok(())
    }

    // ---- subscriptions and blocklists ----

    /// Subscribes to an `.lsrules` URL (R-GRP-02): a read-only group named after the
    /// file, due for download at once, shown in the table.
    pub fn subscribe(&mut self, url: &str) -> Result<GroupId, String> {
        let url = https_url(url)?;
        let file = url.trim_end_matches('/').rsplit('/').next().unwrap_or("");
        let name = file
            .split('.')
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or("Subscription");
        let id = self.lib.add_subscription(name, &url);
        self.set_scope(Scope::Group(id));
        self.save();
        Ok(id)
    }

    pub fn subscription_status(&self, id: GroupId) -> Option<SubscriptionStatus> {
        let g = self.lib.group(id)?;
        let GroupSource::Subscription(d) = &g.source else {
            return None;
        };
        Some(SubscriptionStatus {
            url: d.url.clone(),
            refresh: d.refresh,
            rules: g.rules.len(),
            updated: d.fetched.map(|t| ago(self.now, t)),
            error: d.error.clone(),
        })
    }

    pub fn set_subscription_refresh(&mut self, id: GroupId, refresh: Refresh) {
        if let Some(GroupSource::Subscription(d)) = self.lib.group_mut(id).map(|g| &mut g.source) {
            d.refresh = refresh;
            self.save();
        }
    }

    /// Makes a subscription or blocklist due now (Refresh Now).
    pub fn refresh_now(&mut self, target: Target) {
        match target {
            Target::Group(id) => {
                if let Some(GroupSource::Subscription(d)) =
                    self.lib.group_mut(id).map(|g| &mut g.source)
                {
                    d.tried = None;
                }
            }
            Target::Blocklist(id) => {
                if let Some(b) = self.lib.blocklist_mut(id) {
                    b.read = None;
                    if let Some(d) = &mut b.download {
                        d.tried = None;
                    }
                }
            }
        }
        self.save();
    }

    /// What should be downloaded or read now.
    pub fn due_jobs(&self) -> Vec<Job> {
        sync::due_jobs(&self.lib, self.now)
    }

    /// Records finished downloads and saves.
    pub fn apply_results(&mut self, results: Vec<JobResult>) {
        for r in results {
            sync::apply(&mut self.lib, r, self.now);
        }
        self.save();
    }

    fn blocklist_id(&self, key: &str) -> Option<BlocklistId> {
        if let Some(n) = key.strip_prefix("custom-") {
            return n.parse().ok().map(BlocklistId);
        }
        self.lib
            .blocklists()
            .iter()
            .find(|b| b.source == BlocklistSource::Catalogue(key.to_owned()))
            .map(|b| b.id)
    }

    /// The catalogue, then the user's own lists (R-BLK-01).
    pub fn blocklist_rows(&self) -> Vec<BlocklistRow> {
        let mut rows = Vec::new();
        for c in sync::catalogue() {
            let entry = self
                .blocklist_id(&c.key)
                .and_then(|id| self.lib.blocklist(id));
            let detail = format!("{} · {}", c.categories.join(", "), c.licence);
            rows.push(match entry {
                Some(b) => self.row_for(b, c.key.clone(), detail, false),
                None => BlocklistRow {
                    key: c.key.clone(),
                    id: None,
                    name: c.name.clone(),
                    detail,
                    enabled: false,
                    status: format!("About {} entries", thousands(c.approx_entries)),
                    error: None,
                    refresh: None,
                    removable: false,
                },
            });
        }
        for b in self.lib.blocklists() {
            let detail = match &b.source {
                BlocklistSource::Catalogue(_) => continue,
                BlocklistSource::Url => b
                    .download
                    .as_ref()
                    .map(|d| d.url.clone())
                    .unwrap_or_default(),
                BlocklistSource::File(p) => p.display().to_string(),
            };
            rows.push(self.row_for(b, format!("custom-{}", b.id.0), detail, true));
        }
        rows
    }

    fn row_for(
        &self,
        b: &springtail_rules::library::BlocklistEntry,
        key: String,
        detail: String,
        removable: bool,
    ) -> BlocklistRow {
        let updated = b
            .download
            .as_ref()
            .and_then(|d| d.fetched)
            .or(b.read)
            .map(|t| ago(self.now, t));
        let status = match b.entries {
            None if b.enabled && b.error.is_none() => "Downloading…".to_owned(),
            None => "Not downloaded".to_owned(),
            Some(n) => {
                let mut s = format!("{} entries", thousands(n));
                if b.invalid_count > 0 {
                    let lines = if b.invalid_count == 1 {
                        "line"
                    } else {
                        "lines"
                    };
                    s.push_str(&format!(
                        " · {} {lines} skipped",
                        thousands(b.invalid_count)
                    ));
                }
                if let Some(u) = updated {
                    s.push_str(&format!(" · updated {u}"));
                }
                s
            }
        };
        BlocklistRow {
            key,
            id: Some(b.id),
            name: b.name.clone(),
            detail,
            enabled: b.enabled,
            status,
            error: b.error.clone(),
            refresh: b.download.as_ref().map(|d| d.refresh),
            removable,
        }
    }

    /// Switches a catalogue list on (adding it the first time) or off.
    pub fn set_catalogue_enabled(&mut self, key: &str, on: bool) {
        let id = match self.blocklist_id(key) {
            Some(id) => id,
            None if on => match sync::add_from_catalogue(&mut self.lib, key) {
                Some(id) => id,
                None => return,
            },
            None => return,
        };
        self.lib.set_blocklist_enabled(id, on);
        self.save();
    }

    pub fn set_blocklist_enabled_by_key(&mut self, key: &str, on: bool) {
        if key.starts_with("custom-") {
            if let Some(id) = self.blocklist_id(key) {
                self.lib.set_blocklist_enabled(id, on);
                self.save();
            }
        } else {
            self.set_catalogue_enabled(key, on);
        }
    }

    pub fn set_blocklist_refresh_by_key(&mut self, key: &str, refresh: Refresh) {
        if let Some(id) = self.blocklist_id(key) {
            self.lib.set_blocklist_refresh(id, refresh);
            self.save();
        }
    }

    /// Adds a list by https URL (R-BLK-04); returns its row key.
    pub fn add_blocklist_url(&mut self, url: &str) -> Result<String, String> {
        let url = https_url(url)?;
        let id = sync::add_custom_url(&mut self.lib, "", &url);
        self.save();
        Ok(format!("custom-{}", id.0))
    }

    /// Adds a list from a file on this Mac (R-BLK-04); returns its row key.
    pub fn add_blocklist_file(&mut self, path: &std::path::Path) -> String {
        let id = sync::add_custom_file(&mut self.lib, path);
        self.save();
        format!("custom-{}", id.0)
    }

    pub fn remove_blocklist(&mut self, key: &str) {
        if let Some(id) = self.blocklist_id(key) {
            self.lib.remove_blocklist(id);
            self.save();
        }
    }

    /// Switches a whole group on or off in the active profile (R-GRP-01). Saved, not
    /// undoable: it's a switch, and the checkbox shows its state.
    pub fn set_group_enabled(&mut self, id: GroupId, on: bool) {
        self.lib.set_group_enabled(id, on);
        self.save();
    }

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
            (Edit::RemoveGroup(r), true) => self
                .lib
                .take_group(r.group.id)
                .map(|_| ())
                .ok_or(LibraryError::NoGroup),
            (Edit::RemoveGroup(r), false) => {
                self.lib.restore_group(r.clone());
                Ok(())
            }
        }
    }

    /// Records a done edit: marks the rule changed, clears redo, saves.
    fn done(&mut self, edit: Edit) {
        match &edit {
            Edit::Insert { rule, .. } => self.lib.mark_changed(rule.id, self.now),
            Edit::Replace { after, .. } => self.lib.mark_changed(after.id, self.now),
            Edit::Remove { .. } | Edit::RemoveGroup(_) => {}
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
        Process::Signed {
            signing_id,
            team_id: None,
        } => signing_id.clone(),
        Process::Signed {
            signing_id,
            team_id: Some(team),
        } => format!("{signing_id}@{team}"),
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

pub fn port_text(p: Ports) -> String {
    match p {
        Ports::Any => "Any port".to_owned(),
        Ports::Single(p) => p.to_string(),
        Ports::Range(a, b) => format!("{a}–{b}"),
    }
}

/// Port and protocol, plus the direction when it isn't outgoing.
pub fn port_protocol_text(r: &Rule) -> String {
    let port = port_text(r.ports);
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

// ---- the editor's text fields ----

fn is_name(s: &str, extra: &[char]) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.' || extra.contains(&c))
}

fn is_host(h: &str) -> bool {
    is_name(h, &['_']) && h.split('.').all(|label| !label.is_empty()) && h.contains('.')
}

/// The remote field: a host name, `*.domain` (with its subdomains), an IP address, a
/// CIDR range, "local network" or "anywhere".
pub fn parse_remote_input(text: &str) -> Result<Remote, String> {
    let t = text.trim().to_lowercase();
    if t.is_empty() || t == "any" || t == "anywhere" {
        return Ok(Remote::Any);
    }
    if t == "local" || t == "local network" {
        return Ok(Remote::LocalNetwork);
    }
    if let Ok(ip) = t.parse() {
        return Ok(Remote::Ip(ip));
    }
    if let Ok(net) = t.parse::<ipnet::IpNet>() {
        return Ok(Remote::Cidr(net.trunc()));
    }
    if let Some(d) = t.strip_prefix("*.")
        && is_host(d)
    {
        return Ok(Remote::Domain(d.to_owned()));
    }
    if is_host(&t) {
        return Ok(Remote::Host(t));
    }
    Err(
        "Enter a host name such as example.com, *.example.com for a domain and its \
         subdomains, an IP address or range such as 10.0.0.0/8, or Anywhere."
            .into(),
    )
}

/// The process field: a code-signing ID (optionally `id@TEAMID`), a path starting with
/// `/`, `group:<name>`, or "any".
pub fn parse_process_input(text: &str) -> Result<Process, String> {
    let t = text.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("any") || t.eq_ignore_ascii_case("any process") {
        return Ok(Process::Any);
    }
    if t.starts_with('/') {
        return Ok(Process::Path(t.to_owned()));
    }
    if let Some(g) = t
        .get(..6)
        .filter(|p| p.eq_ignore_ascii_case("group:"))
        .map(|_| &t[6..])
    {
        let g = g.trim();
        if !g.is_empty() {
            return Ok(Process::Group(g.to_owned()));
        }
    }
    let (id, team) = match t.split_once('@') {
        Some((id, team)) => (id, Some(team)),
        None => (t, None),
    };
    if is_name(id, &['_']) && team.is_none_or(|t| is_name(t, &[])) {
        return Ok(Process::Signed {
            signing_id: id.to_owned(),
            team_id: team.map(str::to_owned),
        });
    }
    Err(
        "Enter an app's signing ID such as com.apple.Safari (add @TEAMID to require its \
         team), a program path starting with /, or Any process."
            .into(),
    )
}

/// The port field: one port, a range such as 8000-8080, or "any".
pub fn parse_ports_input(text: &str) -> Result<Ports, String> {
    let t = text.trim();
    let bad = || "Enter a port from 1 to 65535, a range such as 8000-8080, or Any port.".to_owned();
    if t.is_empty() || t.eq_ignore_ascii_case("any") || t.eq_ignore_ascii_case("any port") {
        return Ok(Ports::Any);
    }
    let port = |s: &str| s.trim().parse::<u16>().ok().filter(|p| *p > 0);
    match t.split_once(['-', '–']) {
        Some((a, b)) => match (port(a), port(b)) {
            (Some(a), Some(b)) if a <= b => Ok(Ports::Range(a, b)),
            _ => Err(bad()),
        },
        None => port(t).map(Ports::Single).ok_or_else(bad),
    }
}

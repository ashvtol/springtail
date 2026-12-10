//! The rule library (spec 005): every rule the user has, in groups, plus profiles that
//! choose which groups are on and the mode (R-GRP-01, R-PRF-01).
//!
//! The engine never sees groups or profiles: [`Library::effective`] flattens the active
//! profile's groups into the `Ruleset` and `Mode` it runs. Kept in this crate because
//! the filter extension will load the same file.

use crate::model::{Mode, Process, Rule, RuleId, Ruleset, Timestamp};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct GroupId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProfileId(pub u64);

/// How often something downloaded is fetched again (R-GRP-02, R-BLK-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refresh {
    Hourly,
    #[default]
    Daily,
    Weekly,
}

impl Refresh {
    pub fn seconds(self) -> u64 {
        match self {
            Self::Hourly => 3_600,
            Self::Daily => 86_400,
            Self::Weekly => 7 * 86_400,
        }
    }
}

/// Where a downloaded file came from and how the last download went.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Download {
    pub url: String,
    #[serde(default)]
    pub refresh: Refresh,
    /// When the last good copy was fetched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched: Option<Timestamp>,
    /// When a download was last tried, good or not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tried: Option<Timestamp>,
    /// Why the last try failed; cleared by a good one (R-GRP-03).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// HTTP validators for conditional requests (R-BLK-03).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_modified: Option<String>,
}

impl Download {
    pub fn new(url: &str) -> Self {
        Self {
            url: url.to_owned(),
            ..Self::default()
        }
    }

    /// Whether it's time to fetch again: never tried, or a refresh period since the
    /// last try.
    pub fn due(&self, now: Timestamp) -> bool {
        self.tried
            .is_none_or(|t| now.saturating_sub(t) >= self.refresh.seconds() * 1_000)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BlocklistId(pub u64);

/// What a blocklist's lines name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlocklistFormat {
    /// Hosts files, plain domain lists, AdGuard `||domain^` lines.
    Domains,
    /// IP addresses and CIDR ranges.
    Ips,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlocklistSource {
    /// From the built-in catalogue, by key.
    Catalogue(String),
    /// A URL the user added.
    Url,
    /// A file on this Mac, read again on each refresh.
    File(PathBuf),
}

/// A line of a blocklist that couldn't be read (R-BLK-02).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BadLine {
    pub line: usize,
    pub text: String,
}

/// A blocklist the user has added, and how its last download went (R-BLK-02..04).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlocklistEntry {
    pub id: BlocklistId,
    pub name: String,
    pub source: BlocklistSource,
    /// For downloaded lists: URL, schedule and HTTP validators.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download: Option<Download>,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licence: Option<String>,
    /// Known once a copy has been read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<BlocklistFormat>,
    /// Entries in the kept copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entries: Option<usize>,
    /// The first invalid lines of the kept copy (at most [`BlocklistEntry::MAX_BAD_LINES`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invalid: Vec<BadLine>,
    #[serde(default)]
    pub invalid_count: usize,
    /// Why the last refresh failed (files: why they couldn't be read).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Files: when the copy was last read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read: Option<Timestamp>,
}

impl BlocklistEntry {
    pub const MAX_BAD_LINES: usize = 100;

    /// The file name of the kept copy.
    pub fn copy_name(&self) -> String {
        format!("blocklist-{}.txt", self.id.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupSource {
    /// The user's own rules, editable.
    Local,
    /// Rules from a subscribed `.lsrules` URL, read-only (R-GRP-02).
    Subscription(Download),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleGroup {
    pub id: GroupId,
    pub name: String,
    pub source: GroupSource,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

impl RuleGroup {
    pub fn is_local(&self) -> bool {
        self.source == GroupSource::Local
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    pub id: ProfileId,
    pub name: String,
    pub mode: Mode,
    /// The groups switched on in this profile.
    pub groups: BTreeSet<GroupId>,
}

/// A removed group with what's needed to put it back exactly (undo).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedGroup {
    pub index: usize,
    pub group: RuleGroup,
    /// The profiles it was switched on in.
    pub in_profiles: Vec<ProfileId>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LibraryError {
    #[error("there is no such group")]
    NoGroup,
    #[error("there is no such rule")]
    NoRule,
    #[error("there is no such profile")]
    NoProfile,
    #[error("“{0}” is a subscription; its rules can't be edited")]
    ReadOnly(String),
    #[error("the active profile can't be removed")]
    ActiveProfile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library {
    groups: Vec<RuleGroup>,
    profiles: Vec<Profile>,
    active: ProfileId,
    /// Named sets of processes rules can refer to (`Process::Group`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    app_groups: BTreeMap<String, Vec<Process>>,
    /// When each rule was last created or edited (the "recently changed" filter).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    changed: BTreeMap<RuleId, Timestamp>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    blocklists: Vec<BlocklistEntry>,
}

impl Default for Library {
    /// One local group, "My Rules", in one profile, "Default", in Alert mode.
    fn default() -> Self {
        Self {
            groups: vec![RuleGroup {
                id: GroupId(1),
                name: "My Rules".into(),
                source: GroupSource::Local,
                rules: Vec::new(),
            }],
            profiles: vec![Profile {
                id: ProfileId(1),
                name: "Default".into(),
                mode: Mode::Alert,
                groups: BTreeSet::from([GroupId(1)]),
            }],
            active: ProfileId(1),
            app_groups: BTreeMap::new(),
            changed: BTreeMap::new(),
            blocklists: Vec::new(),
        }
    }
}

impl Library {
    // ---- groups ----

    pub fn groups(&self) -> &[RuleGroup] {
        &self.groups
    }

    pub fn group(&self, id: GroupId) -> Option<&RuleGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn group_mut(&mut self, id: GroupId) -> Option<&mut RuleGroup> {
        self.groups.iter_mut().find(|g| g.id == id)
    }

    fn next_group_id(&self) -> GroupId {
        GroupId(self.groups.iter().map(|g| g.id.0).max().unwrap_or(0) + 1)
    }

    fn insert_group(&mut self, name: &str, source: GroupSource) -> GroupId {
        let id = self.next_group_id();
        self.groups.push(RuleGroup {
            id,
            name: name.to_owned(),
            source,
            rules: Vec::new(),
        });
        // A new group starts on in the active profile.
        if let Some(p) = self.profile_mut(self.active) {
            p.groups.insert(id);
        }
        id
    }

    /// A new, empty local group, switched on in the active profile.
    pub fn add_group(&mut self, name: &str) -> GroupId {
        self.insert_group(name, GroupSource::Local)
    }

    /// A subscription to an `.lsrules` URL; its rules arrive with the first download.
    pub fn add_subscription(&mut self, name: &str, url: &str) -> GroupId {
        self.insert_group(name, GroupSource::Subscription(Download::new(url)))
    }

    /// Removes a group and its rules, and takes it out of every profile.
    pub fn remove_group(&mut self, id: GroupId) -> Option<RuleGroup> {
        let i = self.groups.iter().position(|g| g.id == id)?;
        for p in &mut self.profiles {
            p.groups.remove(&id);
        }
        Some(self.groups.remove(i))
    }

    /// Removes a group, keeping what [`Library::restore_group`] needs to undo it.
    pub fn take_group(&mut self, id: GroupId) -> Option<RemovedGroup> {
        let index = self.groups.iter().position(|g| g.id == id)?;
        let in_profiles = self
            .profiles
            .iter()
            .filter(|p| p.groups.contains(&id))
            .map(|p| p.id)
            .collect();
        let group = self.remove_group(id)?;
        Some(RemovedGroup {
            index,
            group,
            in_profiles,
        })
    }

    /// Puts back a group from [`Library::take_group`].
    pub fn restore_group(&mut self, removed: RemovedGroup) {
        let id = removed.group.id;
        let at = removed.index.min(self.groups.len());
        self.groups.insert(at, removed.group);
        for p in &mut self.profiles {
            if removed.in_profiles.contains(&p.id) {
                p.groups.insert(id);
            }
        }
    }

    pub fn rename_group(&mut self, id: GroupId, name: &str) -> Result<(), LibraryError> {
        self.group_mut(id).ok_or(LibraryError::NoGroup)?.name = name.to_owned();
        Ok(())
    }

    /// Whether the group is on in the active profile.
    pub fn group_enabled(&self, id: GroupId) -> bool {
        self.active_profile().groups.contains(&id)
    }

    /// Switches a whole group on or off in the active profile (R-GRP-01).
    pub fn set_group_enabled(&mut self, id: GroupId, on: bool) {
        if self.group(id).is_none() {
            return;
        }
        if let Some(p) = self.profile_mut(self.active) {
            if on {
                p.groups.insert(id);
            } else {
                p.groups.remove(&id);
            }
        }
    }

    // ---- rules ----

    /// Every rule with the group it belongs to, in group order.
    pub fn rules(&self) -> impl Iterator<Item = (&RuleGroup, &Rule)> {
        self.groups
            .iter()
            .flat_map(|g| g.rules.iter().map(move |r| (g, r)))
    }

    pub fn rule(&self, id: RuleId) -> Option<&Rule> {
        self.rules().find(|(_, r)| r.id == id).map(|(_, r)| r)
    }

    pub fn group_of(&self, id: RuleId) -> Option<GroupId> {
        self.rules().find(|(_, r)| r.id == id).map(|(g, _)| g.id)
    }

    /// One more than the highest rule ID in any group.
    pub fn next_rule_id(&self) -> RuleId {
        RuleId(self.rules().map(|(_, r)| r.id.0).max().unwrap_or(0) + 1)
    }

    fn local_group_mut(&mut self, id: GroupId) -> Result<&mut RuleGroup, LibraryError> {
        let g = self.group_mut(id).ok_or(LibraryError::NoGroup)?;
        if !g.is_local() {
            return Err(LibraryError::ReadOnly(g.name.clone()));
        }
        Ok(g)
    }

    /// Adds `rule` to the end of a local group under a fresh ID, which it returns.
    pub fn add_rule(&mut self, group: GroupId, mut rule: Rule) -> Result<RuleId, LibraryError> {
        rule.id = self.next_rule_id();
        let id = rule.id;
        self.local_group_mut(group)?.rules.push(rule);
        Ok(id)
    }

    /// Puts `rule` back at `index` in a local group, keeping its ID (for undo).
    pub fn insert_rule(
        &mut self,
        group: GroupId,
        index: usize,
        rule: Rule,
    ) -> Result<(), LibraryError> {
        let g = self.local_group_mut(group)?;
        let at = index.min(g.rules.len());
        g.rules.insert(at, rule);
        Ok(())
    }

    /// Replaces the rule with `rule.id`; returns the old one.
    pub fn replace_rule(&mut self, rule: Rule) -> Result<Rule, LibraryError> {
        let group = self.group_of(rule.id).ok_or(LibraryError::NoRule)?;
        let g = self.local_group_mut(group)?;
        let slot = g
            .rules
            .iter_mut()
            .find(|r| r.id == rule.id)
            .ok_or(LibraryError::NoRule)?;
        Ok(std::mem::replace(slot, rule))
    }

    /// Removes a rule; returns its group, its place in the group and the rule.
    pub fn remove_rule(&mut self, id: RuleId) -> Result<(GroupId, usize, Rule), LibraryError> {
        let group = self.group_of(id).ok_or(LibraryError::NoRule)?;
        let g = self.local_group_mut(group)?;
        let i = g
            .rules
            .iter()
            .position(|r| r.id == id)
            .ok_or(LibraryError::NoRule)?;
        Ok((group, i, g.rules.remove(i)))
    }

    /// Records that a rule was created or edited at `at`.
    pub fn mark_changed(&mut self, id: RuleId, at: Timestamp) {
        self.changed.insert(id, at);
    }

    /// When the rule was last created or edited, if known.
    pub fn changed_at(&self, id: RuleId) -> Option<Timestamp> {
        self.changed.get(&id).copied()
    }

    // ---- profiles ----

    pub fn profiles(&self) -> &[Profile] {
        &self.profiles
    }

    pub fn profile(&self, id: ProfileId) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }

    fn profile_mut(&mut self, id: ProfileId) -> Option<&mut Profile> {
        self.profiles.iter_mut().find(|p| p.id == id)
    }

    pub fn active_profile(&self) -> &Profile {
        self.profile(self.active)
            .or_else(|| self.profiles.first())
            .expect("a library always has a profile")
    }

    /// A new profile with the same groups on as the active one.
    pub fn add_profile(&mut self, name: &str, mode: Mode) -> ProfileId {
        let id = ProfileId(self.profiles.iter().map(|p| p.id.0).max().unwrap_or(0) + 1);
        let groups = self.active_profile().groups.clone();
        self.profiles.push(Profile {
            id,
            name: name.to_owned(),
            mode,
            groups,
        });
        id
    }

    pub fn remove_profile(&mut self, id: ProfileId) -> Result<Profile, LibraryError> {
        if id == self.active {
            return Err(LibraryError::ActiveProfile);
        }
        let i = self
            .profiles
            .iter()
            .position(|p| p.id == id)
            .ok_or(LibraryError::NoProfile)?;
        Ok(self.profiles.remove(i))
    }

    pub fn activate(&mut self, id: ProfileId) -> Result<(), LibraryError> {
        self.profile(id).ok_or(LibraryError::NoProfile)?;
        self.active = id;
        Ok(())
    }

    pub fn rename_profile(&mut self, id: ProfileId, name: &str) -> Result<(), LibraryError> {
        self.profile_mut(id).ok_or(LibraryError::NoProfile)?.name = name.to_owned();
        Ok(())
    }

    pub fn set_mode(&mut self, id: ProfileId, mode: Mode) -> Result<(), LibraryError> {
        self.profile_mut(id).ok_or(LibraryError::NoProfile)?.mode = mode;
        Ok(())
    }

    // ---- blocklists ----

    pub fn blocklists(&self) -> &[BlocklistEntry] {
        &self.blocklists
    }

    pub fn blocklist(&self, id: BlocklistId) -> Option<&BlocklistEntry> {
        self.blocklists.iter().find(|b| b.id == id)
    }

    pub fn blocklist_mut(&mut self, id: BlocklistId) -> Option<&mut BlocklistEntry> {
        self.blocklists.iter_mut().find(|b| b.id == id)
    }

    /// Adds a blocklist under a fresh ID, which it returns.
    pub fn add_blocklist(&mut self, mut entry: BlocklistEntry) -> BlocklistId {
        entry.id = BlocklistId(self.blocklists.iter().map(|b| b.id.0).max().unwrap_or(0) + 1);
        let id = entry.id;
        self.blocklists.push(entry);
        id
    }

    pub fn remove_blocklist(&mut self, id: BlocklistId) -> Option<BlocklistEntry> {
        let i = self.blocklists.iter().position(|b| b.id == id)?;
        Some(self.blocklists.remove(i))
    }

    pub fn set_blocklist_enabled(&mut self, id: BlocklistId, on: bool) {
        if let Some(b) = self.blocklist_mut(id) {
            b.enabled = on;
        }
    }

    /// How often a downloaded list is checked for a new version (R-BLK-03).
    pub fn set_blocklist_refresh(&mut self, id: BlocklistId, refresh: Refresh) {
        if let Some(d) = self.blocklist_mut(id).and_then(|b| b.download.as_mut()) {
            d.refresh = refresh;
        }
    }

    // ---- what the engine runs ----

    pub fn app_groups(&self) -> &BTreeMap<String, Vec<Process>> {
        &self.app_groups
    }

    /// The rules of the active profile's groups, and its mode (R-PRF-01).
    pub fn effective(&self) -> (Ruleset, Mode) {
        let p = self.active_profile();
        let rules = self
            .groups
            .iter()
            .filter(|g| p.groups.contains(&g.id))
            .flat_map(|g| g.rules.iter().cloned())
            .collect();
        (
            Ruleset {
                rules,
                groups: self.app_groups.clone(),
            },
            p.mode,
        )
    }
}

/// Where the library is saved.
#[derive(Debug, Clone)]
pub struct LibraryFile(pub PathBuf);

impl LibraryFile {
    /// The saved library; a fresh one if there's no file. A file that can't be read as a
    /// library is moved aside to `<name>.damaged` (so the next save doesn't destroy it)
    /// and a fresh library is returned.
    pub fn load(&self) -> Library {
        let Ok(text) = std::fs::read_to_string(&self.0) else {
            return Library::default();
        };
        match serde_json::from_str(&text) {
            Ok(lib) => lib,
            Err(_) => {
                let mut aside = self.0.clone().into_os_string();
                aside.push(".damaged");
                let _ = std::fs::rename(&self.0, aside);
                Library::default()
            }
        }
    }

    /// Writes to a temporary file first, so a crash never leaves half a library.
    pub fn save(&self, lib: &Library) -> std::io::Result<()> {
        if let Some(dir) = self.0.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(lib).map_err(std::io::Error::other)?;
        let mut tmp = self.0.clone().into_os_string();
        tmp.push(".tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &self.0)
    }
}

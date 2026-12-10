//! Rule and flow types and their JSON form (R-RULES-01, R-RULES-09).

use ipnet::IpNet;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::net::IpAddr;

pub use springtail_core::model::Timestamp;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RuleId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Allow,
    Deny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Out,
    In,
    Both,
}

/// Which process a rule applies to.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Process {
    Any,
    /// Code-signing identity. Only matches a process whose signature is valid.
    Signed {
        signing_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        team_id: Option<String>,
    },
    /// Executable path, for unsigned processes (or any process at that path).
    Path(String),
    /// A named app group defined in [`Ruleset::groups`].
    Group(String),
}

/// Which remote end a rule applies to.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Remote {
    Any,
    /// Private, link-local, loopback and multicast addresses.
    LocalNetwork,
    /// Exactly this host name.
    Host(String),
    /// This domain and all of its subdomains (R-RULES-05).
    Domain(String),
    Ip(IpAddr),
    Cidr(IpNet),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ports {
    Any,
    Single(u16),
    /// Inclusive range.
    Range(u16, u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Any,
    Tcp,
    Udp,
    Icmp,
}

/// How long a rule lives (R-RULES-06).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lifetime {
    Forever,
    /// Ignored once the clock passes this time.
    Until(Timestamp),
    /// Ignored once the app it was made for has quit.
    UntilAppQuits,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub id: RuleId,
    pub action: Action,
    pub process: Process,
    pub direction: Direction,
    pub remote: Remote,
    pub ports: Ports,
    pub protocol: Protocol,
    pub enabled: bool,
    pub lifetime: Lifetime,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// All user rules plus the app groups they refer to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ruleset {
    pub rules: Vec<Rule>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub groups: BTreeMap<String, Vec<Process>>,
}

impl Ruleset {
    pub fn to_json(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }

    pub fn from_json(text: &str) -> serde_json::Result<Self> {
        serde_json::from_str(text)
    }

    /// One more than the highest rule ID in use.
    pub fn next_id(&self) -> RuleId {
        RuleId(self.rules.iter().map(|r| r.id.0).max().unwrap_or(0) + 1)
    }
}

/// The process behind a flow, as the extension reads it from the code signature (R-FLT-05).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AppIdentity {
    pub path: String,
    pub signing_id: Option<String>,
    pub team_id: Option<String>,
    /// False for unsigned processes and for broken or changed signatures (R-FLT-06).
    pub signature_valid: bool,
}

/// One connection to decide on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flow {
    pub app: AppIdentity,
    /// `Out` or `In`. (`Both` is only meaningful on rules.)
    pub direction: Direction,
    pub remote_ip: IpAddr,
    /// Host name from the DNS proxy, SNI or rDNS, when known. IP rules work without it.
    pub remote_host: Option<String>,
    /// Remote port; 0 for ICMP.
    pub port: u16,
    /// `Tcp`, `Udp` or `Icmp`.
    pub protocol: Protocol,
}

/// What the engine does when no rule matches (R-RULES-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Alert,
    SilentAllow,
    SilentDeny,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Allow,
    Deny,
    Ask,
}

impl From<Action> for Outcome {
    fn from(a: Action) -> Self {
        match a {
            Action::Allow => Outcome::Allow,
            Action::Deny => Outcome::Deny,
        }
    }
}

/// What decided a verdict (R-RULES-02).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecidedBy {
    Rule(RuleId),
    /// A loaded blocklist, by name (R-RULES-11).
    Blocklist(String),
    /// No rule matched; the mode's default applied.
    Default,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verdict {
    pub outcome: Outcome,
    pub decided_by: DecidedBy,
}

//! IP and domain blocklist parsers (R-CORE-07). IP part moved from Sniffnet's
//! `ip_blacklist.rs`; domain formats are new. Invalid lines are reported, never fatal.

use ipnet::IpNet;
use prefix_trie::joint::set::JointPrefixSet;
use std::collections::HashSet;
use std::net::IpAddr;

/// A line that could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidLine {
    /// 1-based line number.
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParseReport {
    pub invalid: Vec<InvalidLine>,
}

/// Strips full-line and inline comments (`#`, `;`, `!`) and whitespace.
fn content(line: &str) -> Option<&str> {
    let t = line.trim();
    if t.is_empty() || t.starts_with(['#', ';', '!']) {
        return None;
    }
    let cut = t
        .find(" #")
        .or_else(|| t.find(" ;"))
        .or_else(|| t.find("\t#"))
        .unwrap_or(t.len());
    let t = t[..cut].trim();
    (!t.is_empty()).then_some(t)
}

#[derive(Debug, Clone, Default)]
pub struct IpBlocklist {
    ips: HashSet<IpAddr>,
    cidrs: JointPrefixSet<IpNet>,
    cidr_count: usize,
}

impl IpBlocklist {
    /// One IP or CIDR per line; anything after the first whitespace is ignored.
    pub fn parse(text: &str) -> (Self, ParseReport) {
        let mut list = Self::default();
        let mut report = ParseReport::default();
        for (i, raw) in text.lines().enumerate() {
            let Some(line) = content(raw) else { continue };
            let first = line.split_whitespace().next().unwrap_or(line);
            if let Ok(ip) = first.parse::<IpAddr>() {
                list.ips.insert(ip);
            } else if let Ok(net) = first.parse::<IpNet>() {
                if list.cidrs.insert(net.trunc()) {
                    list.cidr_count += 1;
                }
            } else {
                report.invalid.push(InvalidLine {
                    line: i + 1,
                    text: raw.trim().to_owned(),
                });
            }
        }
        (list, report)
    }

    pub fn contains(&self, ip: &IpAddr) -> bool {
        self.ips.contains(ip) || self.cidrs.get_lpm(&IpNet::from(*ip)).is_some()
    }

    pub fn ip_count(&self) -> usize {
        self.ips.len()
    }

    pub fn cidr_count(&self) -> usize {
        self.cidr_count
    }

    pub fn is_empty(&self) -> bool {
        self.ips.is_empty() && self.cidr_count == 0
    }
}

/// Domain blocklist built from hosts files, plain lists and AdGuard `||domain^` rules.
#[derive(Debug, Clone, Default)]
pub struct DomainBlocklist {
    /// Blocked exactly.
    exact: HashSet<String>,
    /// Blocked with all subdomains (AdGuard rules, plain-list entries).
    suffix: HashSet<String>,
    /// Only subdomains (`*.example.com`).
    subdomains_only: HashSet<String>,
    /// `@@||domain^` exceptions (domain and subdomains).
    exceptions: HashSet<String>,
}

const HOSTS_SKIP: [&str; 6] = [
    "localhost",
    "localhost.localdomain",
    "local",
    "broadcasthost",
    "ip6-localhost",
    "ip6-loopback",
];

/// Lowercases and checks an RFC 1123 host name with at least two labels.
fn normalize_domain(s: &str) -> Option<String> {
    let d = s.trim().trim_end_matches('.').to_ascii_lowercase();
    if d.len() > 253 || !d.contains('.') {
        return None;
    }
    let ok = d.split('.').all(|l| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    });
    ok.then_some(d)
}

/// Parses `||domain^` with optional `$modifiers`. Returns the domain.
fn adguard_domain(rule: &str) -> Option<String> {
    let body = rule.strip_prefix("||")?;
    let body = body.split('$').next()?;
    let domain = body.strip_suffix('^')?;
    normalize_domain(domain)
}

impl DomainBlocklist {
    pub fn parse(text: &str) -> (Self, ParseReport) {
        let mut list = Self::default();
        let mut report = ParseReport::default();
        for (i, raw) in text.lines().enumerate() {
            let Some(line) = content(raw) else { continue };
            if !list.parse_line(line) {
                report.invalid.push(InvalidLine {
                    line: i + 1,
                    text: raw.trim().to_owned(),
                });
            }
        }
        (list, report)
    }

    fn parse_line(&mut self, line: &str) -> bool {
        if let Some(rule) = line.strip_prefix("@@") {
            return adguard_domain(rule)
                .map(|d| self.exceptions.insert(d))
                .is_some();
        }
        if line.starts_with("||") {
            return adguard_domain(line)
                .map(|d| self.suffix.insert(d))
                .is_some();
        }
        let mut tokens = line.split_whitespace();
        let first = tokens.next().unwrap_or(line);
        if first.parse::<IpAddr>().is_ok() {
            // hosts file: IP followed by one or more host names
            let names: Vec<&str> = tokens.collect();
            if names.is_empty() {
                return false;
            }
            if names
                .iter()
                .any(|n| HOSTS_SKIP.contains(&n.to_ascii_lowercase().as_str()))
            {
                return true;
            }
            let parsed: Option<Vec<String>> = names.iter().map(|n| normalize_domain(n)).collect();
            return match parsed {
                Some(ds) => {
                    self.exact.extend(ds);
                    true
                }
                None => false,
            };
        }
        if line.split_whitespace().count() != 1 {
            return false;
        }
        if let Some(rest) = line.strip_prefix("*.") {
            return normalize_domain(rest)
                .map(|d| self.subdomains_only.insert(d))
                .is_some();
        }
        normalize_domain(line)
            .map(|d| self.suffix.insert(d))
            .is_some()
    }

    /// True when `domain` is blocked and not excepted.
    pub fn blocks(&self, domain: &str) -> bool {
        let Some(d) = normalize_domain(domain)
            .or_else(|| (!domain.is_empty()).then(|| domain.to_ascii_lowercase()))
        else {
            return false;
        };
        if suffixes(&d).any(|s| self.exceptions.contains(s)) {
            return false;
        }
        if self.exact.contains(&d) || suffixes(&d).any(|s| self.suffix.contains(s)) {
            return true;
        }
        suffixes(&d)
            .skip(1)
            .any(|s| self.subdomains_only.contains(s))
    }

    pub fn len(&self) -> usize {
        self.exact.len() + self.suffix.len() + self.subdomains_only.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// `a.b.c` → `a.b.c`, `b.c`, `c`.
fn suffixes(d: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(d), |s| s.split_once('.').map(|(_, rest)| rest))
}

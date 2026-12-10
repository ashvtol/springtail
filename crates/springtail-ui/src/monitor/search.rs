//! Search field queries: plain text plus tokens (R-MON-07, R-SRC-01).
//!
//! `app:chrome host:google country:gb city:london port:22 incoming since:1h`. Tokens and
//! text all have to match. Values are case-insensitive; quote values with spaces
//! (`app:"google chrome"`). A word that isn't a known token, or a token whose value
//! doesn't parse (`since:soon`), is searched as plain text.

use crate::monitor::map::World;
use crate::monitor::view_model::{app_label, host_label};
use springtail_core::model::{Direction, Timestamp};
use springtail_core::snapshot::ConnectionInfo;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Filter {
    App(String),
    Host(String),
    Country(String),
    City(String),
    /// A port number, or a service name such as `https`.
    Port(String),
    Incoming,
    /// Seen within this many ms of "now".
    Since(u64),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    filters: Vec<Filter>,
    /// Plain-text words, joined by single spaces (lowercase).
    text: String,
}

impl Query {
    pub fn parse(input: &str) -> Query {
        let mut filters = Vec::new();
        let mut text = Vec::new();
        for word in words(input) {
            match filter(&word) {
                Some(f) => filters.push(f),
                None => text.push(word.replace('"', "")),
            }
        }
        Query {
            filters,
            text: text.join(" "),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.filters.is_empty() && self.text.is_empty()
    }

    /// `now` is the time `since:` counts back from (the latest snapshot's time).
    pub fn matches(&self, c: &ConnectionInfo, now: Timestamp) -> bool {
        self.filters.iter().all(|f| filter_matches(f, c, now))
            && (self.text.is_empty() || text_matches(&self.text, c))
    }
}

/// Splits on whitespace, keeping quoted runs together. Lowercases everything.
fn words(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for ch in input.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                cur.push(ch);
            }
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.extend(c.to_lowercase()),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn filter(word: &str) -> Option<Filter> {
    if word == "incoming" {
        return Some(Filter::Incoming);
    }
    let (name, value) = word.split_once(':')?;
    let value = value.trim_matches('"').trim().to_owned();
    if value.is_empty() {
        return None;
    }
    Some(match name {
        "app" => Filter::App(value),
        "host" => Filter::Host(value),
        "country" => Filter::Country(value),
        "city" => Filter::City(value),
        "port" => Filter::Port(value),
        "since" => Filter::Since(duration_ms(&value)?),
        _ => return None,
    })
}

/// `45s`, `10m`, `1h`, `3d`, `2w` → ms. A bare number is minutes.
fn duration_ms(v: &str) -> Option<u64> {
    let (num, unit) = match v.find(|c: char| !c.is_ascii_digit()) {
        Some(i) => v.split_at(i),
        None => (v, "m"),
    };
    let n: u64 = num.parse().ok()?;
    let unit_ms = match unit {
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        "w" => 7 * 86_400_000,
        _ => return None,
    };
    n.checked_mul(unit_ms)
}

fn has(haystack: &str, needle: &str) -> bool {
    haystack.to_lowercase().contains(needle)
}

fn filter_matches(f: &Filter, c: &ConnectionInfo, now: Timestamp) -> bool {
    match f {
        Filter::App(v) => {
            has(&app_label(c), v)
                || c.app
                    .as_ref()
                    .is_some_and(|a| has(&a.path.to_string_lossy(), v))
        }
        Filter::Host(v) => {
            c.remote_name.as_deref().is_some_and(|n| has(n, v))
                || c.key.remote.ip.to_string().contains(v.as_str())
        }
        Filter::Country(v) => c.geo.country.is_some_and(|cc| {
            cc.as_str().eq_ignore_ascii_case(v)
                || World::bundled()
                    .country_name(cc)
                    .is_some_and(|name| has(name, v))
        }),
        Filter::City(v) => c.geo.city.as_deref().is_some_and(|city| has(city, v)),
        Filter::Port(v) => match v.parse::<u16>() {
            Ok(p) => c.key.remote.port == Some(p) || c.key.local.port == Some(p),
            Err(_) => c.service.to_string().eq_ignore_ascii_case(v),
        },
        Filter::Incoming => c.opened_by == Direction::Incoming,
        Filter::Since(ms) => now.saturating_sub(c.last_seen) <= *ms,
    }
}

/// Plain text: app, app path, host, IP, ports, service, protocol or country code.
fn text_matches(q: &str, c: &ConnectionInfo) -> bool {
    let port = c.key.remote.port.map(|p| p.to_string()).unwrap_or_default();
    let local_port = c.key.local.port.map(|p| p.to_string()).unwrap_or_default();
    [
        app_label(c),
        c.app
            .as_ref()
            .map(|a| a.path.to_string_lossy().into_owned())
            .unwrap_or_default(),
        host_label(c),
        c.key.remote.ip.to_string(),
        port,
        local_port,
        c.service.to_string(),
        c.key.protocol.to_string(),
        c.geo
            .country
            .map_or_else(|| "Unknown".to_owned(), |cc| cc.to_string()),
    ]
    .iter()
    .any(|field| has(field, q))
}

//! Keeping subscriptions and blocklists up to date (R-GRP-02/03, R-BLK-01..04).
//!
//! The work is split so the app can download and parse off the main thread:
//! [`due_jobs`] reads the library and says what to fetch, [`run_job`] does the slow part
//! (network or file, parsing, writing the kept copy) and [`apply`] records the result in
//! the library. [`refresh_due`] does all three in a row. Nothing here does HTTP itself:
//! the caller passes a [`Fetcher`].

use crate::engine::Blocklist;
use crate::library::{
    BadLine, BlocklistEntry, BlocklistFormat, BlocklistId, BlocklistSource, Download, GroupId,
    GroupSource, Library,
};
use crate::model::{Rule, RuleId, Timestamp};
use serde::Deserialize;
use springtail_core::blocklist::{DomainBlocklist, IpBlocklist};
use std::path::{Path, PathBuf};

/// HTTP validators from the last good download (R-BLK-03).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Validators {
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

/// What a conditional GET returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fetched {
    /// 304: the copy we have is current.
    NotModified,
    Body {
        text: String,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

/// Downloads a URL, sending `If-None-Match` / `If-Modified-Since` from `v`. Errors are
/// short, readable messages ("timed out", "404 Not Found").
pub trait Fetcher {
    fn fetch(&self, url: &str, v: &Validators) -> Result<Fetched, String>;
}

/// Where kept copies of blocklists live.
pub trait Copies {
    fn read(&self, name: &str) -> Option<String>;
    fn write(&self, name: &str, text: &str) -> std::io::Result<()>;
}

/// Kept copies as files in a folder (created on first write).
#[derive(Debug, Clone)]
pub struct DirCopies(pub PathBuf);

impl Copies for DirCopies {
    fn read(&self, name: &str) -> Option<String> {
        std::fs::read_to_string(self.0.join(name)).ok()
    }

    fn write(&self, name: &str, text: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.0)?;
        let tmp = self.0.join(format!("{name}.tmp"));
        std::fs::write(&tmp, text)?;
        std::fs::rename(tmp, self.0.join(name))
    }
}

// ---- the catalogue (R-BLK-01) ----

/// A list in the built-in catalogue.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CatalogueEntry {
    pub key: String,
    pub name: String,
    /// Any of "ads", "malware", "tracking", "fraud".
    pub categories: Vec<String>,
    pub url: String,
    pub homepage: String,
    /// SPDX identifier.
    pub licence: String,
    pub format: BlocklistFormat,
    /// Size when the catalogue was written; the real count shows after a download.
    pub approx_entries: usize,
}

#[derive(Deserialize)]
struct CatalogueFile {
    lists: Vec<CatalogueEntry>,
}

/// The built-in catalogue of free blocklists.
pub fn catalogue() -> Vec<CatalogueEntry> {
    let text = include_str!("../catalogue/blocklists.json");
    serde_json::from_str::<CatalogueFile>(text)
        .map(|f| f.lists)
        .unwrap_or_default()
}

fn new_entry(name: String, source: BlocklistSource, download: Option<Download>) -> BlocklistEntry {
    BlocklistEntry {
        id: BlocklistId(0),
        name,
        source,
        download,
        enabled: false,
        licence: None,
        format: None,
        entries: None,
        invalid: Vec::new(),
        invalid_count: 0,
        error: None,
        read: None,
    }
}

/// Adds a catalogue list, switched off. `None` for an unknown key.
pub fn add_from_catalogue(lib: &mut Library, key: &str) -> Option<BlocklistId> {
    let c = catalogue().into_iter().find(|c| c.key == key)?;
    let mut e = new_entry(
        c.name,
        BlocklistSource::Catalogue(c.key),
        Some(Download::new(&c.url)),
    );
    e.licence = Some(c.licence);
    e.format = Some(c.format);
    Some(lib.add_blocklist(e))
}

/// Adds a list by URL, switched on; an empty name becomes the URL's file name.
pub fn add_custom_url(lib: &mut Library, name: &str, url: &str) -> BlocklistId {
    let name = if name.trim().is_empty() {
        url.trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or(url)
            .to_owned()
    } else {
        name.trim().to_owned()
    };
    let mut e = new_entry(name, BlocklistSource::Url, Some(Download::new(url)));
    e.enabled = true;
    lib.add_blocklist(e)
}

/// Adds a list from a file on this Mac, switched on, named after the file.
pub fn add_custom_file(lib: &mut Library, path: &Path) -> BlocklistId {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let mut e = new_entry(name, BlocklistSource::File(path.to_owned()), None);
    e.enabled = true;
    lib.add_blocklist(e)
}

// ---- jobs ----

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Group(GroupId),
    Blocklist(BlocklistId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobSource {
    Url(String),
    File(PathBuf),
}

/// One thing to fetch, with everything [`run_job`] needs (no library access).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Job {
    pub target: Target,
    pub source: JobSource,
    pub validators: Validators,
    /// Blocklists: the format if known (detected otherwise) and where the copy goes.
    pub format: Option<BlocklistFormat>,
    pub copy_name: Option<String>,
}

/// What a job produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    NotModified,
    /// A subscription's rules, numbered from 0 (renumbered by [`apply`]).
    Rules(Vec<Rule>),
    /// A blocklist was read and its copy kept.
    List {
        format: BlocklistFormat,
        entries: usize,
        invalid: Vec<BadLine>,
        invalid_count: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobResult {
    pub target: Target,
    pub result: Result<Outcome, String>,
    pub validators: Validators,
}

const DAY_MS: u64 = 86_400_000;

fn validators(d: &Download) -> Validators {
    Validators {
        etag: d.etag.clone(),
        last_modified: d.last_modified.clone(),
    }
}

/// Everything due now: subscriptions on their schedule, enabled blocklists on theirs,
/// and enabled file lists once a day.
pub fn due_jobs(lib: &Library, now: Timestamp) -> Vec<Job> {
    let mut jobs = Vec::new();
    for g in lib.groups() {
        if let GroupSource::Subscription(d) = &g.source
            && !d.url.is_empty()
            && d.due(now)
        {
            jobs.push(Job {
                target: Target::Group(g.id),
                source: JobSource::Url(d.url.clone()),
                validators: validators(d),
                format: None,
                copy_name: None,
            });
        }
    }
    for b in lib.blocklists().iter().filter(|b| b.enabled) {
        let source = match (&b.source, &b.download) {
            (BlocklistSource::File(path), _) => b
                .read
                .is_none_or(|t| now.saturating_sub(t) >= DAY_MS)
                .then(|| (JobSource::File(path.clone()), Validators::default())),
            (_, Some(d)) => d
                .due(now)
                .then(|| (JobSource::Url(d.url.clone()), validators(d))),
            (_, None) => None,
        };
        if let Some((source, validators)) = source {
            jobs.push(Job {
                target: Target::Blocklist(b.id),
                source,
                validators,
                format: b.format,
                copy_name: Some(b.copy_name()),
            });
        }
    }
    jobs
}

/// Parses a list as `format`, or works the format out: IPs if every line is an IP or
/// range, domains otherwise.
pub fn parse_list(text: &str, format: Option<BlocklistFormat>) -> Blocklist {
    let format = format.unwrap_or_else(|| detect_format(text));
    let (ips, domains) = match format {
        BlocklistFormat::Ips => (IpBlocklist::parse(text).0, DomainBlocklist::default()),
        BlocklistFormat::Domains => (IpBlocklist::default(), DomainBlocklist::parse(text).0),
    };
    Blocklist {
        name: String::new(),
        ips,
        domains,
    }
}

fn detect_format(text: &str) -> BlocklistFormat {
    let (ips, report) = IpBlocklist::parse(text);
    if report.invalid.is_empty() && !ips.is_empty() {
        BlocklistFormat::Ips
    } else {
        BlocklistFormat::Domains
    }
}

fn read_list(text: &str, format: Option<BlocklistFormat>) -> Result<Outcome, String> {
    let format = format.unwrap_or_else(|| detect_format(text));
    let (entries, report) = match format {
        BlocklistFormat::Ips => {
            let (l, r) = IpBlocklist::parse(text);
            (l.ip_count() + l.cidr_count(), r)
        }
        BlocklistFormat::Domains => {
            let (l, r) = DomainBlocklist::parse(text);
            (l.len(), r)
        }
    };
    if entries == 0 {
        return Err(if report.invalid.is_empty() {
            "The list is empty.".to_owned()
        } else {
            format!(
                "None of its {} lines is a blocklist entry; it may not be a blocklist.",
                report.invalid.len()
            )
        });
    }
    let invalid_count = report.invalid.len();
    let invalid = report
        .invalid
        .into_iter()
        .take(BlocklistEntry::MAX_BAD_LINES)
        .map(|l| BadLine {
            line: l.line,
            text: l.text,
        })
        .collect();
    Ok(Outcome::List {
        format,
        entries,
        invalid,
        invalid_count,
    })
}

/// Does the slow part of a job: fetch or read, parse, keep the copy. Safe to run off the
/// main thread.
pub fn run_job(job: &Job, fetcher: &dyn Fetcher, copies: &dyn Copies) -> JobResult {
    let mut validators = job.validators.clone();
    let text = match &job.source {
        JobSource::Url(url) => match fetcher.fetch(url, &job.validators) {
            Ok(Fetched::NotModified) => {
                return JobResult {
                    target: job.target,
                    result: Ok(Outcome::NotModified),
                    validators,
                };
            }
            Ok(Fetched::Body {
                text,
                etag,
                last_modified,
            }) => {
                validators = Validators {
                    etag,
                    last_modified,
                };
                Ok(text)
            }
            Err(e) => Err(format!("Couldn't download it: {e}.")),
        },
        JobSource::File(path) => std::fs::read_to_string(path)
            .map_err(|e| format!("Couldn't read {}: {e}.", path.display())),
    };
    let result = text.and_then(|text| match job.target {
        Target::Group(_) => crate::lsrules::import(&text, RuleId(0))
            .map(|imp| Outcome::Rules(imp.rules))
            .map_err(|e| format!("It isn't an .lsrules file: {e}.")),
        Target::Blocklist(_) => {
            let outcome = read_list(&text, job.format)?;
            if let Some(name) = &job.copy_name {
                copies
                    .write(name, &text)
                    .map_err(|e| format!("Couldn't keep a copy: {e}."))?;
            }
            Ok(outcome)
        }
    });
    JobResult {
        target: job.target,
        result,
        validators,
    }
}

fn record(d: &mut Download, r: &JobResult, now: Timestamp) {
    d.tried = Some(now);
    match &r.result {
        Ok(_) => {
            d.fetched = Some(now);
            d.error = None;
            d.etag = r.validators.etag.clone();
            d.last_modified = r.validators.last_modified.clone();
        }
        Err(e) => d.error = Some(e.clone()),
    }
}

/// Records a job's result. A failure keeps the last good rules or copy (R-GRP-03).
pub fn apply(lib: &mut Library, r: JobResult, now: Timestamp) {
    match r.target {
        Target::Group(id) => {
            let first = lib.next_rule_id().0;
            let Some(g) = lib.group_mut(id) else { return };
            let GroupSource::Subscription(d) = &mut g.source else {
                return;
            };
            record(d, &r, now);
            if let Ok(Outcome::Rules(rules)) = r.result {
                g.rules = rules
                    .into_iter()
                    .enumerate()
                    .map(|(i, mut rule)| {
                        rule.id = RuleId(first + i as u64);
                        rule
                    })
                    .collect();
            }
        }
        Target::Blocklist(id) => {
            let Some(b) = lib.blocklist_mut(id) else {
                return;
            };
            match &mut b.download {
                Some(d) => record(d, &r, now),
                None => b.read = Some(now),
            }
            match r.result {
                Ok(Outcome::List {
                    format,
                    entries,
                    invalid,
                    invalid_count,
                }) => {
                    b.format = Some(format);
                    b.entries = Some(entries);
                    b.invalid = invalid;
                    b.invalid_count = invalid_count;
                    b.error = None;
                }
                Ok(_) => b.error = None,
                Err(e) => b.error = Some(e),
            }
        }
    }
}

/// Fetches, parses and records everything due now, one after another.
pub fn refresh_due(
    lib: &mut Library,
    fetcher: &dyn Fetcher,
    copies: &dyn Copies,
    now: Timestamp,
) -> Vec<JobResult> {
    let mut out = Vec::new();
    for job in due_jobs(lib, now) {
        let r = run_job(&job, fetcher, copies);
        out.push(r.clone());
        apply(lib, r, now);
    }
    out
}

/// The enabled blocklists' kept copies, parsed for the engine.
pub fn load_blocklists(lib: &Library, copies: &dyn Copies) -> Vec<Blocklist> {
    lib.blocklists()
        .iter()
        .filter(|b| b.enabled)
        .filter_map(|b| {
            let text = copies.read(&b.copy_name())?;
            let mut list = parse_list(&text, b.format);
            list.name = b.name.clone();
            Some(list)
        })
        .collect()
}

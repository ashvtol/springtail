//! Subscriptions and blocklists: downloading, refreshing, caching (R-GRP-02/03,
//! R-BLK-01..04).
use springtail_rules::library::{BlocklistFormat, BlocklistSource, GroupSource, Library, Refresh};
use springtail_rules::model::Timestamp;
use springtail_rules::sync::{self, Copies, DirCopies, Fetched, Fetcher, Validators, catalogue};
use std::cell::RefCell;
use std::collections::HashMap;

const HOUR: u64 = 3_600_000;
const T0: Timestamp = Timestamp(1_000 * HOUR);

/// Serves canned answers by URL and records what was asked.
#[derive(Default)]
struct FakeFetcher {
    answers: RefCell<HashMap<String, Result<Fetched, String>>>,
    asked: RefCell<Vec<(String, Validators)>>,
}

impl FakeFetcher {
    fn serve(&self, url: &str, answer: Result<Fetched, String>) {
        self.answers.borrow_mut().insert(url.into(), answer);
    }
    fn body(&self, url: &str, text: &str, etag: Option<&str>) {
        self.serve(
            url,
            Ok(Fetched::Body {
                text: text.into(),
                etag: etag.map(str::to_owned),
                last_modified: Some("Wed, 09 Dec 2026 10:00:00 GMT".into()),
            }),
        );
    }
    fn asked(&self) -> usize {
        self.asked.borrow().len()
    }
}

impl Fetcher for FakeFetcher {
    fn fetch(&self, url: &str, v: &Validators) -> Result<Fetched, String> {
        self.asked.borrow_mut().push((url.into(), v.clone()));
        self.answers
            .borrow()
            .get(url)
            .cloned()
            .unwrap_or_else(|| Err("404 Not Found".into()))
    }
}

const SUB_URL: &str = "https://example.com/ads.lsrules";
const LSRULES: &str = r#"{
  "name": "Ad servers",
  "rules": [
    {"action": "deny", "process": "any", "remote-domains": ["ads.example"]},
    {"action": "deny", "process": "any", "remote-hosts": ["track.example"]}
  ]
}"#;

/// R-GRP-02: a subscription downloads, its rules are read-only, and it refreshes on its
/// schedule (not before).
#[test]
fn r_grp_02_subscription_refresh() {
    let f = FakeFetcher::default();
    f.body(SUB_URL, LSRULES, Some("\"v1\""));
    let mut lib = Library::default();
    let mine = lib.groups()[0].id;
    let local =
        springtail_rules::text::parse_rule("0 allow app=any remote=any port=22 proto=tcp dir=out")
            .expect("rule");
    lib.add_rule(mine, local).expect("local rule");
    let g = lib.add_subscription("Ads", SUB_URL);
    let dir = tempfile::tempdir().expect("dir");
    let copies = DirCopies(dir.path().to_owned());
    let report = sync::refresh_due(&mut lib, &f, &copies, T0);
    let ids: std::collections::HashSet<_> = lib.rules().map(|(_, r)| r.id).collect();
    assert_eq!(
        ids.len(),
        3,
        "subscribed rules don't reuse the local rule's ID"
    );
    assert_eq!(report.len(), 1);
    let group = lib.group(g).expect("group");
    assert_eq!(group.rules.len(), 2);
    assert!(!group.is_local(), "read-only");
    let GroupSource::Subscription(d) = &group.source else {
        panic!("subscription")
    };
    assert_eq!(d.fetched, Some(T0));
    assert_eq!(d.etag.as_deref(), Some("\"v1\""));
    assert_eq!(
        lib.effective().0.rules.len(),
        3,
        "on in the active profile, with the local rule"
    );

    // Not due an hour later (daily by default).
    sync::refresh_due(&mut lib, &f, &copies, Timestamp(T0.0 + HOUR));
    assert_eq!(f.asked(), 1);
    // Due a day later; a new version replaces the rules.
    f.body(
        SUB_URL,
        &LSRULES.replace("track.example", "pixel.example"),
        Some("\"v2\""),
    );
    sync::refresh_due(&mut lib, &f, &copies, Timestamp(T0.0 + 24 * HOUR));
    assert_eq!(f.asked(), 2);
    let (_, v) = &f.asked.borrow()[1];
    assert_eq!(
        v.etag.as_deref(),
        Some("\"v1\""),
        "asks with the ETag it has"
    );
    let rules = &lib.group(g).expect("group").rules;
    assert!(format!("{rules:?}").contains("pixel.example"));
    let ids: std::collections::HashSet<_> = lib.rules().map(|(_, r)| r.id).collect();
    assert_eq!(ids.len(), lib.rules().count(), "IDs stay unique");
}

/// R-GRP-03: a failed download (or a file that isn't .lsrules) keeps the last good rules
/// and records why; the next good download clears the error.
#[test]
fn r_grp_03_keeps_last_good() {
    let f = FakeFetcher::default();
    f.body(SUB_URL, LSRULES, None);
    let mut lib = Library::default();
    let g = lib.add_subscription("Ads", SUB_URL);
    let dir = tempfile::tempdir().expect("dir");
    let copies = DirCopies(dir.path().to_owned());
    sync::refresh_due(&mut lib, &f, &copies, T0);
    let error = |lib: &Library| match &lib.group(g).expect("g").source {
        GroupSource::Subscription(d) => d.error.clone(),
        GroupSource::Local => None,
    };
    for (i, bad) in [
        Err("timed out".to_owned()),
        Ok(Fetched::Body {
            text: "<html>".into(),
            etag: None,
            last_modified: None,
        }),
    ]
    .into_iter()
    .enumerate()
    {
        f.serve(SUB_URL, bad);
        let at = Timestamp(T0.0 + (i as u64 + 1) * 24 * HOUR);
        sync::refresh_due(&mut lib, &f, &copies, at);
        assert_eq!(lib.group(g).expect("g").rules.len(), 2, "kept");
        assert!(error(&lib).is_some_and(|e| !e.is_empty()), "error shown");
        let GroupSource::Subscription(d) = &lib.group(g).expect("g").source else {
            panic!()
        };
        assert_eq!(d.fetched, Some(T0), "last good time unchanged");
        assert_eq!(d.tried, Some(at), "won't retry until the next period");
    }
    f.body(SUB_URL, LSRULES, None);
    sync::refresh_due(&mut lib, &f, &copies, Timestamp(T0.0 + 72 * HOUR));
    assert_eq!(error(&lib), None);
}

/// R-BLK-01: the built-in catalogue: free lists for ads, malware, tracking and fraud,
/// each with a name, an https source, a licence and an approximate size.
#[test]
fn r_blk_01_catalogue() {
    let cat = catalogue();
    assert!(cat.len() >= 4);
    for c in &cat {
        assert!(!c.name.is_empty() && c.url.starts_with("https://"), "{c:?}");
        assert!(!c.licence.is_empty(), "{c:?}");
        assert!(c.approx_entries > 0, "{c:?}");
    }
    for cat_name in ["ads", "malware", "tracking", "fraud"] {
        assert!(
            cat.iter()
                .any(|c| c.categories.iter().any(|x| x == cat_name)),
            "{cat_name}"
        );
    }
    let keys: std::collections::HashSet<_> = cat.iter().map(|c| &c.key).collect();
    assert_eq!(keys.len(), cat.len(), "unique keys");
}

const HOSTS: &str = "# a list\n0.0.0.0 ads.example\n0.0.0.0 track.example\nhttp://not a host/\n";

/// R-BLK-02: enabling a blocklist downloads it, parses it, keeps a copy and records the
/// entry count and invalid lines.
#[test]
fn r_blk_02_enable_downloads_and_parses() {
    let f = FakeFetcher::default();
    let cat = catalogue();
    let entry = &cat[0];
    f.body(&entry.url, HOSTS, None);
    let mut lib = Library::default();
    let dir = tempfile::tempdir().expect("dir");
    let copies = DirCopies(dir.path().to_owned());
    let id = sync::add_from_catalogue(&mut lib, &entry.key).expect("known key");
    assert!(!lib.blocklist(id).expect("b").enabled, "added off");
    sync::refresh_due(&mut lib, &f, &copies, T0);
    assert_eq!(f.asked(), 0, "nothing downloaded while off");
    lib.set_blocklist_enabled(id, true);
    sync::refresh_due(&mut lib, &f, &copies, T0);
    let b = lib.blocklist(id).expect("b");
    assert_eq!(b.entries, Some(2));
    assert_eq!(b.invalid.len(), 1);
    assert_eq!(b.invalid[0].line, 4);
    assert_eq!(b.licence.as_deref(), Some(entry.licence.as_str()));
    assert_eq!(
        copies.read(&b.copy_name()).as_deref(),
        Some(HOSTS),
        "copy kept"
    );
    let loaded = sync::load_blocklists(&lib, &copies);
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].domains.len(), 2, "the engine's copy");
    // A download that isn't a blocklist (an error page) is refused; the copy stays.
    f.body(&entry.url, "<html>\n<body>Moved</body>\n</html>\n", None);
    sync::refresh_due(&mut lib, &f, &copies, Timestamp(T0.0 + 24 * HOUR));
    let b = lib.blocklist(id).expect("b");
    assert!(b.error.is_some(), "explains");
    assert_eq!(b.entries, Some(2));
    assert_eq!(copies.read(&b.copy_name()).as_deref(), Some(HOSTS));
}

/// R-BLK-03: refresh period is the user's choice, and requests carry ETag and
/// Last-Modified; "not modified" keeps the copy.
#[test]
fn r_blk_03_uses_etag() {
    let f = FakeFetcher::default();
    let url = "https://lists.example/ips.txt";
    f.body(url, "10.0.0.1\n10.0.0.0/8\n", Some("\"abc\""));
    let mut lib = Library::default();
    let dir = tempfile::tempdir().expect("dir");
    let copies = DirCopies(dir.path().to_owned());
    let id = sync::add_custom_url(&mut lib, "Mine", url);
    lib.set_blocklist_enabled(id, true);
    lib.set_blocklist_refresh(id, Refresh::Hourly);
    sync::refresh_due(&mut lib, &f, &copies, T0);
    assert_eq!(
        lib.blocklist(id).expect("b").format,
        Some(BlocklistFormat::Ips),
        "detected"
    );
    f.serve(url, Ok(Fetched::NotModified));
    sync::refresh_due(&mut lib, &f, &copies, Timestamp(T0.0 + HOUR / 2));
    assert_eq!(f.asked(), 1, "hourly: not yet");
    sync::refresh_due(&mut lib, &f, &copies, Timestamp(T0.0 + HOUR));
    assert_eq!(f.asked(), 2);
    let (_, v) = &f.asked.borrow()[1];
    assert_eq!(v.etag.as_deref(), Some("\"abc\""));
    assert_eq!(
        v.last_modified.as_deref(),
        Some("Wed, 09 Dec 2026 10:00:00 GMT")
    );
    let b = lib.blocklist(id).expect("b");
    assert_eq!(b.entries, Some(2), "kept");
    assert_eq!(
        b.download.as_ref().and_then(|d| d.fetched),
        Some(Timestamp(T0.0 + HOUR)),
        "checked"
    );
}

/// R-BLK-04: custom lists by URL or local file.
#[test]
fn r_blk_04_custom_by_url_or_file() {
    let dir = tempfile::tempdir().expect("dir");
    let copies = DirCopies(dir.path().join("copies"));
    let path = dir.path().join("mine.txt");
    std::fs::write(&path, "bad.example\n||worse.example^\n").expect("write");
    let mut lib = Library::default();
    let id = sync::add_custom_file(&mut lib, &path);
    let b = lib.blocklist(id).expect("b");
    assert_eq!(b.name, "mine.txt");
    assert!(matches!(b.source, BlocklistSource::File(_)));
    assert!(b.enabled, "a list the user picked starts on");
    let f = FakeFetcher::default();
    sync::refresh_due(&mut lib, &f, &copies, T0);
    assert_eq!(f.asked(), 0, "files aren't downloaded");
    let b = lib.blocklist(id).expect("b");
    assert_eq!(
        (b.entries, b.format),
        (Some(2), Some(BlocklistFormat::Domains))
    );
    // A missing file is an error, and the last copy stays.
    std::fs::remove_file(&path).expect("rm");
    sync::refresh_due(&mut lib, &f, &copies, Timestamp(T0.0 + 48 * HOUR));
    let b = lib.blocklist(id).expect("b");
    assert!(b.error.is_some());
    assert_eq!(b.entries, Some(2));
    let url = sync::add_custom_url(&mut lib, "", "https://lists.example/x.txt");
    assert_eq!(
        lib.blocklist(url).expect("b").name,
        "x.txt",
        "named after the URL"
    );
}

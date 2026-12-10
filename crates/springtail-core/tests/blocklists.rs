use proptest::prelude::*;
use springtail_core::blocklist::{DomainBlocklist, IpBlocklist};
use std::net::IpAddr;

fn fixture(name: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/blocklists")
        .join(name);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn ip(s: &str) -> IpAddr {
    s.parse().expect("ip")
}

/// R-CORE-07: single IPs and CIDR ranges (Sniffnet's fixtures), comments ignored.
#[test]
fn r_core_07_blocklist_ip_with_cidr() {
    let (list, report) = IpBlocklist::parse(&fixture("ip_blacklist_valid_with_cidr.txt"));
    assert_eq!((list.ip_count(), list.cidr_count()), (2, 4));
    assert!(list.contains(&ip("8.8.8.8")));
    assert!(list.contains(&ip("1.2.3.200")));
    assert!(list.contains(&ip("2001:db9:abcd::1")));
    assert!(!list.contains(&ip("1.2.4.1")));
    // the one prose line is reported, not fatal
    assert_eq!(report.invalid.len(), 1);
    assert_eq!(
        report.invalid[0].text,
        "invalid text that should be ignored"
    );
}

#[test]
fn r_core_07_blocklist_ip_invalid_lines_reported() {
    let (list, report) = IpBlocklist::parse(&fixture("ip_blacklist_invalid.txt"));
    assert!(list.is_empty());
    assert_eq!(report.invalid.len(), 6);
    assert_eq!(report.invalid[1].line, 2);
}

#[test]
fn r_core_07_blocklist_ip_real_ranges() {
    let (list, report) = IpBlocklist::parse(&fixture("ip_blacklist_real_cidr_ranges.txt"));
    assert!(list.cidr_count() > 0);
    assert!(report.invalid.is_empty(), "{:?}", report.invalid);
}

/// R-CORE-07: hosts-file format blocks the exact host names, skips localhost entries.
#[test]
fn r_core_07_blocklist_domains_hosts_file() {
    let (list, report) = DomainBlocklist::parse(&fixture("domains_hosts.txt"));
    assert!(list.blocks("ads.example.com"));
    assert!(list.blocks("tracker.example.net"));
    assert!(!list.blocks("localhost"));
    assert!(
        !list.blocks("sub.ads.example.com"),
        "hosts entries are exact"
    );
    assert_eq!(report.invalid.len(), 1);
    assert_eq!(report.invalid[0].line, 6);
}

/// R-CORE-07: plain list, case- and trailing-dot-insensitive; `*.` means subdomains.
#[test]
fn r_core_07_blocklist_domains_plain() {
    let (list, report) = DomainBlocklist::parse(&fixture("domains_plain.txt"));
    assert!(list.blocks("example.org"));
    assert!(list.blocks("sub.example.org"));
    assert!(list.blocks("a.wildcard.example"));
    assert!(!list.blocks("wildcard.example"));
    assert_eq!(report.invalid.len(), 1);
    assert_eq!(report.invalid[0].text, "not a domain");
}

/// R-CORE-07: AdGuard `||domain^` blocks the domain and its subdomains; `@@` is an exception.
#[test]
fn r_core_07_blocklist_domains_adguard() {
    let (list, report) = DomainBlocklist::parse(&fixture("domains_adguard.txt"));
    assert!(list.blocks("ads.example.com"));
    assert!(list.blocks("x.ads.example.com"));
    assert!(list.blocks("metrics.example.io"));
    assert!(!list.blocks("allowed.example.com"));
    assert_eq!(report.invalid.len(), 1);
    assert_eq!(report.invalid[0].text, "||bad^^");
}

proptest! {
    /// R-CORE-07: parsing never panics, whatever the input.
    #[test]
    fn r_core_07_blocklist_parse_never_panics(s in "\\PC{0,400}") {
        let _ = IpBlocklist::parse(&s);
        let _ = DomainBlocklist::parse(&s);
    }
}

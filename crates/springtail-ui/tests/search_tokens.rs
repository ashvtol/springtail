//! R-SRC-01: search tokens.
use rstest::rstest;
use springtail_core::model::{Direction, Timestamp};
use springtail_ui::monitor::fixtures::{conn, snapshot};
use springtail_ui::monitor::search::Query;
use springtail_ui::monitor::view_model::{MonitorViewModel, RowKind};

const NOW: u64 = 1_765_400_000_000;
const MIN: u64 = 60_000;

/// (label, connection) pairs covering each token.
fn sample() -> Vec<(&'static str, springtail_core::snapshot::ConnectionInfo)> {
    let mut chrome = conn(
        Some("Google Chrome"),
        Some("www.google.com"),
        "142.250.1.1",
        443,
        Some("US"),
        (100, 10),
    );
    chrome.last_seen = Timestamp(NOW - 5 * MIN);
    let mut mail = conn(
        Some("Mail"),
        Some("imap.mail.me.com"),
        "17.42.251.41",
        993,
        Some("US"),
        (100, 10),
    );
    mail.last_seen = Timestamp(NOW - 3 * 60 * MIN);
    mail.geo.city = Some("Cupertino".into());
    let mut ssh = conn(Some("sshd"), None, "81.2.69.160", 22, Some("GB"), (100, 10));
    ssh.opened_by = Direction::Incoming;
    ssh.last_seen = Timestamp(NOW - 2 * 24 * 60 * MIN);
    ssh.geo.city = Some("London".into());
    let mut dns = conn(
        None,
        Some("dns.google"),
        "8.8.8.8",
        53,
        Some("US"),
        (100, 10),
    );
    dns.last_seen = Timestamp(NOW - 30_000);
    vec![
        ("chrome", chrome),
        ("mail", mail),
        ("ssh", ssh),
        ("dns", dns),
    ]
}

fn hits(q: &str) -> Vec<&'static str> {
    let query = Query::parse(q);
    sample()
        .into_iter()
        .filter(|(_, c)| query.matches(c, Timestamp(NOW)))
        .map(|(l, _)| l)
        .collect()
}

#[rstest]
#[case::app("app:chrome", &["chrome"])]
#[case::app_quoted("app:\"google chrome\"", &["chrome"])]
#[case::app_unknown_process("app:unknown", &["dns"])]
#[case::host("host:google", &["chrome", "dns"])]
#[case::host_by_ip("host:81.2.69", &["ssh"])]
#[case::country_code("country:gb", &["ssh"])]
#[case::country_name("country:\"united kingdom\"", &["ssh"])]
#[case::city("city:london", &["ssh"])]
#[case::port_exact("port:22", &["ssh"])]
#[case::port_is_not_substring("port:44", &[])]
#[case::port_by_service("port:https", &["chrome"])]
#[case::incoming("incoming", &["ssh"])]
#[case::since_minutes("since:10m", &["chrome", "dns"])]
#[case::since_hours("since:4h", &["chrome", "mail", "dns"])]
#[case::since_is_exact("since:2h", &["chrome", "dns"])]
#[case::since_days("since:3d", &["chrome", "mail", "ssh", "dns"])]
#[case::since_seconds("since:45s", &["dns"])]
#[case::tokens_combine("country:us since:1h", &["chrome", "dns"])]
#[case::token_and_text("host:google chrome", &["chrome"])]
#[case::case_insensitive("APP:MAIL", &["mail"])]
#[case::plain_text_still_works("imap", &["mail"])]
#[case::unknown_token_is_text("foo:bar", &[])]
#[case::bad_since_is_text("since:soon", &[])]
#[case::empty("", &["chrome", "mail", "ssh", "dns"])]
fn r_src_01_search_tokens(#[case] q: &str, #[case] want: &[&str]) {
    assert_eq!(hits(q), want, "query {q:?}");
}

/// R-SRC-01: the monitor list uses the tokens, with the latest snapshot's time as "now".
#[test]
fn r_src_01_monitor_list_filters_by_tokens() {
    let mut snap = snapshot(1, sample().into_iter().map(|(_, c)| c).collect());
    snap.taken_at = Timestamp(NOW);
    let mut vm = MonitorViewModel::default();
    vm.apply_snapshot(&snap);
    vm.set_expand_all(true);
    vm.set_query("incoming");
    let leaves: Vec<String> = vm
        .rows()
        .iter()
        .filter(|r| r.kind == RowKind::Connection)
        .map(|r| r.label.clone())
        .collect();
    assert_eq!(leaves, ["81.2.69.160:22"]);
}

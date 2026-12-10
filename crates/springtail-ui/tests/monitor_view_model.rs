use rstest::rstest;
use springtail_ui::monitor::chart::CHART_POINTS;
use springtail_ui::monitor::favourites::{Favourite, Favourites, FavouritesFile};
use springtail_ui::monitor::fixtures::{conn, large, small, snapshot};
use springtail_ui::monitor::view_model::{
    Grouping, MonitorViewModel, RowKind, SidebarItem, registrable_domain,
};

fn labels(vm: &MonitorViewModel) -> Vec<String> {
    vm.rows()
        .iter()
        .map(|r| format!("{}{}", "  ".repeat(r.depth), r.label))
        .collect()
}

fn vm_with(snap: &springtail_core::snapshot::CoreSnapshot) -> MonitorViewModel {
    let mut vm = MonitorViewModel::default();
    vm.apply_snapshot(snap);
    vm
}

/// R-MON-01: the sidebar offers All, Apps, Domains, Countries (and Favourites).
#[test]
fn r_mon_01_sidebar_sections() {
    let names: Vec<&str> = SidebarItem::ALL.iter().map(|s| s.label()).collect();
    assert_eq!(
        names,
        [
            "All Connections",
            "Apps",
            "Domains",
            "Countries",
            "Favourites"
        ]
    );
}

/// R-MON-02: selection survives a new snapshot, even when rows above it are added.
#[test]
fn r_mon_02_selection_survives_update() {
    let mut vm = vm_with(&small());
    vm.set_expand_all(true);
    let mail_ix = vm
        .rows()
        .iter()
        .position(|r| r.label == "imap.mail.me.com:993")
        .expect("mail row");
    vm.select_index(mail_ix);
    let id = vm.selected().expect("selected");

    // New snapshot: an extra app sorts above Mail and traffic numbers change.
    let mut next = small();
    next.seq = 2;
    next.connections.push(conn(
        Some("Calendar"),
        Some("calendar.example.com"),
        "198.51.100.4",
        443,
        Some("US"),
        (1, 1),
    ));
    next.connections[3].traffic.bytes_in += 999;
    vm.apply_snapshot(&next);

    assert_eq!(vm.selected(), Some(id));
    let new_ix = vm.selected_index().expect("still visible");
    assert_eq!(vm.rows()[new_ix].label, "imap.mail.me.com:993");
    assert!(new_ix > mail_ix, "row moved down but selection followed it");
    assert_eq!(vm.rows()[new_ix].traffic.bytes_in, 4999);
}

/// R-MON-02: expansion state survives updates too.
#[test]
fn r_mon_02_expansion_survives_update() {
    let mut vm = vm_with(&small());
    let safari = vm
        .rows()
        .iter()
        .find(|r| r.label == "Safari")
        .expect("safari")
        .id;
    vm.toggle_expanded(safari);
    let before = labels(&vm);
    let mut next = small();
    next.seq = 2;
    vm.apply_snapshot(&next);
    assert_eq!(labels(&vm), before);
}

/// R-MON-04: app → domain → host → connection.
#[test]
fn r_mon_04_grouping_app_domain_host() {
    let mut vm = vm_with(&small());
    vm.set_expand_all(true);
    insta::assert_snapshot!(labels(&vm).join("\n"), @r"
    Mail
      me.com
        imap.mail.me.com
          imap.mail.me.com:993
    Safari
      apple.com
        www.apple.com
          www.apple.com:443
      github.com
        api.github.com
          api.github.com:443
        github.com
          github.com:443
    Unknown Process
      203.0.113.7
        203.0.113.7
          203.0.113.7:22
    ");
}

/// R-MON-04: country → domain → app.
#[test]
fn r_mon_04_grouping_country_domain_app() {
    let mut vm = vm_with(&small());
    vm.set_grouping(Grouping::CountryDomainApp);
    vm.set_expand_all(true);
    insta::assert_snapshot!(labels(&vm).join("\n"), @r"
    IE
      me.com
        Mail
          imap.mail.me.com:993
    Unknown
      203.0.113.7
        Unknown Process
          203.0.113.7:22
    US
      apple.com
        Safari
          www.apple.com:443
      github.com
        Safari
          api.github.com:443
          github.com:443
    ");
}

/// R-MON-04: group rows add up their connections' traffic; collapsed by default.
#[test]
fn r_mon_04_grouping_totals_and_collapsed() {
    let vm = vm_with(&small());
    let top: Vec<_> = vm
        .rows()
        .iter()
        .map(|r| {
            (
                r.label.as_str(),
                r.traffic.bytes_in,
                r.expandable,
                r.expanded,
            )
        })
        .collect();
    assert_eq!(
        top,
        [
            ("Mail", 4000, true, false),
            ("Safari", 17900, true, false),
            ("Unknown Process", 64, true, false)
        ]
    );
}

#[rstest]
#[case("api.github.com", "github.com")]
#[case("github.com", "github.com")]
#[case("news.bbc.co.uk", "bbc.co.uk")]
#[case("17.253.144.10", "17.253.144.10")]
fn r_mon_04_grouping_registrable_domain(#[case] host: &str, #[case] want: &str) {
    assert_eq!(registrable_domain(host), want);
}

/// R-MON-07: search filters by app, host, IP, port, service or country.
#[rstest]
#[case::app("safari", 3)]
#[case::host("github", 2)]
#[case::ip("17.42", 1)]
#[case::port("993", 1)]
#[case::service("ssh", 1)]
#[case::service_https("https", 3)]
#[case::country("ie", 1)]
#[case::case_insensitive("GITHUB", 2)]
#[case::nothing("no-such-thing", 0)]
#[case::empty("", 5)]
fn r_mon_07_search_filters(#[case] q: &str, #[case] want_connections: usize) {
    let mut vm = vm_with(&small());
    vm.set_expand_all(true);
    vm.set_query(q);
    let leaves = vm
        .rows()
        .iter()
        .filter(|r| r.kind == RowKind::Connection)
        .count();
    assert_eq!(leaves, want_connections, "query {q:?}: {:?}", labels(&vm));
}

/// R-MON-05: inspector shows identity, host, IP, port, protocol, service, country, ASN, bytes, times.
#[test]
fn r_mon_05_inspector_fields() {
    let mut vm = vm_with(&small());
    vm.set_expand_all(true);
    let ix = vm
        .rows()
        .iter()
        .position(|r| r.label == "api.github.com:443")
        .expect("row");
    vm.select_index(ix);
    let insp = vm.inspector().expect("inspector");
    let get = |k: &str| {
        insp.fields
            .iter()
            .find(|(l, _)| *l == k)
            .map(|(_, v)| v.as_str())
            .unwrap_or("<missing>")
    };
    assert_eq!(insp.title, "api.github.com");
    assert_eq!(get("App"), "Safari");
    assert_eq!(get("Code Signature"), "com.example.safari");
    assert_eq!(get("IP Address"), "140.82.112.6");
    assert_eq!(get("Port"), "443");
    assert_eq!(get("Protocol"), "TCP");
    assert_eq!(get("Service"), "https");
    assert_eq!(get("Country"), "US");
    assert_eq!(get("ASN"), "AS15169 Example AS");
    assert_eq!(get("Data In"), "5.0 KB");
    assert_eq!(get("Data Out"), "800 bytes");
    assert_eq!(get("First Seen"), "2025-12-10 04:13:20 UTC");
    assert_eq!(get("Last Seen"), "2025-12-10 04:14:20 UTC");
}

/// R-MON-05: a connection's details credit where its country and ASN came from, as the
/// bundled DB-IP Lite licence (CC BY 4.0) requires.
#[test]
fn r_mon_05_inspector_credits_location_source() {
    let mut vm = vm_with(&small());
    vm.set_expand_all(true);
    let ix = vm
        .rows()
        .iter()
        .position(|r| r.label == "api.github.com:443")
        .expect("row");
    vm.select_index(ix);
    let note = vm
        .inspector()
        .expect("inspector")
        .footnote
        .expect("footnote");
    assert!(note.contains("IP Geolocation by DB-IP"), "{note}");
    assert!(note.contains("https://db-ip.com"), "{note}");
    vm.select_index(1); // Safari group: no location shown
    assert!(vm.inspector().expect("group").footnote.is_none());
}

#[test]
fn r_mon_05_inspector_for_group_and_none() {
    let mut vm = vm_with(&small());
    assert!(vm.inspector().is_none());
    vm.select_index(1); // Safari
    let insp = vm.inspector().expect("group inspector");
    assert_eq!(
        (insp.title.as_str(), insp.subtitle.as_str()),
        ("Safari", "App")
    );
    assert_eq!(insp.fields[0], ("Connections", "3".to_owned()));
}

/// R-MON-06: the chart keeps 300 points (5 min at 1 s), oldest dropped, as bytes/s.
#[test]
fn r_mon_06_chart_series_window() {
    let mut vm = MonitorViewModel::default();
    for seq in 1..=(CHART_POINTS as u64 + 20) {
        let mut s = snapshot(seq, vec![]);
        s.delta.bytes_in = seq * 1000;
        s.delta.bytes_out = 500;
        s.delta_ms = 500;
        vm.apply_snapshot(&s);
    }
    let chart = vm.chart();
    assert_eq!(chart.len(), CHART_POINTS);
    let first = chart.points().next().expect("first");
    assert_eq!(
        first.in_per_sec,
        21.0 * 1000.0 * 2.0,
        "oldest 20 points dropped; rate per second"
    );
    assert_eq!(chart.latest().expect("latest").out_per_sec, 1000.0);
    // Re-applying the same snapshot does not add a point.
    let again = snapshot(CHART_POINTS as u64 + 20, vec![]);
    vm.apply_snapshot(&again);
    assert_eq!(vm.chart().len(), CHART_POINTS);
}

/// R-MON-09: favourites toggle, filter the Favourites sidebar item, and persist.
#[test]
fn r_mon_09_favourite_toggle_persists() {
    let mut vm = vm_with(&small());
    let mail = vm
        .rows()
        .iter()
        .position(|r| r.label == "Mail")
        .expect("mail");
    vm.select_index(mail);
    assert_eq!(vm.toggle_favourite_selected(), Some(true));
    assert!(
        vm.rows()
            .iter()
            .find(|r| r.label == "Mail")
            .expect("mail")
            .favourite
    );

    vm.select_sidebar(SidebarItem::Favourites);
    vm.set_expand_all(true);
    assert_eq!(
        vm.rows()
            .iter()
            .filter(|r| r.kind == RowKind::Connection)
            .count(),
        1
    );

    let dir = std::env::temp_dir().join(format!("springtail-favs-{}", std::process::id()));
    let file = FavouritesFile(dir.join("favourites.json"));
    file.save(vm.favourites()).expect("save");
    let loaded: Favourites = file.load();
    assert!(loaded.contains(&Favourite::App("com.example.mail".into())));
    let mut vm2 = MonitorViewModel::new(loaded);
    vm2.apply_snapshot(&small());
    assert!(
        vm2.rows()
            .iter()
            .find(|r| r.label == "Mail")
            .expect("mail")
            .favourite
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// R-MON-03: 10,000 connections build and flatten fast enough for a 16 ms frame.
/// (Release budget 16 ms; debug builds get 20× headroom. The criterion bench tracks it too.)
#[test]
fn r_mon_03_view_model_10k_rows_budget() {
    let snap = large(10_000);
    let mut vm = MonitorViewModel::default();
    vm.set_expand_all(true);
    vm.apply_snapshot(&snap);
    assert_eq!(
        vm.rows()
            .iter()
            .filter(|r| r.kind == RowKind::Connection)
            .count(),
        10_000
    );
    let budget = if cfg!(debug_assertions) { 320 } else { 16 };
    let mut next = large(10_000);
    next.seq = 2;
    let t = std::time::Instant::now();
    vm.apply_snapshot(&next);
    let ms = t.elapsed().as_millis();
    assert!(
        ms <= budget,
        "update of 10k rows took {ms} ms (budget {budget} ms)"
    );
}

/// R-MON-03 + R-UI-09: keyboard navigation moves the selection and clamps at the ends.
#[test]
fn r_mon_03_keyboard_selection_moves() {
    let mut vm = vm_with(&small());
    vm.move_selection(1);
    assert_eq!(vm.selected_index(), Some(0));
    vm.move_selection(10);
    assert_eq!(vm.selected_index(), Some(2));
    vm.move_selection(-1);
    assert_eq!(vm.selected_index(), Some(1));
}

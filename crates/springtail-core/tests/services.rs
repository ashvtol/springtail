use rstest::rstest;
use springtail_core::Protocol;
use springtail_core::service::{Service, ServiceCategory};

/// R-CORE-06: port + protocol map to Sniffnet's service names and categories.
#[rstest]
#[case(443, Protocol::Tcp, "https", ServiceCategory::Web)]
#[case(80, Protocol::Tcp, "http", ServiceCategory::Web)]
#[case(53, Protocol::Udp, "domain", ServiceCategory::Discovery)]
#[case(22, Protocol::Tcp, "ssh", ServiceCategory::Remote)]
#[case(25, Protocol::Tcp, "smtp", ServiceCategory::Email)]
#[case(21, Protocol::Tcp, "ftp", ServiceCategory::Files)]
fn r_core_06_service_lookup_known(
    #[case] port: u16,
    #[case] proto: Protocol,
    #[case] name: &str,
    #[case] cat: ServiceCategory,
) {
    let s = Service::for_port(port, proto);
    assert_eq!(s.to_string(), name);
    assert!(matches!(s, Service::Name(_)));
    assert_eq!(s.category(), cat);
}

#[test]
fn r_core_06_service_lookup_unknown_and_portless() {
    assert_eq!(Service::for_port(1, Protocol::Arp), Service::Unknown);
    assert_eq!(
        Service::for_connection(Protocol::Icmpv4, None, None),
        Service::NotApplicable
    );
    assert_eq!(Service::Unknown.category(), ServiceCategory::Other);
}

/// R-CORE-06: the remote well-known port wins over an ephemeral local port.
#[test]
fn r_core_06_service_lookup_connection_prefers_remote_well_known() {
    assert_eq!(
        Service::for_connection(Protocol::Tcp, Some(52344), Some(443)),
        Service::Name("https")
    );
    // A local server on 22 answering a remote ephemeral port is still ssh.
    assert_eq!(
        Service::for_connection(Protocol::Tcp, Some(22), Some(61000)),
        Service::Name("ssh")
    );
}

/// R-CORE-06: 20 categories plus Other, as in Sniffnet.
#[test]
fn r_core_06_service_lookup_category_count() {
    assert_eq!(ServiceCategory::ALL.len(), 21);
}

/// R-CORE-06: the port table is IANA's registry (public domain), not nmap's list,
/// so names follow IANA where the two differ, and IANA ranges are expanded.
#[test]
fn r_core_06_service_names_come_from_iana() {
    assert_eq!(
        Service::for_port(8080, Protocol::Tcp).to_string(),
        "http-alt"
    );
    assert_eq!(Service::for_port(6010, Protocol::Tcp).to_string(), "x11");
    let data = include_str!("../data/services.txt");
    assert!(data.contains("IANA"), "source header");
    // IANA registers a service called "nmap" (689), so look for nmap's own list instead.
    assert!(!data.contains("nmap-services"), "no nmap-derived data");
}

/// R-CORE-06: IANA services that Sniffnet never categorised fall back to Other.
#[test]
fn r_core_06_uncategorised_service_is_other() {
    let s = Service::for_port(42, Protocol::Tcp);
    assert_eq!(s.to_string(), "name");
    assert_eq!(s.category(), ServiceCategory::Other);
}

use springtail_core::geo::{
    BUNDLED_GEO_ATTRIBUTION, CountryCode, GeoLookup, MmdbGeo, NoGeo, bundled_database_types,
};
use std::net::IpAddr;

fn mmdb(name: &str) -> String {
    format!(
        "{}/../../tests/fixtures/mmdb/{name}",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn ip(s: &str) -> IpAddr {
    s.parse().expect("ip")
}

/// R-CORE-04: the bundled databases are DB-IP Lite (CC BY 4.0), which may be shipped in the
/// app with credit. GeoLite2 may not: its licence requires deleting copies within 30 days of
/// each update.
#[test]
fn r_core_04_bundled_geo_is_dbip_lite() {
    let types = bundled_database_types();
    assert_eq!(types.len(), 2, "country and ASN: {types:?}");
    // DB-IP labels its files "DBIP-…-Lite (compat=GeoLite2-…)": the format, not MaxMind's data.
    for t in &types {
        assert!(t.starts_with("DBIP-"), "{t} is a DB-IP database");
    }
    assert!(BUNDLED_GEO_ATTRIBUTION.contains("DB-IP"));
    assert!(BUNDLED_GEO_ATTRIBUTION.contains("https://db-ip.com"));
}

/// R-CORE-04: bundled country + ASN lookups (same expectations as Sniffnet's tests).
#[test]
fn r_core_04_geo_bundled_country_and_asn() {
    let geo = MmdbGeo::bundled();
    let g = geo.lookup(ip("8.8.8.8"));
    assert_eq!(g.country, CountryCode::parse("US"));
    let asn = g.asn.expect("asn");
    assert_eq!((asn.number, asn.name.as_str()), (15169, "Google LLC"));
    let g = geo.lookup(ip("2806:230:2057::"));
    assert_eq!(g.country, CountryCode::parse("MX"));
    assert_eq!(g.asn.map(|a| a.number), Some(11888));
}

#[test]
fn r_core_04_geo_unknown_ip_is_empty() {
    let geo = MmdbGeo::bundled();
    for addr in ["127.0.0.1", "::1"] {
        let g = geo.lookup(ip(addr));
        assert_eq!((g.country, g.asn), (None, None), "{addr}");
    }
    assert_eq!(NoGeo.lookup(ip("8.8.8.8")).country, None);
}

/// R-CORE-04: IPinfo databases (Sniffnet's fixtures).
#[test]
fn r_core_04_geo_ipinfo_lite_and_asn() {
    let geo = MmdbGeo::default()
        .with_country_db(&mmdb("ipinfo_lite_sample.mmdb"))
        .expect("lite")
        .with_asn_db(&mmdb("ipinfo_asn_sample.mmdb"))
        .expect("asn");
    assert_eq!(geo.lookup(ip("1.0.65.1")).country, CountryCode::parse("JP"));
    let asn = geo.lookup(ip("185.72.2.28")).asn.expect("asn");
    assert_eq!(
        (asn.number, asn.name.as_str()),
        (202583, "AVATEL TELECOM, SA")
    );
}

/// R-CORE-04: city and lat/long when a city database is present.
#[test]
fn r_core_04_geo_city_and_coordinates() {
    let geo = MmdbGeo::default()
        .with_city_db(&mmdb("ipinfo_location_sample.mmdb"))
        .expect("location");
    let g = geo.lookup(ip("1.0.32.1"));
    assert_eq!(g.city.as_deref(), Some("Shenzhen"));
    let (lat, lon) = g.coordinates.expect("coordinates");
    assert!((lat - 22.54554).abs() < 1e-4 && (lon - 114.0683).abs() < 1e-4);
    assert_eq!(g.country, CountryCode::parse("CN"));
    // Without a city DB, city fields stay empty.
    assert_eq!(MmdbGeo::bundled().lookup(ip("1.0.32.1")).city, None);
}

#[test]
fn r_core_04_geo_missing_file_is_an_error() {
    assert!(
        MmdbGeo::default()
            .with_city_db("/nonexistent.mmdb")
            .is_err()
    );
}

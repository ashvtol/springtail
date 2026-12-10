//! Country, ASN and city lookup behind `GeoLookup` (R-CORE-04). Moved from Sniffnet's
//! `mmdb/` (readers + entry types), with city and coordinates added.
//! Reads MaxMind-format databases (the bundled DB-IP Lite files use it) and IPinfo databases.

use serde::{Deserialize, Serialize};
use std::net::IpAddr;

/// ISO 3166-1 alpha-2 country code, uppercase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CountryCode(pub [u8; 2]);

impl CountryCode {
    pub fn parse(s: &str) -> Option<Self> {
        let b = s.as_bytes();
        (b.len() == 2 && b.iter().all(u8::is_ascii_alphabetic))
            .then(|| CountryCode([b[0].to_ascii_uppercase(), b[1].to_ascii_uppercase()]))
    }

    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or("ZZ")
    }
}

impl std::fmt::Display for CountryCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Asn {
    pub number: u32,
    pub name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GeoInfo {
    pub country: Option<CountryCode>,
    pub asn: Option<Asn>,
    pub city: Option<String>,
    /// (latitude, longitude)
    pub coordinates: Option<(f64, f64)>,
}

pub trait GeoLookup: Send + Sync {
    fn lookup(&self, ip: IpAddr) -> GeoInfo;
}

/// Returns nothing; used when no database is available.
pub struct NoGeo;

impl GeoLookup for NoGeo {
    fn lookup(&self, _ip: IpAddr) -> GeoInfo {
        GeoInfo::default()
    }
}

enum Reader {
    Static(maxminddb::Reader<&'static [u8]>),
    Owned(maxminddb::Reader<Vec<u8>>),
}

impl Reader {
    fn lookup<'a, T: Deserialize<'a>>(&'a self, ip: IpAddr) -> Option<T> {
        match self {
            Reader::Static(r) => r.lookup(ip).and_then(|lr| lr.decode()).ok()?,
            Reader::Owned(r) => r.lookup(ip).and_then(|lr| lr.decode()).ok()?,
        }
    }
}

/// DB-IP Lite country database (CC BY 4.0); see `data/geo/SOURCE.md`.
pub const BUNDLED_COUNTRY_MMDB: &[u8] = include_bytes!("../data/geo/dbip-country-lite.mmdb");
/// DB-IP Lite ASN database (CC BY 4.0); see `data/geo/SOURCE.md`.
pub const BUNDLED_ASN_MMDB: &[u8] = include_bytes!("../data/geo/dbip-asn-lite.mmdb");

/// Credit the bundled databases' licence requires wherever their results are shown.
pub const BUNDLED_GEO_ATTRIBUTION: &str = "IP Geolocation by DB-IP (https://db-ip.com)";

/// `database_type` of each bundled database, for checking where the data comes from.
pub fn bundled_database_types() -> Vec<String> {
    [BUNDLED_COUNTRY_MMDB, BUNDLED_ASN_MMDB]
        .iter()
        .filter_map(|bytes| maxminddb::Reader::from_source(*bytes).ok())
        .map(|r| r.metadata().database_type.clone())
        .collect()
}

/// mmdb-backed lookup. Each database is optional; a single IPinfo "lite" or
/// "location" database can serve several roles.
#[derive(Default)]
pub struct MmdbGeo {
    country: Option<Reader>,
    asn: Option<Reader>,
    city: Option<Reader>,
}

#[derive(Debug, thiserror::Error)]
#[error("could not open mmdb {path}: {source}")]
pub struct GeoError {
    path: String,
    source: maxminddb::MaxMindDbError,
}

fn open(path: &str) -> Result<Reader, GeoError> {
    maxminddb::Reader::open_readfile(path)
        .map(Reader::Owned)
        .map_err(|source| GeoError {
            path: path.to_owned(),
            source,
        })
}

impl MmdbGeo {
    /// The DB-IP Lite country and ASN databases bundled with Springtail.
    pub fn bundled() -> Self {
        Self {
            country: maxminddb::Reader::from_source(BUNDLED_COUNTRY_MMDB)
                .ok()
                .map(Reader::Static),
            asn: maxminddb::Reader::from_source(BUNDLED_ASN_MMDB)
                .ok()
                .map(Reader::Static),
            city: None,
        }
    }

    pub fn with_country_db(mut self, path: &str) -> Result<Self, GeoError> {
        self.country = Some(open(path)?);
        Ok(self)
    }

    pub fn with_asn_db(mut self, path: &str) -> Result<Self, GeoError> {
        self.asn = Some(open(path)?);
        Ok(self)
    }

    /// City-level database (a MaxMind-format city database or IPinfo location). Optional.
    pub fn with_city_db(mut self, path: &str) -> Result<Self, GeoError> {
        self.city = Some(open(path)?);
        Ok(self)
    }
}

impl GeoLookup for MmdbGeo {
    fn lookup(&self, ip: IpAddr) -> GeoInfo {
        let country = self
            .country
            .as_ref()
            .and_then(|r| r.lookup::<CountryEntry>(ip))
            .and_then(|e| e.code());
        let asn = self
            .asn
            .as_ref()
            .and_then(|r| r.lookup::<AsnEntry>(ip))
            .and_then(|e| e.asn());
        let city_entry = self.city.as_ref().and_then(|r| r.lookup::<CityEntry>(ip));
        let (city, coordinates, city_country) = city_entry.map(|e| e.parts()).unwrap_or_default();
        GeoInfo {
            country: country.or(city_country),
            asn,
            city,
            coordinates,
        }
    }
}

// ---- entry types (MaxMind-format and IPinfo field names) ----

/// MaxMind format has `country: {iso_code}`; IPinfo has `country: "Thailand"` plus `country_code`.
#[derive(Deserialize)]
#[serde(untagged)]
enum CountryField<'a> {
    #[serde(borrow)]
    Iso(IsoCode<'a>),
    Name(#[allow(dead_code)] &'a str),
}

#[derive(Deserialize)]
struct CountryEntry<'a> {
    #[serde(borrow, default)]
    country: Option<CountryField<'a>>,
    #[serde(default)]
    country_code: Option<&'a str>,
}

#[derive(Deserialize)]
struct IsoCode<'a> {
    iso_code: Option<&'a str>,
}

impl CountryEntry<'_> {
    fn code(&self) -> Option<CountryCode> {
        self.country
            .as_ref()
            .and_then(|c| match c {
                CountryField::Iso(i) => i.iso_code,
                CountryField::Name(_) => None,
            })
            .or(self.country_code)
            .and_then(CountryCode::parse)
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum AsnCode<'a> {
    Int(u32),
    Str(&'a str),
}

#[derive(Deserialize)]
struct AsnEntry<'a> {
    #[serde(borrow, alias = "autonomous_system_number", alias = "asn")]
    code: Option<AsnCode<'a>>,
    #[serde(
        alias = "autonomous_system_organization",
        alias = "as_name",
        alias = "name"
    )]
    name: Option<&'a str>,
}

impl AsnEntry<'_> {
    fn asn(&self) -> Option<Asn> {
        let number = match self.code.as_ref()? {
            AsnCode::Int(n) => *n,
            AsnCode::Str(s) => s.trim_start_matches("AS").parse().ok()?,
        };
        Some(Asn {
            number,
            name: self.name.unwrap_or_default().to_owned(),
        })
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Coord<'a> {
    Num(f64),
    Str(&'a str),
}

impl Coord<'_> {
    fn value(&self) -> Option<f64> {
        match self {
            Coord::Num(n) => Some(*n),
            Coord::Str(s) => s.parse().ok(),
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CityName<'a> {
    Plain(&'a str),
    MaxMind {
        #[serde(borrow)]
        names: std::collections::BTreeMap<&'a str, &'a str>,
    },
}

#[derive(Deserialize)]
struct MaxMindLocation<'a> {
    #[serde(borrow)]
    latitude: Option<Coord<'a>>,
    #[serde(borrow)]
    longitude: Option<Coord<'a>>,
}

#[derive(Deserialize)]
struct CityEntry<'a> {
    #[serde(borrow, default)]
    city: Option<CityName<'a>>,
    #[serde(borrow, default)]
    latitude: Option<Coord<'a>>,
    #[serde(borrow, default)]
    longitude: Option<Coord<'a>>,
    #[serde(borrow, default)]
    location: Option<MaxMindLocation<'a>>,
    #[serde(borrow, default)]
    country_code: Option<&'a str>,
}

impl CityEntry<'_> {
    fn parts(&self) -> (Option<String>, Option<(f64, f64)>, Option<CountryCode>) {
        let city = match &self.city {
            Some(CityName::Plain(s)) => Some((*s).to_owned()),
            Some(CityName::MaxMind { names }) => names.get("en").map(|s| (*s).to_owned()),
            None => None,
        };
        let (lat, lon) = match &self.location {
            Some(l) => (l.latitude.as_ref(), l.longitude.as_ref()),
            None => (self.latitude.as_ref(), self.longitude.as_ref()),
        };
        let coords = lat.and_then(Coord::value).zip(lon.and_then(Coord::value));
        (city, coords, self.country_code.and_then(CountryCode::parse))
    }
}

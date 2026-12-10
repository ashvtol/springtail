//! World map of where traffic goes (S6-T5, R-MAP-01, R-MAP-02). Plain Rust; `map_view`
//! draws it.

use springtail_core::geo::CountryCode;
use springtail_core::snapshot::ConnectionInfo;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Northern and southern edges of the map, in degrees. Polar areas carry no traffic.
pub const NORTH: f32 = 84.;
pub const SOUTH: f32 = -58.;
/// Width : height of the projected map.
pub const ASPECT: f32 = 360. / (NORTH - SOUTH);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LatLon {
    pub lat: f32,
    pub lon: f32,
}

/// Equirectangular projection to the unit square: x from -180°..180°, y from NORTH..SOUTH.
pub fn project(p: LatLon) -> (f32, f32) {
    let x = (p.lon.clamp(-180., 180.) + 180.) / 360.;
    let y = (NORTH - p.lat.clamp(SOUTH, NORTH)) / (NORTH - SOUTH);
    (x, y)
}

/// Land outlines and one point per country, from Natural Earth (public domain).
pub struct World {
    land: Vec<Vec<LatLon>>,
    countries: HashMap<CountryCode, LatLon>,
    names: HashMap<CountryCode, String>,
}

impl World {
    pub fn bundled() -> &'static World {
        static WORLD: OnceLock<World> = OnceLock::new();
        WORLD.get_or_init(|| World::parse(include_str!("../../data/world.txt")))
    }

    /// Reads `world.txt` (see `scripts/update-map.py`). Bad lines are skipped.
    pub fn parse(text: &str) -> World {
        let mut land = Vec::new();
        let mut countries = HashMap::new();
        let mut names = HashMap::new();
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            match parts.next() {
                Some("C") => {
                    let (Some(code), Some(lat), Some(lon)) =
                        (parts.next(), parts.next(), parts.next())
                    else {
                        continue;
                    };
                    if let (Some(code), Ok(lat), Ok(lon)) =
                        (CountryCode::parse(code), lat.parse(), lon.parse())
                    {
                        countries.insert(code, LatLon { lat, lon });
                        let name = parts.collect::<Vec<_>>().join(" ");
                        if !name.is_empty() {
                            names.insert(code, name);
                        }
                    }
                }
                Some("L") => {
                    let ring: Vec<LatLon> = parts
                        .filter_map(|p| {
                            let (lon, lat) = p.split_once(',')?;
                            Some(LatLon {
                                lat: lat.parse().ok()?,
                                lon: lon.parse().ok()?,
                            })
                        })
                        .collect();
                    if ring.len() >= 3 {
                        land.push(ring);
                    }
                }
                _ => {}
            }
        }
        World {
            land,
            countries,
            names,
        }
    }

    pub fn land(&self) -> &[Vec<LatLon>] {
        &self.land
    }

    pub fn country_point(&self, code: CountryCode) -> Option<LatLon> {
        self.countries.get(&code).copied()
    }

    /// English name, e.g. "United Kingdom" for GB.
    pub fn country_name(&self, code: CountryCode) -> Option<&str> {
        self.names.get(&code).map(String::as_str)
    }
}

/// Parses an ISO 6709 pair as written in `zone.tab`: `±DDMM[SS]±DDDMM[SS]`.
fn parse_iso6709(s: &str) -> Option<LatLon> {
    let split = s[1..].find(['+', '-'])? + 1;
    let (lat, lon) = s.split_at(split);
    let part = |v: &str, deg_digits: usize| -> Option<f32> {
        let sign = match v.as_bytes().first()? {
            b'+' => 1.,
            b'-' => -1.,
            _ => return None,
        };
        let digits = &v[1..];
        if !digits.bytes().all(|b| b.is_ascii_digit())
            || !(digits.len() == deg_digits + 2 || digits.len() == deg_digits + 4)
        {
            return None;
        }
        let d: f32 = digits[..deg_digits].parse().ok()?;
        let m: f32 = digits[deg_digits..deg_digits + 2].parse().ok()?;
        let s: f32 = digits
            .get(deg_digits + 2..)
            .filter(|x| !x.is_empty())
            .map_or(Some(0.), |x| x.parse().ok())?;
        Some(sign * (d + m / 60. + s / 3600.))
    };
    Some(LatLon {
        lat: part(lat, 2)?,
        lon: part(lon, 3)?,
    })
}

/// Location of time zone `tz` (e.g. "Europe/London") in a `zone.tab` file's text.
pub fn home_from_zone_tab(tab: &str, tz: &str) -> Option<LatLon> {
    tab.lines().filter(|l| !l.starts_with('#')).find_map(|l| {
        let mut f = l.split('\t');
        let (_, coords, name) = (f.next()?, f.next()?, f.next()?);
        (name == tz).then(|| parse_iso6709(coords)).flatten()
    })
}

/// The user's approximate location: their time zone's main city, from macOS's zone table.
pub fn system_home() -> Option<LatLon> {
    let tz = jiff::tz::TimeZone::system();
    let name = tz.iana_name()?;
    let tab = std::fs::read_to_string("/usr/share/zoneinfo/zone.tab").ok()?;
    home_from_zone_tab(&tab, name)
}

/// One point on the map.
#[derive(Debug, Clone, PartialEq)]
pub struct Destination {
    pub at: LatLon,
    /// "US", or "Seattle, US" when the city is known.
    pub label: String,
    pub bytes: u64,
    pub connections: usize,
    /// Point radius in points, by traffic.
    pub radius: f32,
    /// False when something else is selected (R-MAP-02).
    pub highlighted: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapModel {
    pub home: Option<LatLon>,
    /// Busiest first.
    pub destinations: Vec<Destination>,
    /// Connections with no known location.
    pub unplaced: usize,
}

pub const MIN_RADIUS: f32 = 3.;
pub const MAX_RADIUS: f32 = 10.;

fn locate(c: &ConnectionInfo, world: &World) -> Option<(String, LatLon)> {
    let country = c.geo.country;
    if let Some((lat, lon)) = c.geo.coordinates {
        let label = match (&c.geo.city, country) {
            (Some(city), Some(cc)) => format!("{city}, {cc}"),
            (Some(city), None) => city.clone(),
            (None, Some(cc)) => cc.to_string(),
            (None, None) => format!("{lat:.1}, {lon:.1}"),
        };
        return Some((
            label,
            LatLon {
                lat: lat as f32,
                lon: lon as f32,
            },
        ));
    }
    let cc = country?;
    Some((cc.to_string(), world.country_point(cc)?))
}

impl MapModel {
    /// `selected`: the connections of the selected row, if any (R-MAP-02).
    pub fn build(
        connections: &[&ConnectionInfo],
        selected: Option<&[&ConnectionInfo]>,
        world: &World,
        home: Option<LatLon>,
    ) -> MapModel {
        let mut by_label: HashMap<String, Destination> = HashMap::new();
        let mut unplaced = 0;
        for c in connections {
            let Some((label, at)) = locate(c, world) else {
                unplaced += 1;
                continue;
            };
            let is_selected = selected.is_none_or(|s| s.iter().any(|x| x.key == c.key));
            let d = by_label.entry(label.clone()).or_insert(Destination {
                at,
                label,
                bytes: 0,
                connections: 0,
                radius: MIN_RADIUS,
                highlighted: false,
            });
            d.bytes += c.traffic.bytes_in + c.traffic.bytes_out;
            d.connections += 1;
            d.highlighted |= is_selected;
        }
        let mut destinations: Vec<Destination> = by_label.into_values().collect();
        destinations.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.label.cmp(&b.label)));
        let max = destinations.first().map_or(1, |d| d.bytes.max(1)) as f32;
        for d in &mut destinations {
            d.radius = MIN_RADIUS + (MAX_RADIUS - MIN_RADIUS) * (d.bytes as f32 / max).sqrt();
        }
        MapModel {
            home,
            destinations,
            unplaced,
        }
    }
}

/// `n + 1` projected points along a curve from `from` to `to`, bowing upward (toward the
/// top of the map) by a fifth of the distance between them.
pub fn arc_points(from: LatLon, to: LatLon, n: usize) -> Vec<(f32, f32)> {
    let (a, b) = (project(from), project(to));
    let dist = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
    let control = ((a.0 + b.0) / 2., (a.1 + b.1) / 2. - dist * 0.4);
    let n = n.max(1);
    (0..=n)
        .map(|i| {
            let t = i as f32 / n as f32;
            let u = 1. - t;
            (
                u * u * a.0 + 2. * u * t * control.0 + t * t * b.0,
                u * u * a.1 + 2. * u * t * control.1 + t * t * b.1,
            )
        })
        .collect()
}

//! Inspector panel content (R-MON-05).

use springtail_core::model::Traffic;
use springtail_core::snapshot::ConnectionInfo;

#[derive(Debug, Clone, PartialEq)]
pub struct Inspector {
    pub title: String,
    pub subtitle: String,
    /// (label, value) pairs, in display order.
    pub fields: Vec<(&'static str, String)>,
    /// Small print under the fields, e.g. where location data came from.
    pub footnote: Option<String>,
}

/// 1536 → "1.5 KB" (decimal units, as Finder does).
pub fn format_bytes(b: u64) -> String {
    const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    if b < 1000 {
        return format!("{b} bytes");
    }
    let mut v = b as f64;
    let mut u = 0;
    while v >= 1000.0 && u < UNITS.len() - 1 {
        v /= 1000.0;
        u += 1;
    }
    format!("{v:.1} {}", UNITS[u])
}

pub fn format_rate(bytes_per_sec: f64) -> String {
    format!("{}/s", format_bytes(bytes_per_sec.round() as u64))
}

/// ms since epoch → "2026-12-10 05:01:02 UTC".
pub fn format_time(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // civil-from-days (Howard Hinnant)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(mo <= 2);
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{m:02}:{s:02} UTC")
}

impl Inspector {
    pub fn for_connection(c: &ConnectionInfo) -> Self {
        let app = c.app.as_ref();
        let host = c
            .remote_name
            .clone()
            .unwrap_or_else(|| c.key.remote.ip.to_string());
        let asn = c
            .geo
            .asn
            .as_ref()
            .map_or_else(|| "—".to_owned(), |a| format!("AS{} {}", a.number, a.name));
        let country = match (&c.geo.country, &c.geo.city) {
            (Some(cc), Some(city)) => format!("{cc} · {city}"),
            (Some(cc), None) => cc.to_string(),
            _ => "Unknown".to_owned(),
        };
        Self {
            title: host.clone(),
            subtitle: app.map_or_else(|| "Unknown Process".to_owned(), |a| a.display_name.clone()),
            fields: vec![
                (
                    "App",
                    app.map_or_else(|| "Unknown Process".to_owned(), |a| a.display_name.clone()),
                ),
                (
                    "App Path",
                    app.map_or_else(|| "—".to_owned(), |a| a.path.display().to_string()),
                ),
                (
                    "Code Signature",
                    app.and_then(|a| a.signing_id.clone())
                        .unwrap_or_else(|| "—".into()),
                ),
                ("Remote Host", host),
                ("IP Address", c.key.remote.ip.to_string()),
                (
                    "Port",
                    c.key
                        .remote
                        .port
                        .map_or_else(|| "—".to_owned(), |p| p.to_string()),
                ),
                ("Protocol", c.key.protocol.to_string()),
                ("Service", c.service.to_string()),
                ("Country", country),
                ("ASN", asn),
                ("Data In", format_bytes(c.traffic.bytes_in)),
                ("Data Out", format_bytes(c.traffic.bytes_out)),
                ("First Seen", format_time(c.first_seen.0)),
                ("Last Seen", format_time(c.last_seen.0)),
            ],
            footnote: Some(format!(
                "Country and ASN: {}",
                springtail_core::geo::BUNDLED_GEO_ATTRIBUTION
            )),
        }
    }

    pub fn for_group(label: &str, kind: &str, t: Traffic, connections: usize) -> Self {
        Self {
            title: label.to_owned(),
            subtitle: kind.to_owned(),
            fields: vec![
                ("Connections", connections.to_string()),
                ("Data In", format_bytes(t.bytes_in)),
                ("Data Out", format_bytes(t.bytes_out)),
                ("Packets", (t.packets_in + t.packets_out).to_string()),
            ],
            footnote: None,
        }
    }
}

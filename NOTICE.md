# Notices

Springtail is licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

## Third-party code and data

| What | Where | Source | Licence |
|---|---|---|---|
| Sniffnet v1.6.0 (vendored, unmodified except three removed data files; see `vendor/UPSTREAM.md`) | `vendor/sniffnet/` | https://github.com/GyulyVGC/sniffnet | MIT OR Apache-2.0, © 2022 Bellini Giuliano |
| Network engine moved from Sniffnet (see `specs/001-core-extraction/MOVED.md`) | `crates/springtail-core/` | Sniffnet | MIT OR Apache-2.0, © 2022 Bellini Giuliano |
| Service categories | `crates/springtail-core/data/categories.txt` | Sniffnet | MIT OR Apache-2.0 |
| Port → service names | `crates/springtail-core/data/services.txt` | IANA Service Name and Transport Protocol Port Number Registry | Public domain (CC0), per IANA's licensing terms |
| IP-to-country and IP-to-ASN databases, built into the app | `crates/springtail-core/data/geo/` | [DB-IP](https://db-ip.com) Lite, release noted in `data/geo/SOURCE.md`, via `scripts/update-geo.sh` | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). IP Geolocation by DB-IP; the app credits DB-IP wherever it shows locations |
| World map outlines and country points | `crates/springtail-ui/data/world.txt` | Natural Earth v5.1.2 (1:110m land, 1:50m countries), via `scripts/update-map.py` | Public domain |
| IP-to-location sample databases (test fixtures) | `tests/fixtures/mmdb/` | Sniffnet's test resources, from IPinfo sample data | See IPinfo's terms; used for tests only |

The vendored Sniffnet tree keeps its own licence files, README and assets, including Sniffnet's logos, which remain under their original terms. Springtail does not ship them in its app. Sniffnet's bundled MaxMind GeoLite2 databases are not in this repository: their licence requires deleting copies within 30 days of each update, which a fixed copy can't meet. Earlier commits in this repository's history still contain them.

## Trademarks

Springtail is an independent project. It is not affiliated with or endorsed by Objective Development Software GmbH. "Little Snitch" is their trademark and is mentioned only to describe compatibility (for example `.lsrules` import) and comparison.

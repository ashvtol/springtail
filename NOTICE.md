# Notices

Springtail is licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

## Third-party code and data

| What | Where | Source | Licence |
|---|---|---|---|
| Sniffnet v1.6.0 (vendored, unmodified except one removed data file) | `vendor/sniffnet/` | https://github.com/GyulyVGC/sniffnet | MIT OR Apache-2.0, © 2022 Bellini Giuliano |
| Network engine moved from Sniffnet (see `specs/001-core-extraction/MOVED.md`) | `crates/springtail-core/` | Sniffnet | MIT OR Apache-2.0, © 2022 Bellini Giuliano |
| Service categories | `crates/springtail-core/data/categories.txt` | Sniffnet | MIT OR Apache-2.0 |
| Port → service names | `crates/springtail-core/data/services.txt` | IANA Service Name and Transport Protocol Port Number Registry | Public domain (CC0), per IANA's licensing terms |
| IP-to-location sample databases (test fixtures) | `tests/fixtures/mmdb/` | Sniffnet's test resources, from IPinfo sample data | See IPinfo's terms; used for tests only |

The vendored Sniffnet tree keeps its own licence files, README and assets, including Sniffnet's logos and the GeoLite2 databases under `vendor/sniffnet/resources/`, which remain under their original terms. Springtail does not ship them in its app.

## Trademarks

Springtail is an independent project. It is not affiliated with or endorsed by Objective Development Software GmbH. "Little Snitch" is their trademark and is mentioned only to describe compatibility (for example `.lsrules` import) and comparison.

# What moved from Sniffnet v1.6.0 into `springtail-core`

Keep this up to date, so upstream fixes in `vendor/sniffnet` can be carried over.

| Sniffnet (vendor/sniffnet) | Springtail | Notes |
|---|---|---|
| `lib/sniffnet-packet-parser` | used as-is (path dependency) | Not copied. Parses every packet. |
| `build.rs` (services/categories phf) | `crates/springtail-core/build.rs` | Same data and counts; `rustrict` name filter dropped (data is fixed). |
| `resources/services/{services,categories}.txt` | `crates/springtail-core/data/` | `categories.txt` copied. `services.txt` replaced with IANA's registry (see licence note below). |
| `networking/types/service_query.rs` | `src/service_query.rs` | Unchanged apart from the `Protocol` path. |
| `networking/types/service.rs`, `service_category.rs` | `src/service.rs` | iced icons/tooltips removed. |
| `networking/manage_packets.rs::get_service` | `Service::for_connection` | Same scoring (well-known port, remote bonus). Broadcast detection not carried over yet. |
| `mmdb/{asn,country}.rs`, `mmdb/types/*` | `src/geo.rs` | Behind `GeoLookup`; city + coordinates added; embeds DB-IP Lite country + ASN databases from `crates/springtail-core/data/geo/` (GeoLite2 replaced on 10 Dec 2026 for licence reasons; see NOTICE.md). |
| `networking/types/ip_blacklist.rs` | `src/blocklist.rs` (`IpBlocklist`) | Sync instead of tokio; reports invalid lines. Domain lists are new. |
| `networking/parse_packets.rs` (per-packet accounting) | `src/source.rs` (`PacketClassifier`, `Pcap*Source`) + `src/accounting.rs` | Connections are bidirectional (one row per connection, Little Snitch style); golden tests compare per-direction totals with Sniffnet's. |
| `networking/types/host.rs`, `data_info*.rs`, `info_traffic.rs` | `src/accounting.rs`, `src/snapshot.rs` | Replaced by `Traffic` and `CoreSnapshot`. |
| reverse DNS in `parse_packets.rs` | `src/rdns.rs` | Worker threads behind `DnsResolver`. |
| `networking/types/program*.rs` (listeners) | `model::AppIdentity` | Process lookup itself is not moved yet (see open items in spec 001). |

Not moved (UI or not needed yet): `gui/`, `chart/`, `countries/` flags, `notifications/`, `report/` sorting, IPFIX, `combobox_data_states.rs`, `data_representation.rs`.

**Licence note (resolved 10 Dec 2026):** Sniffnet's `services.txt` is generated from nmap's `nmap-services` (Nmap Public Source License, GPL-based), which doesn't fit constitution rule 5. Springtail's copy is now generated from IANA's Service Name and Port Number Registry, which IANA and the IETF Trust dedicate to the public domain (CC0), by `scripts/update-services.py`. It has about 11,500 TCP/UDP entries versus nmap's 12,093; nmap's unofficial extras (810 ports) are gone and some names follow IANA (8080/tcp is `http-alt`, not `http-proxy`). IANA names that Sniffnet's `categories.txt` doesn't list fall into the Other category. The nmap file is also removed from `vendor/sniffnet` (see `vendor/UPSTREAM.md`).

# What moved from Sniffnet v1.6.0 into `springtail-core`

Keep this up to date, so upstream fixes in `vendor/sniffnet` can be carried over.

| Sniffnet (vendor/sniffnet) | Springtail | Notes |
|---|---|---|
| `lib/sniffnet-packet-parser` | used as-is (path dependency) | Not copied. Parses every packet. |
| `build.rs` (services/categories phf) | `crates/springtail-core/build.rs` | Same data and counts; `rustrict` name filter dropped (data is fixed). |
| `resources/services/{services,categories}.txt` | `crates/springtail-core/data/` | Copied. Source is nmap-services (see licence note below). |
| `networking/types/service_query.rs` | `src/service_query.rs` | Unchanged apart from the `Protocol` path. |
| `networking/types/service.rs`, `service_category.rs` | `src/service.rs` | iced icons/tooltips removed. |
| `networking/manage_packets.rs::get_service` | `Service::for_connection` | Same scoring (well-known port, remote bonus). Broadcast detection not carried over yet. |
| `mmdb/{asn,country}.rs`, `mmdb/types/*` | `src/geo.rs` | Behind `GeoLookup`; city + coordinates added; GeoLite2 DBs embedded from `vendor/sniffnet/resources/DB`. |
| `networking/types/ip_blacklist.rs` | `src/blocklist.rs` (`IpBlocklist`) | Sync instead of tokio; reports invalid lines. Domain lists are new. |
| `networking/parse_packets.rs` (per-packet accounting) | `src/source.rs` (`PacketClassifier`, `Pcap*Source`) + `src/accounting.rs` | Connections are bidirectional (one row per connection, Little Snitch style); golden tests compare per-direction totals with Sniffnet's. |
| `networking/types/host.rs`, `data_info*.rs`, `info_traffic.rs` | `src/accounting.rs`, `src/snapshot.rs` | Replaced by `Traffic` and `CoreSnapshot`. |
| reverse DNS in `parse_packets.rs` | `src/rdns.rs` | Worker threads behind `DnsResolver`. |
| `networking/types/program*.rs` (listeners) | `model::AppIdentity` | Process lookup itself is not moved yet (see open items in spec 001). |

Not moved (UI or not needed yet): `gui/`, `chart/`, `countries/` flags, `notifications/`, `report/` sorting, IPFIX, `combobox_data_states.rs`, `data_representation.rs`.

**Licence note:** `services.txt` is generated from nmap's `nmap-services`, which nmap ships under the Nmap Public Source License (GPL-based). Sniffnet redistributes it. Before v0.1, check whether this file is fine for an MIT/Apache project (constitution rule 5) or replace it with IANA's port registry.

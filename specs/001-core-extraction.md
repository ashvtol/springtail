# 001 · Extract a UI-free core from Sniffnet

Status: Approved (10 Dec 2026) · Milestone S1 · Size about 2 weeks

## Context
Sniffnet's backend is good, but about 65 files import `iced`, including some under `networking/` (`program_lookup.rs`, `service_category.rs`, `data_representation.rs`, `combobox_data_states.rs`). We move the engine into `springtail-core` with no UI dependency, keeping Sniffnet's own tests (it has tests in about 41 files) as our safety net.

## Requirements
- **R-CORE-01** `springtail-core` SHALL NOT depend on `iced`, `gpui` or any UI crate (checked by `cargo tree`).
- **R-CORE-02** The core SHALL take flow events through a `FlowSource` trait, with a pcap implementation and a fake implementation.
- **R-CORE-03** WHEN a flow event arrives, the core SHALL update per-connection, per-host, per-app, per-service and per-country byte and packet totals.
- **R-CORE-04** The core SHALL look up country, ASN and (when the DB is present) city and lat/long for a remote IP through a `GeoLookup` trait backed by mmdb files (bundled: DB-IP Lite country and ASN, CC BY 4.0; optional: a MaxMind-format or IPinfo city database).
- **R-CORE-05** The core SHALL resolve reverse DNS asynchronously and SHALL NOT block flow accounting while waiting.
- **R-CORE-06** The core SHALL map a port + protocol to a service name from IANA's port registry and to one of Sniffnet's 20 categories (Other when Sniffnet has none). _(Changed 10 Dec 2026 from "Sniffnet's 6000+ services": that list came from nmap and isn't MIT/Apache; see MOVED.md.)_
- **R-CORE-07** The core SHALL parse IP blocklists (single IPs and CIDR) and domain blocklists (hosts file, plain list, AdGuard `||domain^`) and report invalid lines without failing.
- **R-CORE-08** The core SHALL publish a snapshot (`CoreSnapshot`) at a fixed interval (default 1 s) over a channel, with no UI types in it.
- **R-CORE-09** Process info in the core SHALL be a plain `AppIdentity { pid, path, signing_id?, team_id?, display_name }`; icons are loaded by the UI.
- **R-CORE-10** WHEN a pcap fixture is replayed, the totals SHALL match Sniffnet v1.6.0's totals for the same file (golden test).

## Design
- Move, don't rewrite: `networking/` (minus widgets), `mmdb/`, `report/` search logic, `ip_blacklist.rs`, services tables (`build.rs` + `phf`), IPFIX. Widget code goes into `springtail-ui` later.
- Add `Clock` trait so time-based logic (intervals, TTLs) is testable.
- Keep a file `MOVED.md` in this spec's folder listing old path → new path, to make pulling upstream fixes easier.

## Test plan
| Req | Test |
|---|---|
| R-CORE-01 | `r_core_01_no_ui_deps` runs `cargo tree -p springtail-core` and fails on iced/gpui |
| R-CORE-02/03 | `r_core_03_accounting_*` with `FakeFlowSource` scripted events (rstest table) |
| R-CORE-04 | `r_core_04_geo_*` using Sniffnet's `ipinfo_*_sample.mmdb` fixtures |
| R-CORE-05 | `r_core_05_rdns_does_not_block` with a fake resolver that never answers |
| R-CORE-06 | `r_core_06_service_lookup_*` table tests (443/tcp → https, etc.) |
| R-CORE-07 | `r_core_07_blocklist_*` with Sniffnet's blacklist fixtures + new domain fixtures; `proptest` that parsing never panics |
| R-CORE-08 | `r_core_08_snapshot_interval` with fake `Clock` |
| R-CORE-09 | compile-level: `AppIdentity` has no UI fields; `insta` snapshot of its serde form |
| R-CORE-10 | `r_core_10_golden_pcap` with 2–3 small checked-in `.pcap` files |

## Tasks
- S1-T1 Write golden tests against the fork first (R-CORE-10), so the move is covered
- S1-T2 `FlowSource` + `Clock` traits and fakes (R-CORE-02)
- S1-T3 Move accounting, keep tests green (R-CORE-03, R-CORE-08)
- S1-T4 Move geo/ASN behind `GeoLookup`, add city lookup (R-CORE-04)
- S1-T5 Async rDNS (R-CORE-05)
- S1-T6 Services table (R-CORE-06)
- S1-T7 Blocklist parsers incl. domain formats (R-CORE-07)
- S1-T8 Replace `listeners::Process` + iced icon handles with `AppIdentity` (R-CORE-09)
- S1-T9 Dependency guard test (R-CORE-01)

## Done when
Golden pcap totals match Sniffnet's, `springtail-core` builds and tests on Linux with no UI crates, and coverage ≥ 85%.

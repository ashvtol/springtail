# 002 · GPUI network monitor (Sniffnet parity)

Status: Approved (10 Dec 2026) · Milestone S2 · Size about 3 weeks

## Context
The first visible product: a GPUI app showing live traffic from `springtail-core`. No blocking yet. This proves GPUI works for dense, fast-updating tables before we depend on it for alerts.

UI follows [008-ui-design-system](008-ui-design-system.md): the Monitor window is the three-pane layout from its screen map (sidebar · map + connection list · inspector), with a unified toolbar.

## Requirements
- **R-MON-01** The main window SHALL have a sidebar (All, Apps, Domains, Countries), a connection list and an inspector panel.
- **R-MON-02** WHEN a `CoreSnapshot` arrives, the connection list SHALL update without losing the user's selection or scroll position.
- **R-MON-03** The connection list SHALL stay responsive (frame time < 16 ms) with 10,000 rows (virtualised list).
- **R-MON-04** The user SHALL be able to group connections as a tree: app → domain → host, or country → domain → app.
- **R-MON-05** WHEN a row is selected, the inspector SHALL show app identity, remote host, IP, port, protocol, service, country, ASN, bytes in/out and first/last seen.
- **R-MON-06** The window SHALL show a live traffic chart (bytes/s in and out, last 5 minutes).
- **R-MON-07** WHEN the user types in search, the list SHALL filter by app, host, IP, port, service or country (plain text for now; tokens come in S6).
- **R-MON-08** The app SHALL support light and dark appearance and the user's accent colour, following the system setting (see R-UI-02).
- **R-MON-09** The user SHALL be able to mark a host, app or service as a favourite (from Sniffnet).
- **R-MON-10** The user SHALL be able to export the current capture to PCAP and import a PCAP for viewing (from Sniffnet).

## Design
- `springtail-ui` never reads core types directly. A `MonitorViewModel` (plain Rust, unit-testable) turns `CoreSnapshot` into rows and tree nodes. GPUI views render the view model.
- Use `gpui-component` for `Table`/`List` (virtualised), `Tree`, `Input`, chart (or a custom `canvas` path chart).
- Stable row IDs (hash of 5-tuple + app) keep selection across updates.

## Test plan
| Req | Test |
|---|---|
| R-MON-01 | `#[gpui::test] r_mon_01_layout_has_sidebar_list_inspector` |
| R-MON-02 | `r_mon_02_selection_survives_update` (view-model unit test) + gpui test |
| R-MON-03 | `criterion` bench `r_mon_03_render_10k_rows` with a budget; manual check with GPUI frame stats |
| R-MON-04 | `r_mon_04_grouping_*` view-model tests, `insta` snapshots of trees |
| R-MON-05 | `r_mon_05_inspector_fields` gpui test with fixed snapshot |
| R-MON-06 | `r_mon_06_chart_series_window` (view-model: 300 points, oldest dropped) |
| R-MON-07 | `r_mon_07_search_*` rstest table |
| R-MON-08 | `r_mon_08_follows_system_appearance` (fake appearance source) |
| R-MON-09 | `r_mon_09_favourite_toggle_persists` |
| R-MON-10 | `r_mon_10_pcap_roundtrip` (core) + manual UI check |

## Tasks
- S2-T1 `MonitorViewModel` with tests (R-MON-02, 04, 07)
- S2-T2 Window layout (R-MON-01)
- S2-T3 Virtualised connection list + bench (R-MON-03)
- S2-T4 Inspector (R-MON-05)
- S2-T5 Traffic chart (R-MON-06)
- S2-T6 Theme + appearance (R-MON-08)
- S2-T7 Favourites, PCAP import/export (R-MON-09, 10)
- S2-T8, S2-T9 Table behaviours and layout persistence from spec 008 (R-UI-08, 09, 11)

## Done when
Running Springtail on a Mac shows live connections, grouped and searchable, with a chart, in light and dark mode.

# 006 · Monitor polish: history, map, connection log, Control Center

Status: Approved (10 Dec 2026) · Milestone S6 · Size about 2 weeks

_Scope change (10 Dec 2026): S4 (the filter extension) is blocked on Xcode and Apple's entitlement, so the parts that show firewall verdicts moved to [006b-monitor-firewall-views](006b-monitor-firewall-views.md), which waits for S4. Everything left here works on monitor data alone._

UI follows [008-ui-design-system](008-ui-design-system.md): the Log is a toolbar tab in the Monitor window; the Control Center is a menu bar popover with a widget grid that can be detached.

## Requirements
**History**
- **R-HIS-01** The system SHALL store traffic totals per app, host and country in SQLite, rolled up per minute (kept 7 days), per hour (kept 90 days) and per day (kept 12 months).
- **R-HIS-02** The traffic chart SHALL page through day, week, month and year views, with hover showing the values and top apps at that time.
- **R-HIS-03** The history database SHALL stay under 200 MB after 12 months of typical use (checked with a synthetic load test).

**Map**
- **R-MAP-01** The monitor SHALL show a world map with a point per remote location and an arc from the user's location, sized by traffic.
- **R-MAP-02** WHEN the user selects an app or connection, the map SHALL highlight only its destinations.

**Search tokens**
- **R-SRC-01** Search SHALL support tokens: `app:`, `host:`, `country:`, `city:`, `port:`, `incoming`, `since:` (e.g. `since:1h`). (The `denied` token is in 006b.)

**Control Center (menu bar)**
- **R-CC-01** The menu bar popover SHALL show: a traffic graph for the last few minutes with hover inspection, top apps by traffic, and the DNS lookup count. (Recently denied connections, temporary allow, and the mode and profile switchers are in 006b.)
- **R-CC-02** The user SHALL be able to choose, reorder and resize Control Center widgets.
- **R-CC-03** The user SHALL be able to detach the Control Center into a floating window that stays on top.

## Design notes
- `springtail-store` crate with `rusqlite`, schema migrations tested (`r_his_*`). Writes batched every 5 s off the UI thread.
- Map: GPUI `canvas` with a bundled simplified world outline (Natural Earth, public domain), equirectangular projection; projection math unit-tested.
- Token parser is a small `nom` grammar (Sniffnet already uses `nom`).

## Test plan (highlights)
- `r_his_01_rollup_*` with fake clock; `r_his_03_size_after_synthetic_year` (ignored by default, run nightly)
- `r_map_01_projection_*` (known lat/long → x/y)
- `r_src_01_token_parser_*` rstest table + proptest "parser never panics"
- GPUI tests for each widget rendering fixed data

## Tasks
S6-T1 store + rollups · S6-T2 history chart · S6-T4 token search · S6-T5 map · S6-T6 Control Center widgets · S6-T7 widget layout + detach. (S6-T3 connection log and S6-T8 temporary allow moved to 006b.)

## As built

### History store and chart (S6-T1, S6-T2; 10 Dec 2026)
- **Store** (`springtail-store`): byte totals per app, host and country in three rollup tables (minute, hour, day), keys interned in a `keys` table. Buckets are UTC. Schema version is `PRAGMA user_version`; a file from a newer Springtail is refused, never rewritten.
- **Recording**: a `springtail-history` thread sits between the capture engine and the window, passes every snapshot on, turns cumulative totals into per-key deltas (a total that drops, or a key that was evicted and comes back, counts from zero), writes every 5 s of snapshot time and prunes hourly. History errors are logged; monitoring carries on (fail open).
- **What is recorded**: live capture goes to `history.sqlite`. Demo mode uses its own `demo-history.sqlite`, seeded once with a year of made-up app traffic. Imported capture files are not recorded.
- **Size** (R-HIS-03): a release-only test models a year of use (12 of 40 apps, 60 hosts and 12 countries active per minute; 300 new hosts a day) and measured 77.9 MB on disk.
- **Chart**: opened with ⌘Y, View ▸ Traffic History, or a click on the live chart; it sits under the toolbar. Ranges are rolling windows that end with the current bucket: Day (24 hourly bars), Week (168 hourly), Month (30 daily), Year (365 daily). ‹ › page by one whole range, back as far as that resolution is kept (90 days of hours, a year of days). Labels use local time; daily bars are UTC days.
- **Hover**: the bar under the pointer is found from the pointer's position over the chart (GPUI keeps the last pointer position when the pointer leaves the window, so per-bar hover never ends; a mouse-exit listener clears it). Shows the bar's time, in/out bytes and its top three apps.

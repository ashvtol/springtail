# 006 · Monitor polish: history, map, connection log, Control Center

Status: Draft · Milestone S6 · Size about 3 weeks

UI follows [008-ui-design-system](008-ui-design-system.md): the Log is a toolbar tab in the Monitor window; the Control Center is a menu bar popover with a widget grid that can be detached.

## Requirements
**History**
- **R-HIS-01** The system SHALL store traffic totals per app, host and country in SQLite, rolled up per minute (kept 7 days), per hour (kept 90 days) and per day (kept 12 months).
- **R-HIS-02** The traffic chart SHALL page through day, week, month and year views, with hover showing the values and top apps at that time.
- **R-HIS-03** The history database SHALL stay under 200 MB after 12 months of typical use (checked with a synthetic load test).

**Connection log**
- **R-LOG-01** The connection log SHALL list flow events in time order with time, app, remote, port, verdict and rule, for all apps or one app.
- **R-LOG-02** From a log row, the user SHALL be able to allow or deny that connection (creates a rule).
- **R-LOG-03** The log SHALL keep at least the last 100,000 events, oldest dropped first.

**Map**
- **R-MAP-01** The monitor SHALL show a world map with a point per remote location and an arc from the user's location, sized by traffic.
- **R-MAP-02** WHEN the user selects an app or connection, the map SHALL highlight only its destinations.

**Search tokens**
- **R-SRC-01** Search SHALL support tokens: `app:`, `host:`, `country:`, `city:`, `port:`, `denied`, `incoming`, `since:` (e.g. `since:1h`).

**Control Center (menu bar)**
- **R-CC-01** The menu bar popover SHALL show: traffic graph for the last few minutes with hover inspection, recently denied connections with a "temporarily allow" action, top apps by traffic, DNS lookup count, current mode and profile switchers.
- **R-CC-02** The user SHALL be able to choose, reorder and resize Control Center widgets.
- **R-CC-03** The user SHALL be able to detach the Control Center into a floating window that stays on top.
- **R-CC-04** "Temporarily allow" SHALL create an allow rule that expires after a chosen time (default 15 min).

## Design notes
- `springtail-store` crate with `rusqlite`, schema migrations tested (`r_his_*`). Writes batched every 5 s off the UI thread.
- Map: GPUI `canvas` with a bundled simplified world outline (Natural Earth, public domain), equirectangular projection; projection math unit-tested.
- Token parser is a small `nom` grammar (Sniffnet already uses `nom`).

## Test plan (highlights)
- `r_his_01_rollup_*` with fake clock; `r_his_03_size_after_synthetic_year` (ignored by default, run nightly)
- `r_log_03_ring_buffer_drops_oldest` (proptest)
- `r_map_01_projection_*` (known lat/long → x/y)
- `r_src_01_token_parser_*` rstest table + proptest "parser never panics"
- `r_cc_04_temp_allow_expires` (fake clock)
- GPUI tests for each widget rendering fixed data

## Tasks
S6-T1 store + rollups · S6-T2 history chart · S6-T3 connection log · S6-T4 token search · S6-T5 map · S6-T6 Control Center widgets · S6-T7 widget layout + detach · S6-T8 temporary allow.

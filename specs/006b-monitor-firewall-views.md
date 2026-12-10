# 006b · Monitor views that need the firewall: connection log, denied connections, temporary allow

Status: Draft · Split from [006-monitor-polish](006-monitor-polish.md) on 10 Dec 2026 · Depends on S4 (verdicts from the filter extension) · Size about 1 week

These requirements show or act on allow/deny verdicts, which only exist once the filter extension (S4) runs. They keep their original IDs.

## Requirements
**Connection log**
- **R-LOG-01** The connection log SHALL list flow events in time order with time, app, remote, port, verdict and rule, for all apps or one app.
- **R-LOG-02** From a log row, the user SHALL be able to allow or deny that connection (creates a rule).
- **R-LOG-03** The log SHALL keep at least the last 100,000 events, oldest dropped first.

**Search**
- **R-SRC-02** Search SHALL support a `denied` token that shows only denied connections.

**Control Center**
- **R-CC-05** The menu bar popover SHALL show recently denied connections with a "temporarily allow" action, and switchers for the current mode and profile.
- **R-CC-04** "Temporarily allow" SHALL create an allow rule that expires after a chosen time (default 15 min).

## Test plan (highlights)
- `r_log_03_ring_buffer_drops_oldest` (proptest)
- `r_cc_04_temp_allow_expires` (fake clock; uses `Lifetime::Until` from spec 003)

## Tasks
S6-T3 connection log · S6-T8 temporary allow · denied token · popover denied list and switchers.

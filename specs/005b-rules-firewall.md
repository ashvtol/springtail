# 005b · Rules features that need the filter extension

Status: Draft · Split from [005-rules-profiles-blocklists](005-rules-profiles-blocklists.md) on 10 Dec 2026 · Depends on S4 (filter extension and its IPC) · Size about 1 week

These need the extension running: it receives the rules, counts hits, and blocks traffic. R-PRF-02/03 keep their IDs; the others are the firewall halves of S5 requirements.

## Requirements
- **R-RUI-06** Rule changes SHALL reach the extension within 1 s.
- **R-RUI-07** The rules table SHALL show each rule's hits and when it was last used (R-RULES-07 counters from the extension).
- **R-RUI-08** The search field SHALL also offer quick filters for recently used and unused rules.
- **R-PRF-02** WHEN the user joins a Wi-Fi network linked to a profile, the system SHALL switch to that profile automatically.
- **R-PRF-03** WHEN the user joins an unknown Wi-Fi network, the system SHALL ask once which profile to use for it.
- **R-BLK-05** Enabled blocklists SHALL be enforced by the extension (R-RULES-11).

## Design notes
- Wi-Fi SSID via CoreWLAN in the host (needs Location permission on recent macOS), behind a `NetworkWatcher` trait.

## Test plan
| Req | Test |
|---|---|
| R-RUI-06 | `r_rui_06_edit_sends_rules_changed` (view model + fake IPC) |
| R-RUI-07 | `r_rui_07_table_shows_hits` |
| R-RUI-08 | `r_rui_08_quick_filters_usage` |
| R-PRF-02 | `r_prf_02_switch_on_ssid` with fake `NetworkWatcher` |
| R-PRF-03 | `r_prf_03_unknown_ssid_prompts` |
| R-BLK-05 | `r_blk_05_enabled_lists_reach_extension` |

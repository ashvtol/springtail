# 005 · Rules UI, groups, profiles, blocklists

Status: Approved (10 Dec 2026) · Milestone S5 · Size about 3–4 weeks

_Scope change (10 Dec 2026): the parts that need the filter extension (S4) moved to [005b-rules-firewall](005b-rules-firewall.md): sending rule changes to the extension (R-RUI-06), hit counts and last-used times (R-RUI-07), the quick filters built on them (R-RUI-08), Wi-Fi profile switching (R-PRF-02, R-PRF-03) and enforcing blocklists (R-BLK-05). What stays here is the rule library and everything the user does with it: rules, groups, subscriptions, profiles, the blocklist catalogue and downloads, and the monitor's matching rules._

UI follows [008-ui-design-system](008-ui-design-system.md): the Rules window is three-pane (sidebar with Profiles / Rule Groups / Subscriptions / Blocklists · rules table · rule inspector), with ＋/－ buttons and confirmation sheets.

## Requirements
**Rules window**
- **R-RUI-01** The rules window SHALL list rules with columns action, process, remote, port/protocol and group, and a detail pane to edit the selected rule. (Hits and last used: R-RUI-07 in 005b.)
- **R-RUI-02** The user SHALL be able to create, edit, duplicate, disable and delete rules; changes SHALL be saved at once. (Reaching the extension: R-RUI-06 in 005b.)
- **R-RUI-03** The search field SHALL offer quick filters: recently changed, deny rules, disabled rules, redundant rules. (Recently used and unused: R-RUI-08 in 005b.)
- **R-RUI-04** WHEN the user deletes or edits a rule, the system SHALL support undo.

**Groups and subscriptions**
- **R-GRP-01** Rules SHALL belong to a group; groups SHALL be switchable on/off as a whole.
- **R-GRP-02** WHEN the user subscribes to a rule group URL (`.lsrules`-compatible JSON), the system SHALL download it, show its rules read-only, and refresh it on a schedule.
- **R-GRP-03** WHEN a subscription download fails, the system SHALL keep the last good copy and show the error.

**Profiles**
- **R-PRF-01** A profile SHALL be a named set of enabled groups plus a mode; exactly one profile SHALL be active.

**Blocklists**
- **R-BLK-01** The system SHALL offer a built-in catalogue of free community blocklists (ads, malware, tracking, fraud), each with name, source URL, licence and entry count.
- **R-BLK-02** WHEN a blocklist is enabled, the system SHALL download and parse it (R-CORE-07), keep the parsed copy, and show its entry count and any invalid lines. (Enforcing it: R-BLK-05 in 005b.)
- **R-BLK-03** The system SHALL update enabled blocklists hourly, daily or weekly as chosen, using HTTP caching (ETag/If-Modified-Since).
- **R-BLK-04** The user SHALL be able to add a custom blocklist by URL or local file.

**Inspector link**
- **R-RUI-05** WHEN a connection is selected in the monitor, the inspector SHALL list the rules that match it and let the user open or edit them (LS7's "rules at a glance").

## Design notes
- The rule library lives in `springtail-rules` (`library.rs`), because the extension will load the same file: rule groups (local or subscribed), profiles, the active profile, app groups and blocklist settings. `Library::effective()` gives the `Ruleset` and `Mode` the engine runs, from the groups the active profile enables. Saved as JSON in Application Support.
- A `RulesViewModel` with undo stack (command pattern), unit-tested without GPUI.
- Wi-Fi SSID via CoreWLAN in the host (needs Location permission on recent macOS); behind a `NetworkWatcher` trait.
- Fetching via `ureq` (see Findings) behind a `Fetcher` trait; tests use a fake fetcher with fixtures.
- Blocklist catalogue is a JSON file in the repo, reviewed by hand; include licence per list.

## Test plan (highlights)
- `r_rui_02_edits_are_saved` (view model + temp file)
- `r_rui_03_quick_filters_*` rstest table
- `r_rui_04_undo_redo_*` property: any sequence of edits followed by full undo = original ruleset (`proptest`)
- `r_grp_02_subscription_refresh` / `r_grp_03_keeps_last_good` with fake fetcher + fake clock
- `r_prf_01_effective_rules_follow_profile`
- `r_blk_03_uses_etag` (fake fetcher returns 304)
- `r_rui_05_inspector_lists_matching_rules`
- GPUI tests for rules window layout and editing (`r_rui_01_*`)

## Tasks
S5-T1 rules view model + undo · S5-T2 rules window · S5-T3 quick filters · S5-T4 groups · S5-T5 subscriptions · S5-T6 profiles · S5-T7 Wi-Fi switching (moved to 005b) · S5-T8 blocklist catalogue + updates · S5-T9 custom lists · S5-T10 inspector "matching rules".

## Done when
Users can manage rules, groups, subscriptions, profiles and blocklists from the UI, everything is saved, and the monitor shows which rules match a connection. (Wi-Fi switching and real blocking: 005b.)

## Findings (10 Dec 2026, during S5)
- **HTTP client.** `ureq` 3 with `native-tls-no-default`, using macOS's own TLS and trust store (`RootCerts::PlatformVerifier`). `reqwest`'s default TLS and ureq's rustls path both pull in `webpki-root-certs` (CDLA-Permissive-2.0), which our MIT/Apache-only rule excludes. Downloads are https only, capped at 200 MB, with ETag and If-Modified-Since; checked by hand against live lists (`examples/fetch_check.rs`), including a 304.
- **Refresher.** Checks every 5 minutes, runs one pass at a time, and checks again when a pass ends, so a Refresh Now pressed mid-pass isn't lost. A failed download keeps the last good copy and shows the error. `--demo` stays offline and says so.
- **Catalogue** (`crates/springtail-rules/catalogue/blocklists.json`), licences checked at the source:
  - Block List Project ads, tracking, malware, fraud: Unlicense. About 236k, 144k, 2.66M, 285k entries.
  - StevenBlack unified hosts: MIT. About 88k entries; 6 IPv6 `localhost`-style lines are reported as skipped.
  - abuse.ch Feodo Tracker recommended C2 IPs: CC0 (abuse.ch terms §3.4). Real but very small at present (1 entry on 10 Dec 2026).
  - URLhaus was left out: its plain-text feed answered 410 Gone.
- **Lists that could be added later** if their licence fits: none checked yet; HaGeZi (GPL-3.0) and EasyList (GPL-3.0 or CC BY-SA 3.0) don't fit.

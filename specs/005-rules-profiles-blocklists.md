# 005 · Rules UI, groups, profiles, blocklists

Status: Draft · Milestone S5 · Size about 3–4 weeks

UI follows [008-ui-design-system](008-ui-design-system.md): the Rules window is three-pane (sidebar with Profiles / Rule Groups / Subscriptions / Blocklists · rules table · rule inspector), with ＋/－ buttons and confirmation sheets.

## Requirements
**Rules window**
- **R-RUI-01** The rules window SHALL list rules with columns action, process, remote, port/protocol, hits, last used, and a detail pane to edit the selected rule.
- **R-RUI-02** The user SHALL be able to create, edit, duplicate, disable and delete rules; changes SHALL reach the extension within 1 s.
- **R-RUI-03** The search field SHALL offer quick filters: recently changed, recently used, unused, deny rules, redundant rules.
- **R-RUI-04** WHEN the user deletes or edits a rule, the system SHALL support undo.

**Groups and subscriptions**
- **R-GRP-01** Rules SHALL belong to a group; groups SHALL be switchable on/off as a whole.
- **R-GRP-02** WHEN the user subscribes to a rule group URL (`.lsrules`-compatible JSON), the system SHALL download it, show its rules read-only, and refresh it on a schedule.
- **R-GRP-03** WHEN a subscription download fails, the system SHALL keep the last good copy and show the error.

**Profiles**
- **R-PRF-01** A profile SHALL be a named set of enabled groups plus a mode; exactly one profile SHALL be active.
- **R-PRF-02** WHEN the user joins a Wi-Fi network linked to a profile, the system SHALL switch to that profile automatically.
- **R-PRF-03** WHEN the user joins an unknown Wi-Fi network, the system SHALL ask once which profile to use for it.

**Blocklists**
- **R-BLK-01** The system SHALL offer a built-in catalogue of free community blocklists (ads, malware, tracking, fraud), each with name, source URL, licence and entry count.
- **R-BLK-02** WHEN a blocklist is enabled, the system SHALL download, parse (R-CORE-07) and enforce it (R-RULES-11).
- **R-BLK-03** The system SHALL update enabled blocklists hourly, daily or weekly as chosen, using HTTP caching (ETag/If-Modified-Since).
- **R-BLK-04** The user SHALL be able to add a custom blocklist by URL or local file.

**Inspector link**
- **R-RUI-05** WHEN a connection is selected in the monitor, the inspector SHALL list the rules that match it and let the user open or edit them (LS7's "rules at a glance").

## Design notes
- A `RulesViewModel` with undo stack (command pattern), unit-tested without GPUI.
- Wi-Fi SSID via CoreWLAN in the host (needs Location permission on recent macOS); behind a `NetworkWatcher` trait.
- Fetching via `reqwest` behind a `Fetcher` trait; tests use a fake fetcher with fixtures.
- Blocklist catalogue is a JSON file in the repo, reviewed by hand; include licence per list.

## Test plan (highlights)
- `r_rui_02_edit_sends_rules_changed` (view model + fake IPC)
- `r_rui_03_quick_filters_*` rstest table
- `r_rui_04_undo_redo_*` property: any sequence of edits followed by full undo = original ruleset (`proptest`)
- `r_grp_02_subscription_refresh` / `r_grp_03_keeps_last_good` with fake fetcher + fake clock
- `r_prf_02_switch_on_ssid` / `r_prf_03_unknown_ssid_prompts` with fake `NetworkWatcher`
- `r_blk_03_uses_etag` (fake fetcher returns 304)
- `r_rui_05_inspector_lists_matching_rules`
- GPUI tests for rules window layout and editing (`r_rui_01_*`)

## Tasks
S5-T1 rules view model + undo · S5-T2 rules window · S5-T3 quick filters · S5-T4 groups · S5-T5 subscriptions · S5-T6 profiles · S5-T7 Wi-Fi switching · S5-T8 blocklist catalogue + updates · S5-T9 custom lists · S5-T10 inspector "matching rules".

## Done when
Users can manage everything about rules from the UI, profiles switch on Wi-Fi change, and enabled blocklists block real traffic on the dev Mac.

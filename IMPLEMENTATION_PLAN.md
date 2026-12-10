# Springtail: implementation plan (spec-driven + TDD)

_Written 10 Dec 2026. Builds on [LITTLE_SNITCH_VS_SNIFFNET.md](LITTLE_SNITCH_VS_SNIFFNET.md)._

This is the top-level plan. Each milestone has its own spec under [`specs/`](specs/). Code is written only against an approved spec, and every behaviour starts life as a failing test.

## 1. How we work

### 1.1 Spec-driven loop (one loop per spec)
1. **Specify:** write `specs/NNN-name.md` with sections *Context → Requirements (EARS) → Design → Test plan → Tasks → Done when*. Requirements use EARS wording ("WHEN <trigger>, the system SHALL <response>") and get an ID such as `R-RULES-04`.
2. **Review:** Ashish reads it and approves or edits it. Status moves from `Draft` → `Approved`. No code before `Approved`.
3. **Plan tasks:** each task is small (½–1 day). It names the requirement IDs it covers and the test it starts with.
4. **Implement with TDD:** follow the loop in 1.2 for each task.
5. **Verify:** every requirement ID has at least one test whose name contains that ID (`r_rules_04_...`). A CI script checks this coverage (task `S0-T7`).
6. **Close:** change the spec status to `Done`. Write any design changes back into the spec, so the spec stays the source of truth.

### 1.2 TDD loop (one loop per task)
- **Red:** write the smallest test that fails for the right reason. Commit `test: … (R-xx)`.
- **Green:** write the least code that makes it pass. Commit `feat: … (R-xx)`.
- **Refactor:** clean up with all tests green. Commit `refactor: …`.
- Bugs follow the same loop: reproduce with a failing test first, then fix.

### 1.3 Project rules (the "constitution")
1. **The core never imports UI or OS-framework crates.** `springtail-core` and `springtail-rules` are pure Rust, can be tested on Linux CI, and do no I/O except through traits.
2. **Every side effect goes through a trait**: `FlowSource`, `VerdictSink`, `Clock`, `GeoLookup`, `DnsResolver`, `Store`, `Notifier`, `CodeSigning`. Tests use fakes, the app uses the real thing.
3. **The verdict path never waits on the UI.** The extension decides within 5 ms (p99) or uses the mode's default.
4. **Fail open, and log it.** If the engine, IPC or UI breaks, allow the connection and record the failure. Never break the user's network silently. (A strict-mode option comes later.)
5. **MIT/Apache-2.0 only.** No GPL code (for example LuLu) is copied in.
6. **Little Snitch's layout, macOS's design rules, Springtail's own identity.** Screens and workflows match Little Snitch 7 (alert panel, three-pane Monitor and Rules windows, menu bar Control Center). Everything else follows Apple's Human Interface Guidelines: system font, system colours and accent, SF Symbols, standard menus and shortcuts, light/dark and accessibility settings. No Little Snitch artwork, icons, name or pixel copies. Details: [specs/008-ui-design-system.md](specs/008-ui-design-system.md).

### 1.4 Test layers and tools
| Layer | What | Tools | Runs on |
|---|---|---|---|
| Unit | Pure logic: matcher, parsers, aggregations | `cargo nextest`, `rstest`, `proptest` (rule matcher invariants) | Linux + macOS CI |
| Snapshot | Rule files, serialized state, CLI output | `insta` | Linux + macOS CI |
| Component | Core with fake sources (golden flows, pcap fixtures) | Reuse Sniffnet's `resources/test` mmdb/blacklist fixtures; add `.pcap` fixtures | Linux + macOS CI |
| UI | GPUI views and state changes | `#[gpui::test]` with `TestAppContext`, simulated input | macOS CI |
| FFI bridge | Rust ⇄ Swift C ABI | XCTest calling the Rust staticlib | macOS CI |
| Extension | `NEFilterDataProvider` logic around a mock flow | XCTest with an `NEFilterFlow` wrapper protocol | macOS CI |
| End-to-end | Real system extension on a dev Mac | Scripted checklist (`scripts/e2e.sh`): `curl` to a test host, assert allow/deny, alert appears | Dev Mac only (`systemextensionsctl developer on`); Network Extension can't run in hosted CI |
| Performance | Verdict latency, memory with 1M-entry blocklist | `criterion` benches with budgets checked in CI | macOS CI |

Coverage goal: ≥ 85% lines on `core` and `rules` (`cargo llvm-cov`). We don't chase a number for UI code. Every requirement ID must have a test.

## 2. Repository layout (target)

```
Springtail/
  Cargo.toml                 # workspace
  crates/
    springtail-core/         # flows, accounting, geo/ASN, rDNS, services, blocklist parsing (from Sniffnet)
    springtail-rules/        # rule model, matcher, profiles, groups, subscriptions
    springtail-store/        # SQLite history, connection log
    springtail-ipc/          # message types + transport (XPC shim / Unix socket)
    springtail-ffi/          # C ABI for the Swift extension (cbindgen)
    springtail-ui/           # GPUI app
    springtail-cli/          # `springtail` command
  macos/
    SpringtailHost/          # thin Swift host: installs/activates system extension
    SpringtailFilter/        # NEFilterDataProvider (Swift) → springtail-ffi
    SpringtailDNS/           # NEDNSProxyProvider (Swift) → springtail-ffi
  vendor/sniffnet/           # fork, kept to track upstream; code moves out into crates/ over time
  specs/                     # this plan's specs
  tests/fixtures/            # pcap, mmdb, rule files, blocklists
```

## 3. Milestones

| # | Spec | Result you can see | Size | Depends on |
|---|---|---|---|---|
| S0 | [000-foundation](specs/000-foundation.md) | Workspace, CI, a GPUI window + menu bar item | 1 wk | – |
| S1 | [001-core-extraction](specs/001-core-extraction.md) | Sniffnet's engine runs with no iced, fully tested | 2 wk | S0 |
| S2 | [002-gpui-monitor](specs/002-gpui-monitor.md) | A GPUI network monitor (Sniffnet parity) | 3 wk | S1 |
| S3 | [003-rule-engine](specs/003-rule-engine.md) | Rule model + matcher + storage, CLI to test rules | 2 wk | S1 |
| S4 | [004-filter-extension](specs/004-filter-extension.md) | Real blocking on macOS, connection alerts, silent mode | 4–6 wk | S3, Apple entitlement (or dev mode) |
| S5 | [005-rules-profiles-blocklists](specs/005-rules-profiles-blocklists.md) | Rules UI, groups, profiles, Wi-Fi switching, blocklists | 3–4 wk | S4 |
| S6 | [006-monitor-polish](specs/006-monitor-polish.md) | History (12 months), world map, connection log, Control Center | 3 wk | S2, S4 |
| S7 | [007-dns-cli-extras](specs/007-dns-cli-extras.md) | Encrypted DNS, full CLI, sound rules, optional AI helper | 3 wk | S4 |
| UI | [008-ui-design-system](specs/008-ui-design-system.md) | Little Snitch-like layouts with native macOS look and behaviour (cross-cutting: set up in S0, applied in S2–S6) | 1 wk + ongoing | S0 |

S2 and S3 can run in parallel after S1. S4 can be developed in macOS developer mode (SIP off) before the entitlement arrives. Only distribution to other Macs needs the entitlement.

**First release (v0.1 "usable firewall")** = S0–S4 plus the "basic rules list" part of S5.

## 4. Definition of done (every task)
- Tests written first and passing; the requirement ID appears in the test name.
- `cargo clippy -D warnings`, `cargo fmt`, `swiftformat` clean.
- No new `unwrap()` in non-test code on the verdict path.
- Spec updated if the design changed.
- For UI tasks: light + dark screenshots in the PR, and the HIG checklist from spec 008 ticked.

## 5. Risks this plan guards against
| Risk | Guard |
|---|---|
| Entitlement is slow to arrive | S0–S3 and most of S4 need no entitlement. Use developer mode on the dev Mac. |
| GPUI can't fully match native macOS (Liquid Glass, VoiceOver) | Spikes S0-T8 and S0-T9 test this early; spec 008 records the fallbacks. |
| GPUI API churn | UI talks only to `springtail-ipc` view models; pin the GPUI revision and upgrade on purpose with its own task. |
| Breaking the user's network | Fail-open rule, latency budget bench, and a "panic switch" (menu bar → Disable filter) in S4. |
| Sniffnet upstream drift | Keep `vendor/sniffnet` as a fork tracking upstream; record what moved where in `specs/001`. |
| Extension bugs in macOS 15/26 | E2E checklist runs on each supported macOS before release. |

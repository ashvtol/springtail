# 004 · Filter extension, connection alerts, silent mode

Status: Draft · Milestone S4 · Size about 4–6 weeks · **Critical path**

## Context
This is what turns Springtail from a monitor into a firewall. macOS only allows this through a **Network Extension content filter** (`NEFilterDataProvider`) packaged as a **system extension**. The extension is Swift. It calls the Rust rule engine (S3) through `springtail-ffi`. Development works on a dev Mac in system-extension developer mode before the Apple entitlement arrives. Shipping to other Macs needs the entitlement (being researched separately).

## Requirements
**Install and lifecycle**
- **R-FLT-01** WHEN the user turns on the firewall for the first time, the host app SHALL submit an `OSSystemExtensionRequest` and guide the user through the macOS approval prompts (System Settings → Login Items & Extensions → Network Extensions).
- **R-FLT-02** WHEN the extension is approved, the host app SHALL enable the filter through `NEFilterManager` (socket filtering on) and show the state "On".
- **R-FLT-03** The menu bar SHALL have a "Disable filter" switch that turns filtering off within 1 s (panic switch).
- **R-FLT-04** WHEN the host app is not running, the extension SHALL keep enforcing saved rules, and SHALL treat `Ask` as the configured fallback (default: allow and log).

**Identity**
- **R-FLT-05** For each new flow, the extension SHALL identify the process from `sourceAppAuditToken`, reading signing ID, team ID and path from its code signature; unsigned processes SHALL be identified by path.
- **R-FLT-06** WHEN a process's code signature is invalid or changed, the extension SHALL NOT apply rules that were made for the signed identity, and SHALL treat the flow as unmatched.

**Verdicts**
- **R-FLT-07** WHEN a new flow arrives, the extension SHALL ask the rule engine and return allow or drop for `Allow`/`Deny` within 5 ms p99.
- **R-FLT-08** WHEN the verdict is `Ask` and the UI is connected, the extension SHALL pause the flow, send an alert request to the UI, and resume it with the user's answer.
- **R-FLT-09** WHEN an alert gets no answer within the timeout (default 60 s, configurable), the extension SHALL apply the fallback action and log it.
- **R-FLT-10** WHEN the engine or FFI call fails, the extension SHALL allow the flow and log the error (fail open).
- **R-FLT-11** The extension SHALL send every verdict as a flow event (app, remote, port, proto, verdict, rule ID, bytes when known) to the host app for the monitor and log.

**Alerts UI** (layout and keyboard rules in [008-ui-design-system](008-ui-design-system.md): floating alert panel, Return = Allow, ⌘D/Esc = Deny)
- **R-FLT-12** The alert window SHALL show app icon and name, signing status, remote host or IP, port, protocol, country, and how many other alerts are waiting.
- **R-FLT-13** The alert SHALL offer Allow / Deny with scope (this host, this domain, any connection) and lifetime (once, until app quits, forever).
- **R-FLT-14** WHEN the user answers with a lifetime other than "once", the system SHALL create the matching rule; WHEN "once", it SHALL create no rule.
- **R-FLT-15** WHEN several alerts are waiting, the user SHALL be able to answer them in any order, and alerts for the same app + host SHALL be merged into one.
- **R-FLT-16** The menu bar SHALL let the user switch between Alert mode, Silent mode – allow, and Silent mode – deny.

## Design
```
App process (GPUI, Rust)  ⇄  XPC (Mach service in extension Info.plist, small Swift/ObjC shim)  ⇄  SpringtailFilter.systemextension (Swift)
                                                                                                    └─ springtail-ffi (Rust staticlib): engine, rules, counters
```
- **FFI surface (C ABI, `cbindgen`):** `st_engine_new`, `st_engine_load_rules(json)`, `st_evaluate(flow*) -> verdict`, `st_record_answer(...)`, `st_drain_events(buf)`. Plain C structs, no Rust types cross the boundary.
- **Swift seams for tests:** wrap `NEFilterFlow` in a `FlowInfo` protocol and code-signing lookup in `CodeSigning` protocol, so XCTest can feed fake flows.
- **Paused flows:** keep a table of paused flows keyed by ID; each has a timer for R-FLT-09. Check Apple's documented limits on pausing flows during S4-T6 and record them here.
- **IPC messages** (`springtail-ipc`, serde + versioned): `AlertRequest`, `AlertAnswer`, `FlowEvent`, `RulesChanged`, `ModeChanged`, `Status`.

## Test plan
| Req | Test |
|---|---|
| R-FLT-05/06 | XCTest `testR_FLT_05_identity_from_audit_token` with fake `CodeSigning`; `testR_FLT_06_changed_signature_unmatched` |
| R-FLT-07 | XCTest with fake flows → expected verdicts; `criterion` bench of `st_evaluate` through FFI |
| R-FLT-08/09 | XCTest with fake UI connection: answer arrives / never arrives (fake clock) |
| R-FLT-10 | XCTest: FFI returns error → allow + log |
| R-FLT-11 | Rust test `r_flt_11_flow_event_serde` (insta) + XCTest that events are emitted |
| R-FLT-12–15 | `#[gpui::test]` alert view tests: fields shown, answer → rule created (R-FLT-14), merge (R-FLT-15) |
| R-FLT-16 | gpui test for mode switch → `ModeChanged` sent |
| R-FLT-01–04 | **E2E checklist** on a dev Mac (`scripts/e2e.sh` + manual steps): install, approve, `curl https://example.com` with allow rule → 200, deny rule → fails, quit UI → rules still enforced, panic switch → traffic flows |

E2E can't run in hosted CI (system extensions need user approval), so it runs on the dev Mac before each merge to `main` that touches `macos/` or `springtail-ffi`.

## Tasks
- S4-T1 `springtail-ffi` C ABI + cbindgen header + Rust tests
- S4-T2 XCTest harness calling the staticlib (bridge smoke test)
- S4-T3 Host app: activate system extension + `NEFilterManager` (R-FLT-01, 02)
- S4-T4 Filter provider: identity from audit token (R-FLT-05, 06)
- S4-T5 Allow/deny verdicts via engine, fail-open (R-FLT-07, 10)
- S4-T6 Pause/resume + timeout (R-FLT-08, 09)
- S4-T7 XPC shim + `springtail-ipc` messages (R-FLT-11)
- S4-T8 GPUI alert window (R-FLT-12–15)
- S4-T9 Modes + panic switch in menu bar (R-FLT-03, 16)
- S4-T10 Headless enforcement when UI is closed (R-FLT-04)
- S4-T11 E2E script + checklist
- S4-T12 Alert panel window type + keyboard answers (R-UI-12)

## Done when
On the dev Mac, Springtail blocks and allows real connections according to rules, shows alerts for unknown ones, keeps working with the UI closed, and the panic switch restores traffic.

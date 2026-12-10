# 000 · Foundation

Status: Approved (10 Dec 2026) · Milestone S0 · Size about 1 week

## Context
An empty folder. We need a workspace, CI and proof that GPUI builds and shows a window and a menu bar item on this Mac, before any real feature work.

## Requirements
- **R-FND-01** The repo SHALL be a Cargo workspace with the crates listed in the implementation plan §2 (empty stubs allowed).
- **R-FND-02** WHEN a commit is pushed, CI SHALL run fmt, clippy (`-D warnings`) and `cargo nextest` on Linux and macOS.
- **R-FND-03** WHEN `springtail-ui` launches, the system SHALL show a main window titled "Springtail" and a menu bar status item.
- **R-FND-04** WHEN the status item is clicked, the system SHALL open a popover window (a placeholder for the Control Center).
- **R-FND-05** CI SHALL fail if any requirement ID in an `Approved` or `Done` spec has no test whose name contains it (written in snake case, e.g. `r_fnd_05`).
- **R-FND-06** The Sniffnet fork SHALL be at `vendor/sniffnet`, pinned to v1.6.0, with its own test suite passing.

## Design
- GPUI pinned by git revision in `[workspace.dependencies]`; `gpui-component` pinned the same way. One upgrade task per GPUI bump.
- `scripts/req-coverage.sh`: grep spec files for `R-[A-Z]+-\d+` where status is Approved/Done, then grep `tests` + `#[test]` names for the snake-case form.
- GitHub Actions: `ubuntu-latest` (core crates only) and `macos-15` (everything).

## Test plan
| Req | Test |
|---|---|
| R-FND-01 | `cargo metadata` check in `xtask` test `r_fnd_01_workspace_members` |
| R-FND-02 | CI workflow exists; verified by a PR run (manual once) |
| R-FND-03 | `#[gpui::test] r_fnd_03_main_window_opens` with `TestAppContext` |
| R-FND-04 | `#[gpui::test] r_fnd_04_status_item_toggles_popover` (status item behind a `StatusItem` trait, fake in test) |
| R-FND-05 | `r_fnd_05_coverage_script_flags_missing_req` runs the script on fixture specs |
| R-FND-06 | CI job runs `cargo test` in `vendor/sniffnet` |

## Tasks
- S0-T1 Create the workspace + stub crates (R-FND-01)
- S0-T2 Add the Sniffnet fork at v1.6.0, CI job for it (R-FND-06)
- S0-T3 CI workflows (R-FND-02)
- S0-T4 GPUI hello window, test first (R-FND-03)
- S0-T5 `StatusItem` trait + macOS impl (NSStatusItem via `objc2`) + popover (R-FND-04)
- S0-T6 Add `insta`, `proptest`, `rstest`, `criterion`, `cargo-llvm-cov` to the dev setup
- S0-T7 Requirement coverage script (R-FND-05)
- S0-T8 to S0-T12: UI foundation tasks (glass/vibrancy spike, accessibility spike, theme tokens, SF Symbols, app menu + shortcuts) from [008-ui-design-system](008-ui-design-system.md)

## Done when
`cargo run -p springtail-ui` shows a window and a menu bar item, CI is green on both OSes, and the coverage script runs.

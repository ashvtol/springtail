# 003 · Rule engine

Status: Done (10 Dec 2026) · Milestone S3 · Size about 2 weeks

## Context
Every firewall feature goes through one function: "given this flow, what's the verdict?" This is pure Rust, so it's the most heavily tested part of Springtail. It's linked into the macOS extension through `springtail-ffi` in S4.

## Requirements
- **R-RULES-01** A rule SHALL have: action (allow/deny), process (signing ID + team ID, or path, or `any`, or an app group), direction (out/in/both), remote (any / host / domain incl. subdomains / IP / CIDR / local network), ports (any / single / range), protocol (any/TCP/UDP/ICMP), enabled flag, optional expiry, optional note.
- **R-RULES-02** WHEN a flow is evaluated, the engine SHALL return `Allow`, `Deny` or `Ask`, plus the ID of the rule that decided it (or `Default`).
- **R-RULES-03** WHEN several rules match, the most specific rule SHALL win; WHEN specificity is equal, deny SHALL win over allow. (Order: process-specific beats `any`; host beats domain beats CIDR beats any; port-specific beats any-port.)
- **R-RULES-04** WHEN no rule matches, the engine SHALL return the mode's default: Alert mode → `Ask`; Silent-allow → `Allow`; Silent-deny → `Deny`.
- **R-RULES-05** A domain rule for `example.com` SHALL match `example.com` and `*.example.com` but SHALL NOT match `badexample.com`.
- **R-RULES-06** WHEN a rule's expiry time has passed (or its lifetime is "until app quits" and the app has quit), the engine SHALL ignore it.
- **R-RULES-07** The engine SHALL count how many times each rule decided a verdict and when it last did.
- **R-RULES-08** The engine SHALL evaluate a flow in under 50 µs p99 with 10,000 rules and a 1,000,000-entry blocklist loaded.
- **R-RULES-09** Rules SHALL be saved and loaded as JSON, and SHALL import Little Snitch `.lsrules` subscription files (the documented public format) where the fields map.
- **R-RULES-10** The engine SHALL report rules that are fully covered by another rule with the same action (redundant), and rules not used in 90 days (unused).
- **R-RULES-11** Blocklist entries SHALL act as deny rules with the lowest specificity, so an explicit user allow rule overrides them.

## Design
- `Ruleset` compiled into indexes: per-process map → domain suffix trie (reversed labels) → `prefix-trie` for IP/CIDR → port interval list. Recompiled on change (copy-on-write `Arc` swap, so evaluation never takes a lock).
- `Flow { app: AppIdentity, direction, remote_ip, remote_host: Option<String>, port, proto }`. `remote_host` comes from the DNS proxy (S7) or SNI/rDNS hint; IP rules work without it.
- `springtail rules test --flow '...'` CLI subcommand for manual checks (first piece of `springtail-cli`).

### As built (10 Dec 2026)
Decisions made during S3 that the requirements above leave open:
- **Specificity order** (R-RULES-03) is compared field by field: process (signed or path > group > any), then remote (host = single IP > domain > CIDR > local network > any; a deeper domain or longer CIDR prefix beats a shallower one), then port (single > range, narrower range first > any), then a specific protocol, then a specific direction. Equal rank: deny beats allow, then the lowest rule ID wins, so the order of rules in the file never matters.
- **ICMP** has no ports, so only any-port rules match ICMP flows.
- **Local network** means private, loopback, link-local, multicast and broadcast IPv4; loopback, unique-local, link-local and multicast IPv6 (and IPv4-mapped forms).
- **Signed rules** only match a process with a valid signature; path rules still match a process whose signature is broken (R-FLT-06 needs this split).
- **Blocklists** are checked only when no user rule matches, and the verdict names the list (`DecidedBy::Blocklist`).
- **Compiled index** (`CompiledRules`): rules filed by remote (host map, domain-suffix map, IP map, CIDR map by prefix length, local, any), with the any and local buckets also split by process. Lookups run the reference matcher's checks on the candidates only, and a proptest keeps it equal to `matcher::evaluate`. Measured p99 is about 0.75 µs with 10,000 rules and a 1,000,000-entry blocklist on the dev Mac (budget 50 µs).
- **Hit counts** are lock-free counters shared across rule reloads. Each rule also records when the engine first saw it (`since`), so a new rule isn't reported unused before it has had 90 days to be hit.
- **Redundant rules** (R-RULES-10) are reported only when deleting them can't change any verdict: covered by a same-action rule, and no opposite-action rule ranked between the two could overlap. Unsure overlaps count as overlapping, so the check can miss redundancy but never suggests a deletion that changes behaviour.
- **`.lsrules` import** follows Objective Development's published format (Little Snitch 7 help, "The .lsrules file format"). Code IDs (`identifier.TEAM/ID`) become signed rules; each remote × port entry becomes a rule; the short `denied-remote-*` lists become a blocklist. Not imported, and reported with a reason: `ask` actions (also the default when `action` is missing), `via` helper rules, the `multicast`/`broadcast`/`bonjour`/`bpf` remotes, and protocols other than TCP, UDP and ICMP. `"priority": "high"` rules are imported at normal precedence with a warning.
- **CLI**: `springtail rules test --rules <rules.json|file.lsrules> --flow '<flow>' [--mode ...] [--blocklist <file>]...` prints the verdict and the deciding rule in the short text form from `text.rs`.

## Test plan
- Table tests (`rstest`) for each matching dimension: `r_rules_01_*`, `r_rules_05_*`.
- Precedence matrix: `r_rules_03_precedence_matrix` loads a fixture of about 40 cases (flow + ruleset → expected verdict + rule ID).
- **Property tests (`proptest`)**:
  - `r_rules_03_adding_less_specific_rule_never_changes_verdict`
  - `r_rules_04_empty_ruleset_returns_mode_default`
  - `r_rules_11_user_allow_beats_blocklist`
  - `r_rules_09_json_roundtrip` (serialize → parse = identity)
- `insta` snapshots for `.lsrules` import of 3 sample files: `r_rules_09_lsrules_import_*`.
- `criterion` bench `r_rules_08_eval_latency` with budget enforced in CI.
- Fake `Clock` for `r_rules_06_expiry_*`.

## Tasks
- S3-T1 Rule + Flow types, JSON (R-RULES-01, 09 roundtrip)
- S3-T2 Naive matcher, precedence matrix tests first (R-RULES-02, 03, 04, 05)
- S3-T3 Expiry + lifetime (R-RULES-06)
- S3-T4 Compiled indexes; the naive matcher stays as the test oracle (`proptest`: compiled == naive) (R-RULES-08)
- S3-T5 Blocklist integration (R-RULES-11)
- S3-T6 Hit counts (R-RULES-07)
- S3-T7 Redundant/unused analysis (R-RULES-10)
- S3-T8 `.lsrules` import (R-RULES-09)
- S3-T9 `springtail rules test` CLI

## Done when
The precedence matrix and all properties pass, the latency bench is within budget, and rules can be tested from the CLI.

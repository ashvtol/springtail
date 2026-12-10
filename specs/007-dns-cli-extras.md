# 007 · Encrypted DNS, CLI, sound rules, optional AI helper

Status: Draft · Milestone S7 · Size about 3 weeks

## Requirements
**Encrypted DNS** (second system extension, `NEDNSProxyProvider`)
- **R-DNS-01** WHEN DNS encryption is on, the system SHALL send DNS queries over DoH, DoT or DoQ to the chosen resolver (preset list incl. Quad9, Cloudflare, Mullvad, each with its country of jurisdiction).
- **R-DNS-02** WHEN the preferred resolver fails or times out, the system SHALL use the next resolver in the fallback list.
- **R-DNS-03** The system SHALL record per-resolver metrics: success rate, failures, median and p95 latency.
- **R-DNS-04** The system SHALL keep a DNS log (time, app, name, type, answer, resolver, latency).
- **R-DNS-05** The DNS proxy SHALL record domain → IP answers so the rule engine can match domain rules on IP-only flows (fills `Flow.remote_host`).
- **R-DNS-06** WHEN a queried domain is on an enabled domain blocklist, the proxy SHALL answer with no address (NXDOMAIN-style) and log it.

**CLI** (`springtail`)
- **R-CLI-01** `springtail status`, `springtail mode <alert|silent-allow|silent-deny>`, `springtail profile <name>`.
- **R-CLI-02** `springtail rules export|import|test`.
- **R-CLI-03** `springtail log --follow [--app X] [--denied]` streams flow events.
- **R-CLI-04** The CLI SHALL talk to the running app/extension over the same IPC as the UI, and SHALL exit with a non-zero code and a clear message when Springtail isn't running.

**Sound rules**
- **R-SND-01** The user SHALL be able to attach a sound to a rule; WHEN that rule matches, the sound SHALL play, with volume or length tied to bytes transferred (rate-limited to 4 per second).

**Optional AI helper ("Explain this connection")**
- **R-AI-01** The alert SHALL have an "Explain" button that is off by default and SHALL only appear after the user turns it on in settings and picks a provider (local model or their own API key).
- **R-AI-02** BEFORE sending, the system SHALL show exactly what will be sent (process name, signing ID, host, port, protocol) and SHALL send nothing else.
- **R-AI-03** The answer SHALL cover what the process likely is, why it connects, and what may break if denied.

## Design notes
- `hickory-resolver` for DoH/DoT/DoQ in Rust, called from the Swift DNS proxy through `springtail-ffi`.
- CLI uses `clap` (as Sniffnet does); output snapshot-tested with `insta`.
- AI provider behind a `Explainer` trait; prompt + payload builder unit-tested; no network in tests.

## Test plan (highlights)
- `r_dns_02_fallback_order` with fake resolvers (fail, timeout, ok)
- `r_dns_03_metrics_math`
- `r_dns_05_answers_feed_flow_hostnames`
- `r_dns_06_blocked_domain_nxdomain`
- `r_cli_*` insta snapshots of output; `r_cli_04_not_running_exit_code`
- `r_snd_01_rate_limited` (fake clock)
- `r_ai_02_payload_has_only_allowed_fields` (proptest over random flows)
- E2E: `dig` through the proxy on the dev Mac, check encrypted path with resolver logs.

## Tasks
S7-T1 DNS proxy extension skeleton · S7-T2 hickory resolver via FFI · S7-T3 fallback + metrics · S7-T4 DNS log + domain map · S7-T5 domain blocking · S7-T6 CLI · S7-T7 sound rules · S7-T8 AI helper.

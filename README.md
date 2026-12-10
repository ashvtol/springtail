# Springtail

A free, open-source network monitor and application firewall for macOS, written in Rust with a [GPUI](https://www.gpui.rs) interface. Its network engine started as a fork of [Sniffnet](https://github.com/GyulyVGC/sniffnet).

> **Status: early development.** The network monitor runs. The rule engine is done. The firewall (a macOS Network Extension that blocks connections) is not built yet, so Springtail **cannot block anything** today.

## What works

- **Network Monitor:** a three-pane window (sidebar, connection list, details) with live, demo and PCAP-file feeds, search, grouping, a traffic chart, and PCAP import/export. Light and dark mode.
- **Menu bar panel:** current traffic rates, connection count and the busiest apps.
- **Rule engine** (`crates/springtail-rules`): allow/deny rules by app (signing identity, path or group), host, domain, IP, CIDR, local network, port and protocol; most-specific-wins precedence; alert and silent modes; expiring rules; blocklists; hit counts; redundant/unused rule reports; import of `.lsrules` rule group files. Decides a connection in under a microsecond with 10,000 rules and a 1,000,000-entry blocklist.
- **CLI:** `springtail rules test` checks a connection against a rules file.

## Not yet

- Blocking connections, connection alerts and silent mode in practice (needs the Network Extension, milestone S4).
- Showing which app made a connection (also needs the extension; the monitor shows "Unknown Process" for now).
- Live capture needs read access to `/dev/bpf*`, which macOS gives only to root unless a helper such as ChmodBPF is installed. Demo mode and PCAP files work without it.

See [IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md) for the milestones and [specs/](specs/) for each one's requirements.

## Build and run

Needs macOS and a recent stable Rust toolchain. The Xcode Command Line Tools are enough for the current code.

```bash
cargo run -p springtail-ui -- --demo          # monitor with made-up traffic
cargo run -p springtail-ui -- --pcap file.pcap
cargo run -p springtail-cli -- rules test --rules rules.json --flow 'path=/usr/bin/curl host=example.com ip=93.184.216.34 port=443'
```

## Development

The project is spec-driven and test-first: each requirement in `specs/` has an ID (for example `R-RULES-03`), and at least one test whose name contains it.

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo xtask req-coverage                      # every approved requirement has a test
```

## Licence

MIT or Apache-2.0, at your option. See [NOTICE.md](NOTICE.md) for third-party code and data, including Sniffnet.

IP Geolocation by [DB-IP](https://db-ip.com): the bundled country and ASN databases are DB-IP Lite, under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

Springtail is not affiliated with Objective Development, makers of Little Snitch.

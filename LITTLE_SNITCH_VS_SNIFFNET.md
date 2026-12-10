# Springtail: Little Snitch 7 vs Sniffnet — gap analysis and plan

_Researched 10 Dec 2026. Little Snitch 7 shipped on 7 Dec 2026; Sniffnet is at v1.6.0 (16 Nov 2026)._

**Goal:** build Springtail, a free, open-source macOS app firewall and network monitor that comes close to Little Snitch 7. Sniffnet is the starting point for the backend and GPUI is the UI toolkit.

## TL;DR

- **Sniffnet is a passive monitor. Little Snitch is a firewall first and a monitor second.** Sniffnet reads copies of packets with libpcap. It can't block, delay or ask about a connection. Roughly half of Little Snitch's features depend on stopping a connection before it happens, so none of Sniffnet's code helps there.
- **The firewall has to be a macOS Network Extension** (a `NEFilterDataProvider` content filter shipped as a system extension). It must be written in Swift or Objective-C, with Rust behind it over FFI if we want. It needs an Apple Developer ID, the Network Extension entitlement and notarization. This is the critical path for the whole project.
- **What's worth taking from Sniffnet:** the packet parser crate, the GeoIP/ASN lookup (MaxMind mmdb), reverse DNS, the 6000+ service/port table, the traffic accounting and charts data, PCAP import/export, IP blocklist loading, notifications and sounds. That's a solid monitor core, but the `iced` UI types are mixed into it (for example `program_lookup.rs` builds iced widgets), so it has to be pulled out into a UI-free crate first.
- **GPUI is usable but moving.** Zed is moving GPUI into its own repo with a fresh crates.io release "in the coming weeks" (the last official crate, 0.2.2, is from Oct 2025). Pin a git revision now and use `gpui-component` (Longbridge) for tables, trees, inputs and charts.
- **Licences work out.** Sniffnet is MIT/Apache-2.0 and GPUI is Apache-2.0, so Springtail can be MIT/Apache. LuLu (Objective-See, GPLv3) is the best open-source reference for a macOS content filter, but read it for ideas only, or Springtail becomes GPL.

## 1. Little Snitch 7: what it looks like and what it does

Sources: [obdev.at product page](https://www.obdev.at/products/littlesnitch/index.html), [MacRumors on LS7](https://www.macrumors.com/2026/12/07/little-snitch-7-released-ai-assistant/).

### Look and feel
- New in 7: an app icon and UI designed around Apple's **Liquid Glass** look. Needs macOS 15.4 or later; runs natively on Apple silicon and Intel.
- Four surfaces:
  1. **Connection alert:** a small floating panel that shows the app icon, process, server, port and protocol. You pick Allow/Deny, the scope (this server, domain or any) and how long (once, until quit, forever). It shows a counter of other pending alerts, which you can answer in any order.
  2. **Network Monitor window:** a sidebar list grouped by app, domain or country, a world map with lines to the servers, a traffic chart covering up to 12 months, and an inspector panel.
  3. **Control Center:** opens from the menu bar and replaces the old status menu. It has resizable widgets you can rearrange, and you can detach it as a floating window.
  4. **Rules & Settings window:** a management view with rule groups in the sidebar, a rule list and a rule detail pane.

### Features
| Area | Little Snitch 7 |
|---|---|
| **Connection alerts** | Ask on every new outgoing connection: allow/deny, with scope and lifetime. **Research Assistant** (new in 7, optional): an AI explanation of what the process is, why it connects, and what breaks if you deny it. It sends only connection metadata and shows the request before sending. |
| **Modes** | Alert mode / **Silent mode** (allow or deny automatically and review later). |
| **Rules** | Per app (identified by **code signature**, with file path as an option), per host/domain/IP/port/protocol, both directions, any process, **application groups** (all macOS processes, Simulator). Rule usage counts, detection of redundant and invalid rules, rule suggestions, quick filters (recent, unused, deny, redundant), better rule search in 7. |
| **Rule groups** | Local groups plus **subscriptions** to remote rule groups, each switchable on and off. |
| **Profiles** | Named rule sets, with **automatic profile switching** by Wi-Fi network or location. |
| **Blocklists** | Curated catalogue (malware, ads, fraud) with hourly, daily or weekly auto-updates. Domain, host and **IP** lists, custom lists, and much larger lists supported in 7. |
| **DNS encryption** | Built-in DoH/DoT/DoQ (Quad9 and others). New in 7: **fallback resolver**, each provider's country of jurisdiction, resolver metrics (success rate, latency) and a DNS log. |
| **Network Monitor** | Live traffic, data volumes, server locations, ports and protocols. **World map**, hierarchies (app → domain → host, or by country), **12-month traffic chart** with paging, token search (app, host, country, city, time, denied, incoming), one-click allow/deny. New in 7: the **inspector lists the rules that apply** to the selection and lets you edit them, plus a **live Connection Log** (chronological, whole Mac or one app, shows how often a process calls home). |
| **Control Center** | Recent traffic graph with hover inspection, recently denied connections you can **temporarily allow**, top bandwidth users, DNS lookups, widgets, mode and profile switchers, detachable. |
| **Sound** | "Hear your network": sound rules per connection, with tones that change with data volume. |
| **CLI** | `littlesnitch` command: settings, export/import rules, answer alerts, log allow/deny events. |
| **Platform** | Code-signed system extension, cryptographic process identity, protection against tampering. |
| **Pricing** | $59 one-time. The firewall runs in 3-hour demo sessions without a licence; Network Monitor has a 30-day trial. |

Also useful context: in April 2026 Objective Development released **[Little Snitch for Linux](https://obdev.at/blog/little-snitch-for-linux/)**. It uses an eBPF kernel part (open source), a Rust daemon and a web UI (GPL v2). It's worth reading for rule-engine and UI ideas. It isn't a macOS solution.

## 2. Sniffnet today (v1.6.0)

Source: [GyulyVGC/sniffnet](https://github.com/GyulyVGC/sniffnet) (43.8k stars, MIT/Apache-2.0, Rust, about 34.7k lines).

- **How it captures:** libpcap on a network adapter you choose (`networking/capture.rs`, `parse_packets.rs`), plus an **IPFIX collector** for flows exported by other devices (new in 1.6).
- **Process attribution:** the `listeners` crate maps a local port to a PID after the fact (`program_lookup.rs`). This has a race condition and is best-effort, not tied to code signatures.
- **Enrichment:** MaxMind country and ASN (`mmdb/`), reverse DNS (`dns-lookup`), 6000+ services and 20 service categories, local network and bogon detection, latency via ping.
- **UI pages (iced 0.14):** Welcome/Initial (pick adapter and filters) → Overview (charts and top hosts/services/programs) → Inspect (searchable connection table) → Connection details → Notifications → Settings (general, notifications, style/themes). Has a compact thumbnail mode and translations into many languages.
- **Other:** favourites, notifications (data threshold, favourites, IP blacklist hits) with sounds and remote webhooks, IP blacklist import (highlight only), PCAP export and import, CLI flags, custom themes.

### Architecture notes that matter for us
- Single crate plus `lib/sniffnet-packet-parser` (a separate published crate, which is good).
- Backend threads talk to the UI over `async-channel` (`BackendTrafficMessage::TickRun`, `PendingHosts`, ...). That's a clean seam to reuse.
- **But** about 65 files import `iced`, including some under `networking/` (`program_lookup.rs`, `service_category.rs`, `data_representation.rs`, `combobox_data_states.rs`), because they render widgets or hold UI handles. These need splitting before a GPUI front end can use them.
- Sniffnet isn't published as a library (apart from the parser), so we have to **fork** it, not depend on it.

## 3. Feature-by-feature comparison

Legend: ✅ has it · 🟡 partly / could be adapted · ❌ missing

| Little Snitch 7 feature | Sniffnet | Gap and how Springtail gets there |
|---|---|---|
| Block / allow connections | ❌ monitor only | **Core gap.** New macOS Network Extension (`NEFilterDataProvider`). |
| Connection alert (ask before connecting) | ❌ | Filter extension pauses the flow (`pauseVerdict`) → XPC → GPUI alert window → `resumeFlow` with a verdict. |
| Silent mode (allow/deny all and review later) | ❌ | Mode flag in the rule engine plus a "pending review" list. |
| Code-signature process identity | 🟡 port→PID lookup, racy | The filter gets the `sourceAppAuditToken` for each flow → `SecCode` → signing ID and team ID. Exact and race-free. |
| Rules (app × host/domain/IP × port × protocol × direction) | ❌ | New `springtail-rules` crate: matcher, priority ordering, persistence (TOML/JSON). |
| Rule groups and remote subscriptions | ❌ | Rule sets with a URL and update schedule. Consider a format compatible with LS `.lsrules` (JSON) so existing subscriptions work. |
| Profiles and auto-switching by Wi-Fi | ❌ | Profile = set of enabled groups. Switch on SSID change (CoreWLAN; needs Location permission on recent macOS). |
| Redundant/unused rule detection, usage counts | ❌ | Count rule hits in the engine; detect when one rule fully covers another. |
| Blocklists (domain/host/IP, auto-update) | 🟡 IP blacklist import, highlight only | Reuse the loader (`ip_blacklist.rs`, `prefix-trie`), add domain lists (hosts/AdGuard formats), a catalogue and scheduled updates, and enforce them in the filter. |
| DNS encryption (DoH/DoT/DoQ, fallback, metrics, log) | ❌ | Separate `NEDNSProxyProvider` extension. `hickory-resolver` (Rust) supports DoH/DoT/DoQ. This also gives exact domain↔IP mapping for rules. |
| Live traffic, volumes, ports, protocols | ✅ | Reuse. Feed it from the filter's flow events as well as pcap. |
| GeoIP country/city, ASN | ✅ country + ASN | Reuse. Add the city DB (GeoLite2-City) for map points and city search. |
| World map with connection lines | ❌ (flags only) | New GPUI canvas: equirectangular map plus arcs, using the lat/long from GeoIP. |
| Group by app / domain / country | 🟡 flat tables + top-N | Tree view (gpui-component) built on the existing aggregations. |
| Traffic chart up to 12 months | 🟡 live charts, in memory | Add persistence (SQLite, e.g. `rusqlite`, with rollups by minute → hour → day). |
| Token search (app, host, country, city, time, denied) | 🟡 search parameters on Inspect | Extend `report/search_parameters.rs` with tokens and verdict/direction fields. |
| Inspector shows the matching rules and lets you edit them | ❌ | Needs the rule engine; query "rules matching this flow". |
| Live Connection Log | 🟡 notifications log | New chronological log from filter events, with an allow/deny column. |
| Control Center in the menu bar with widgets | 🟡 thumbnail mode | GPUI status item plus a popover window. Widgets: traffic graph, denied list with temporary allow, top apps, DNS count. |
| Sound alerts | ✅ basic notification sounds | Extend to per-rule sounds, with pitch or length tied to bytes. |
| Research Assistant (AI) | ❌ | Optional, last. Pluggable LLM call (local model or the user's own API key), showing the payload before it's sent, like LS does. |
| CLI | 🟡 launch flags only | `springtail` CLI that talks to the daemon over XPC or a socket: rules export/import, log tail, mode/profile. |
| PCAP import/export | ✅ | Keep. LS doesn't have this, so it's a bonus. |
| IPFIX collector, remote monitoring | ✅ | Keep. Also a bonus. |
| Custom themes, many translations | ✅ (iced) | Themes have to be redone in GPUI; translation strings can be reused. |
| Cross-platform | ✅ Win/Linux/macOS | Springtail's firewall is macOS-only. The monitor UI could stay cross-platform later (on Linux, look at the eBPF route like LS for Linux or OpenSnitch). |

## 4. Proposed architecture

```
┌──────────────────────────── Springtail.app (GPUI, Rust) ────────────────────────────┐
│  Alert window · Network Monitor · Rules/Profiles · Control Center (menu bar)        │
│                     │  springtail-ui (gpui + gpui-component)                        │
└─────────────────────┼───────────────────────────────────────────────────────────────┘
                      │ XPC (via a small Swift/ObjC shim, or a Unix socket to the daemon)
┌─────────────────────┼──────────── Rust core (shared crates) ─────────────────────────┐
│ springtail-core   ← extracted from Sniffnet: flow model, traffic accounting,         │
│                     mmdb geo/ASN, rDNS, services table, blocklist loader, pcap/IPFIX │
│ springtail-rules  ← new: rule model, matcher, profiles, groups, subscriptions         │
│ springtail-store  ← new: SQLite history + connection log                            │
└─────────────────────┼───────────────────────────────────────────────────────────────┘
                      │ C ABI (cbindgen) / swift-bridge
┌─────────────────────┴──────── System Extension (Swift) ─────────────────────────────┐
│ NEFilterDataProvider  → per-flow verdict, pause & ask, audit token → code signature │
│ NEDNSProxyProvider    → encrypted DNS (hickory), domain↔IP map, DNS log             │
└──────────────────────────────────────────────────────────────────────────────────────┘
```

Key decisions:
1. **The verdict must be fast and must not depend on the UI being open.** Run the rule engine (Rust, linked into the extension) inside the extension. The UI only answers "ask" verdicts and edits rules. If the UI isn't running, the default is to allow and log (like LS's silent mode).
2. **Keep pcap as an optional "deep inspection" mode** (exact byte counts, PCAP export). The filter's flow events cover the default monitoring, so most users won't need root or BPF permissions.
3. **Rule file format:** JSON, close to LS's `.lsrules` subscription format, so users can bring existing rule subscriptions.

## 5. Plan (phased)

**Phase 0: setup (about 1 week)**
- Fork Sniffnet into `springtail/vendor` or a workspace. Set up a Cargo workspace: `core`, `rules`, `store`, `ui`, `ext-bridge`.
- Pin GPUI to a git revision (or to the new crates.io release if it has landed) and add `gpui-component`. Build a hello-world window and a menu bar status item.
- Apple Developer ID; request the **Network Extension entitlement** (content filter and DNS proxy, system extension variants). This takes time, so start it first.

**Phase 1: monitor parity with Sniffnet, in GPUI (about 3–4 weeks)**
- Extract `springtail-core` from Sniffnet: move UI-touching code out of `networking/` and replace iced types with plain data and an icon cache.
- GPUI screens: connection table (virtualised), app/domain/country tree, live traffic chart, inspector.
- Result: a GPUI Sniffnet with no blocking yet. This de-risks GPUI.

**Phase 2: the firewall (about 4–6 weeks; the critical path)**
- Swift system extension with `NEFilterDataProvider`: code-signature identity, call the Rust rule engine through C ABI, pause/resume for "ask".
- Host app installs and activates the extension (`OSSystemExtensionRequest`, `NEFilterManager`).
- Connection alert window, silent mode, basic rules UI, deny log.

**Phase 3: Little Snitch-level rules (about 3–4 weeks)**
- Rule groups, profiles plus Wi-Fi auto-switching, remote subscriptions, blocklist catalogue and auto-update, rule hit counts and redundancy checks, "rules for this selection" in the inspector.

**Phase 4: Network Monitor polish (about 3 weeks)**
- SQLite history (12-month chart), world map with arcs, token search, live Connection Log, Control Center widgets and detach.

**Phase 5: DNS and extras (about 3 weeks)**
- `NEDNSProxyProvider` with hickory DoH/DoT/DoQ, fallback resolver, metrics and DNS log.
- CLI, sound rules, optional AI "research" helper.

## 6. Risks and open questions

- **Apple entitlement and notarization:** without the Network Extension entitlement on a Developer ID, nobody else can run the firewall (local development works with SIP-relaxed dev mode). Who owns the Apple Developer account?
- **Network extension bugs:** macOS has had recent problems (Sequoia NE memory leak, Tahoe not unloading extensions). Budget time for this.
- **GPUI churn:** pre-1.0 APIs are changing during the repo move. Keep the UI layer thin over `springtail-core` so churn stays contained.
- **Licence choice:** stay MIT/Apache (matches Sniffnet) and don't copy LuLu (GPLv3) code.
- **Liquid Glass look:** GPUI draws its own UI, so it won't get native Liquid Glass materials automatically. Expect a close look-alike (blur and vibrancy are partly possible through window background settings) rather than a pixel match. Springtail should have its **own visual identity**, not a copy of Little Snitch's UI or artwork.

## 7. Reference projects
- Sniffnet: https://github.com/GyulyVGC/sniffnet
- GPUI: https://gpui.rs · https://github.com/zed-industries/gpui · components: https://github.com/longbridge/gpui-component
- LuLu (open-source macOS NE firewall, GPLv3, for ideas only): https://github.com/objective-see/LuLu
- Little Snitch for Linux (eBPF + Rust, partly open source): https://obdev.at/blog/little-snitch-for-linux/
- Apple docs: `NEFilterDataProvider`, `NEDNSProxyProvider`, `OSSystemExtensionRequest`
- hickory-dns (Rust DoH/DoT/DoQ): https://github.com/hickory-dns/hickory-dns

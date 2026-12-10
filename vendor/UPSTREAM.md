# Vendored upstream code

| Path | Upstream | Version | Commit |
|---|---|---|---|
| `sniffnet/` | https://github.com/GyulyVGC/sniffnet | v1.6.0 | 92eeafe66747ee7e20247912891a5df01a442ddc |

Sniffnet is MIT/Apache-2.0. The fork is kept unmodified so upstream fixes can be diffed in; code is
moved into `crates/` (see `specs/001-core-extraction/MOVED.md`), not edited here.

**Deliberate changes:** three data files are removed.

`resources/services/services.txt` is removed. Upstream generates it from
nmap's `nmap-services`, which is under the Nmap Public Source License, not MIT/Apache. Springtail uses
IANA's public-domain port registry instead (`scripts/update-services.py`). To build the vendored
Sniffnet app itself, restore that file from the upstream commit above; CI does this before running
the fork's tests.

`resources/DB/GeoLite2-Country.mmdb` and `resources/DB/GeoLite2-ASN.mmdb` are removed. MaxMind's GeoLite
licence requires deleting copies within 30 days of each update, which a vendored copy can't meet.
CI copies Springtail's DB-IP Lite databases (`crates/springtail-core/data/geo/`, same mmdb format)
in under those names before running the fork's tests; all 256 pass with them.

Verified 10 Dec 2026 on macOS: `cargo test --locked` in `vendor/sniffnet` passes (254 + 2 tests), with the upstream `services.txt` in place.

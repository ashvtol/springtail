# Vendored upstream code

| Path | Upstream | Version | Commit |
|---|---|---|---|
| `sniffnet/` | https://github.com/GyulyVGC/sniffnet | v1.6.0 | 92eeafe66747ee7e20247912891a5df01a442ddc |

Sniffnet is MIT/Apache-2.0. The fork is kept unmodified so upstream fixes can be diffed in; code is
moved into `crates/` (see `specs/001-core-extraction/MOVED.md`), not edited here.

Verified 10 Dec 2026 on macOS: `cargo test --locked` in `vendor/sniffnet` passes (254 + 2 tests).

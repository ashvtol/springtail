//! HTTP downloads for subscriptions and blocklists (R-GRP-02, R-BLK-03): macOS's own
//! TLS and trust store, conditional requests, size and time limits.

use springtail_rules::sync::{Fetched, Fetcher, Validators};
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

/// Big enough for the largest catalogue list (about 70 MB), small enough to refuse junk.
pub const MAX_BYTES: u64 = 200 * 1024 * 1024;

pub struct HttpFetcher {
    agent: ureq::Agent,
}

impl Default for HttpFetcher {
    fn default() -> Self {
        let config = ureq::Agent::config_builder()
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .timeout_global(Some(Duration::from_secs(120)))
            .http_status_as_error(false)
            .user_agent(concat!("Springtail/", env!("CARGO_PKG_VERSION")))
            .build();
        Self {
            agent: config.into(),
        }
    }
}

impl Fetcher for HttpFetcher {
    fn fetch(&self, url: &str, v: &Validators) -> Result<Fetched, String> {
        if !url.starts_with("https://") {
            return Err("only https:// addresses are allowed".into());
        }
        let mut req = self.agent.get(url);
        if let Some(etag) = &v.etag {
            req = req.header("If-None-Match", etag);
        }
        if let Some(lm) = &v.last_modified {
            req = req.header("If-Modified-Since", lm);
        }
        let mut resp = req.call().map_err(|e| e.to_string())?;
        let status = resp.status();
        if status == 304 {
            return Ok(Fetched::NotModified);
        }
        if !status.is_success() {
            return Err(format!(
                "the server answered {} {}",
                status.as_u16(),
                status.canonical_reason().unwrap_or("")
            )
            .trim_end()
            .to_owned());
        }
        let header = |name: &str| {
            resp.headers()
                .get(name)
                .and_then(|h| h.to_str().ok())
                .map(str::to_owned)
        };
        let etag = header("etag");
        let last_modified = header("last-modified");
        let text = resp
            .body_mut()
            .with_config()
            .limit(MAX_BYTES)
            .read_to_string()
            .map_err(|e| e.to_string())?;
        Ok(Fetched::Body {
            text,
            etag,
            last_modified,
        })
    }
}

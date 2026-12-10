//! Springtail's UI-free engine (spec 001). Pure Rust: no UI or OS-framework crates.
//! All side effects go through traits (`FlowSource`, `Clock`, `GeoLookup`, `DnsResolver`).

pub use sniffnet_packet_parser::Protocol;

pub mod accounting;
pub mod blocklist;
pub mod clock;
pub mod engine;
pub mod geo;
pub mod model;
pub mod rdns;
pub mod service;
mod service_query;
pub mod snapshot;
pub mod source;

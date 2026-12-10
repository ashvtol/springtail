//! Springtail's UI-free engine (spec 001). Pure Rust: no UI or OS-framework crates.
//! All side effects go through traits (`FlowSource`, `Clock`, `GeoLookup`, `DnsResolver`).

pub use sniffnet_packet_parser::Protocol;

pub mod blocklist;
pub mod geo;
pub mod service;
mod service_query;

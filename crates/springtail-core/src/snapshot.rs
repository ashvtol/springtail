//! `CoreSnapshot`: what the engine publishes every interval (R-CORE-08). Plain data, no UI types.

use crate::geo::{CountryCode, GeoInfo};
use crate::model::{AppIdentity, Direction, FlowKey, Timestamp, Traffic};
use crate::service::{Service, ServiceCategory};
use serde::Serialize;
use std::net::IpAddr;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConnectionInfo {
    pub key: FlowKey,
    pub app: Option<AppIdentity>,
    pub service: Service,
    pub traffic: Traffic,
    pub first_seen: Timestamp,
    pub last_seen: Timestamp,
    /// Which side sent the connection's first packet: `Incoming` means the remote end
    /// connected to this Mac.
    pub opened_by: Direction,
    /// Reverse DNS name of the remote host, once resolved.
    pub remote_name: Option<String>,
    pub geo: GeoInfo,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HostInfo {
    pub ip: IpAddr,
    pub name: Option<String>,
    pub geo: GeoInfo,
    pub traffic: Traffic,
    pub first_seen: Timestamp,
    pub last_seen: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppTotals {
    /// `None`: traffic not attributed to a process.
    pub app: Option<AppIdentity>,
    pub traffic: Traffic,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ServiceTotals {
    pub service: Service,
    pub category: ServiceCategory,
    pub traffic: Traffic,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CountryTotals {
    pub country: CountryCode,
    pub traffic: Traffic,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CoreSnapshot {
    /// Increases by one per snapshot.
    pub seq: u64,
    pub taken_at: Timestamp,
    /// Totals since the engine started.
    pub totals: Traffic,
    /// Traffic since the previous snapshot (feeds the live chart).
    pub delta: Traffic,
    /// Time covered by `delta`, in ms.
    pub delta_ms: u64,
    /// True for the last snapshot of a source that finished (e.g. end of a pcap file).
    pub finished: bool,
    pub connections: Vec<ConnectionInfo>,
    pub hosts: Vec<HostInfo>,
    pub apps: Vec<AppTotals>,
    pub services: Vec<ServiceTotals>,
    pub countries: Vec<CountryTotals>,
}

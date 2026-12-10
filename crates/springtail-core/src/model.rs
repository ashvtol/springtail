//! Plain data types shared by the engine and its consumers. No UI types (R-CORE-09).

use crate::Protocol;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::path::PathBuf;

/// Milliseconds since the Unix epoch.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct Timestamp(pub u64);

impl Timestamp {
    pub fn saturating_sub(self, other: Timestamp) -> u64 {
        self.0.saturating_sub(other.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Direction {
    Outgoing,
    Incoming,
}

/// A process, as plain data (R-CORE-09). The UI loads icons from `path`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AppIdentity {
    pub pid: u32,
    pub path: PathBuf,
    pub signing_id: Option<String>,
    pub team_id: Option<String>,
    pub display_name: String,
}

impl AppIdentity {
    /// Stable key for per-app totals: one entry per executable, not per pid.
    pub fn key(&self) -> AppKey {
        AppKey(
            self.signing_id
                .clone()
                .unwrap_or_else(|| self.path.to_string_lossy().into_owned()),
        )
    }
}

/// Groups connections of the same app across pids.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AppKey(pub String);

/// One end of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Endpoint {
    pub ip: IpAddr,
    pub port: Option<u16>,
}

/// A connection seen from this Mac: both directions of traffic share one key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FlowKey {
    #[serde(with = "protocol_serde")]
    pub protocol: Protocol,
    pub local: Endpoint,
    pub remote: Endpoint,
}

impl Ord for FlowKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.protocol as u8, self.local, self.remote).cmp(&(
            other.protocol as u8,
            other.local,
            other.remote,
        ))
    }
}

impl PartialOrd for FlowKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// Traffic observed on one connection since the previous event for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowEvent {
    pub at: Timestamp,
    pub key: FlowKey,
    pub direction: Direction,
    pub bytes: u64,
    pub packets: u64,
    pub app: Option<AppIdentity>,
}

/// Byte and packet counters in both directions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Traffic {
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub packets_in: u64,
    pub packets_out: u64,
}

impl Traffic {
    pub fn add(&mut self, direction: Direction, bytes: u64, packets: u64) {
        match direction {
            Direction::Incoming => {
                self.bytes_in += bytes;
                self.packets_in += packets;
            }
            Direction::Outgoing => {
                self.bytes_out += bytes;
                self.packets_out += packets;
            }
        }
    }

    pub fn bytes(&self) -> u64 {
        self.bytes_in + self.bytes_out
    }

    pub fn packets(&self) -> u64 {
        self.packets_in + self.packets_out
    }
}

mod protocol_serde {
    use crate::Protocol;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(p: &Protocol, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&p.to_string())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Protocol, D::Error> {
        let s = String::deserialize(d)?;
        [
            Protocol::Tcp,
            Protocol::Udp,
            Protocol::Icmpv4,
            Protocol::Icmpv6,
            Protocol::Igmp,
            Protocol::Arp,
        ]
        .into_iter()
        .find(|p| p.to_string() == s)
        .ok_or_else(|| serde::de::Error::custom(format!("unknown protocol {s}")))
    }
}

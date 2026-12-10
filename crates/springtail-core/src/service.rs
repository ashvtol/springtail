//! Port + protocol → service name and category (R-CORE-06). Moved from Sniffnet
//! (`networking/types/service.rs`, `service_category.rs`, `manage_packets::get_service`),
//! without the iced icon/tooltip code.

use crate::Protocol;
use crate::service_query::ServiceQuery;
use serde::{Deserialize, Serialize};

include!(concat!(env!("OUT_DIR"), "/services.rs"));
include!(concat!(env!("OUT_DIR"), "/service_categories.rs"));

/// Upper-layer service of a connection.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, PartialOrd, Ord,
)]
pub enum Service {
    /// A known service from the IANA port registry (`data/services.txt`).
    Name(&'static str),
    /// Ports present, but no known service.
    #[default]
    Unknown,
    /// The protocol has no ports (ICMP, ARP, IGMP).
    NotApplicable,
}

/// General purpose of a service (Sniffnet's 20 categories + Other).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, PartialOrd, Ord,
)]
pub enum ServiceCategory {
    Web,
    Email,
    Chat,
    Media,
    Files,
    Storage,
    Database,
    Remote,
    Management,
    Discovery,
    Network,
    Vpn,
    Identity,
    Printing,
    Gaming,
    Industrial,
    Development,
    Middleware,
    Security,
    Licensing,
    #[default]
    Other,
}

impl ServiceCategory {
    pub const ALL: [ServiceCategory; 21] = [
        Self::Web,
        Self::Email,
        Self::Chat,
        Self::Media,
        Self::Files,
        Self::Storage,
        Self::Database,
        Self::Remote,
        Self::Management,
        Self::Discovery,
        Self::Network,
        Self::Vpn,
        Self::Identity,
        Self::Printing,
        Self::Gaming,
        Self::Industrial,
        Self::Development,
        Self::Middleware,
        Self::Security,
        Self::Licensing,
        Self::Other,
    ];
}

impl Service {
    /// Looks up one port.
    pub fn for_port(port: u16, protocol: Protocol) -> Service {
        SERVICES
            .get(&ServiceQuery(port, protocol))
            .map_or(Service::Unknown, |n| Service::Name(n))
    }

    pub fn category(self) -> ServiceCategory {
        match self {
            Service::Name(name) => SERVICE_CATEGORIES.get(name).copied().unwrap_or_default(),
            _ => ServiceCategory::Other,
        }
    }

    /// Picks the service of a connection from both ports (Sniffnet's scoring):
    /// a known service on a well-known port (< 1024) wins; ties go to the remote port.
    pub fn for_connection(
        protocol: Protocol,
        local_port: Option<u16>,
        remote_port: Option<u16>,
    ) -> Service {
        if protocol.is_portless() {
            return Service::NotApplicable;
        }
        let (Some(local), Some(remote)) = (local_port, remote_port) else {
            return Service::NotApplicable;
        };
        let score = |s: Service, port: u16, bonus: bool| -> u8 {
            let known = u8::from(matches!(s, Service::Name(_)));
            known * (if port < 1024 { 3 } else { 1 } + u8::from(bonus))
        };
        let (sl, sr) = (
            Service::for_port(local, protocol),
            Service::for_port(remote, protocol),
        );
        if score(sl, local, false) > score(sr, remote, true) {
            sl
        } else {
            sr
        }
    }
}

impl std::fmt::Display for Service {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Service::Name(n) => f.write_str(n),
            Service::Unknown => f.write_str("?"),
            Service::NotApplicable => f.write_str("-"),
        }
    }
}

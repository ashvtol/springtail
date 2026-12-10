//! Where flow events come from (R-CORE-02): a trait, a scripted fake, and pcap.
//! In S4 the Network Extension becomes another `FlowSource`.

use crate::model::{Direction, Endpoint, FlowEvent, FlowKey, Timestamp};
use sniffnet_packet_parser::{LinkType, ParsedPacket};
use std::collections::{HashSet, VecDeque};
use std::net::IpAddr;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum SourcePoll {
    Events(Vec<FlowEvent>),
    /// Nothing arrived within the wait; the source is still running.
    Idle,
    /// The source ended (end of file, capture closed).
    Finished,
    Failed(String),
}

pub trait FlowSource: Send {
    /// Returns the next batch, waiting at most `max_wait`.
    fn poll(&mut self, max_wait: Duration) -> SourcePoll;
}

/// Scripted source for tests: returns each batch once, then `Finished`.
#[derive(Default)]
pub struct FakeFlowSource {
    batches: VecDeque<SourcePoll>,
}

impl FakeFlowSource {
    pub fn new(batches: impl IntoIterator<Item = Vec<FlowEvent>>) -> Self {
        Self {
            batches: batches.into_iter().map(SourcePoll::Events).collect(),
        }
    }

    pub fn push(&mut self, batch: Vec<FlowEvent>) {
        self.batches.push_back(SourcePoll::Events(batch));
    }

    pub fn push_idle(&mut self) {
        self.batches.push_back(SourcePoll::Idle);
    }
}

impl FlowSource for FakeFlowSource {
    fn poll(&mut self, _max_wait: Duration) -> SourcePoll {
        self.batches.pop_front().unwrap_or(SourcePoll::Finished)
    }
}

/// Turns parsed packets into flow events, deciding direction from local addresses.
#[derive(Debug, Clone, Default)]
pub struct PacketClassifier {
    local: HashSet<IpAddr>,
}

impl PacketClassifier {
    pub fn new(local_addresses: impl IntoIterator<Item = IpAddr>) -> Self {
        Self {
            local: local_addresses.into_iter().collect(),
        }
    }

    /// Packet → event. A packet from a local address is outgoing; to a local address,
    /// incoming. When neither end is local (e.g. an imported capture with unknown
    /// addresses) the source is treated as local.
    pub fn event(&self, parsed: &ParsedPacket, at: Timestamp) -> FlowEvent {
        let n = &parsed.net_info;
        let t = &parsed.transport_info;
        let src = Endpoint {
            ip: n.src_ip,
            port: t.src_port,
        };
        let dst = Endpoint {
            ip: n.dst_ip,
            port: t.dst_port,
        };
        let incoming = !self.local.contains(&n.src_ip) && self.local.contains(&n.dst_ip);
        let (direction, local, remote) = if incoming {
            (Direction::Incoming, dst, src)
        } else {
            (Direction::Outgoing, src, dst)
        };
        FlowEvent {
            at,
            key: FlowKey {
                protocol: t.protocol,
                local,
                remote,
            },
            direction,
            bytes: parsed.bytes_count() as u64,
            packets: 1,
            app: None,
        }
    }
}

fn ts(h: &pcap::PacketHeader) -> Timestamp {
    #[allow(clippy::useless_conversion)]
    let ms = i64::from(h.ts.tv_sec) * 1000 + i64::from(h.ts.tv_usec) / 1000;
    Timestamp(ms.max(0) as u64)
}

/// Replays a capture file. Each poll returns up to `batch` packets.
pub struct PcapFileSource {
    cap: pcap::Capture<pcap::Offline>,
    link: LinkType,
    classifier: PacketClassifier,
    batch: usize,
    recording: Option<pcap::Savefile>,
}

impl PcapFileSource {
    pub fn open(path: &std::path::Path, classifier: PacketClassifier) -> Result<Self, pcap::Error> {
        let cap = pcap::Capture::from_file(path)?;
        let link = LinkType::from_pcap(cap.get_datalink());
        Ok(Self {
            cap,
            link,
            classifier,
            batch: 1024,
            recording: None,
        })
    }

    /// Also writes every packet read to `path` (R-MON-10 export).
    pub fn with_recording(mut self, path: &std::path::Path) -> Result<Self, pcap::Error> {
        self.recording = Some(self.cap.savefile(path)?);
        Ok(self)
    }
}

impl FlowSource for PcapFileSource {
    fn poll(&mut self, _max_wait: Duration) -> SourcePoll {
        let mut events = Vec::new();
        while events.len() < self.batch {
            match self.cap.next_packet() {
                Ok(p) => {
                    if let Some(rec) = self.recording.as_mut() {
                        rec.write(&p);
                    }
                    if let Some(parsed) = ParsedPacket::from_bytes(p.data, self.link) {
                        events.push(self.classifier.event(&parsed, ts(p.header)));
                    }
                }
                Err(pcap::Error::NoMorePackets) => {
                    if let Some(rec) = self.recording.as_mut() {
                        let _ = rec.flush();
                    }
                    break;
                }
                Err(e) => return SourcePoll::Failed(e.to_string()),
            }
        }
        if events.is_empty() {
            SourcePoll::Finished
        } else {
            SourcePoll::Events(events)
        }
    }
}

/// Live capture on a network interface (needs capture permission: ChmodBPF on macOS).
pub struct PcapLiveSource {
    cap: pcap::Capture<pcap::Active>,
    link: LinkType,
    classifier: PacketClassifier,
    recording: Option<pcap::Savefile>,
}

impl PcapLiveSource {
    /// Opens `device` (or the default device) with a short read timeout so `poll` returns often.
    pub fn open(device: Option<&str>) -> Result<Self, pcap::Error> {
        let dev = match device {
            Some(name) => pcap::Device::list()?
                .into_iter()
                .find(|d| d.name == name)
                .ok_or(pcap::Error::PcapError(format!("no device {name}")))?,
            None => {
                pcap::Device::lookup()?.ok_or(pcap::Error::PcapError("no default device".into()))?
            }
        };
        let local = dev.addresses.iter().map(|a| a.addr).collect::<Vec<_>>();
        let cap = pcap::Capture::from_device(dev)?
            .immediate_mode(true)
            .timeout(100)
            .snaplen(256)
            .open()?;
        let link = LinkType::from_pcap(cap.get_datalink());
        Ok(Self {
            cap,
            link,
            classifier: PacketClassifier::new(local),
            recording: None,
        })
    }

    /// Also writes every captured packet (256-byte snaplen) to `path` (R-MON-10 export).
    pub fn with_recording(mut self, path: &std::path::Path) -> Result<Self, pcap::Error> {
        self.recording = Some(self.cap.savefile(path)?);
        Ok(self)
    }
}

impl FlowSource for PcapLiveSource {
    fn poll(&mut self, _max_wait: Duration) -> SourcePoll {
        let mut events = Vec::new();
        loop {
            match self.cap.next_packet() {
                Ok(p) => {
                    if let Some(rec) = self.recording.as_mut() {
                        rec.write(&p);
                    }
                    if let Some(parsed) = ParsedPacket::from_bytes(p.data, self.link) {
                        events.push(self.classifier.event(&parsed, ts(p.header)));
                    }
                    if events.len() >= 4096 {
                        break;
                    }
                }
                Err(pcap::Error::TimeoutExpired) => {
                    if let Some(rec) = self.recording.as_mut() {
                        let _ = rec.flush();
                    }
                    break;
                }
                Err(e) => return SourcePoll::Failed(e.to_string()),
            }
        }
        if events.is_empty() {
            SourcePoll::Idle
        } else {
            SourcePoll::Events(events)
        }
    }
}

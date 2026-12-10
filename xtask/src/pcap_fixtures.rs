//! Golden pcap fixtures for R-CORE-10.
//!
//! `generate` writes small synthetic captures. `sniffnet_reference` computes the totals
//! the way Sniffnet v1.6.0 does (`src/networking/parse_packets.rs`): each packet that
//! `ParsedPacket::from_bytes` accepts adds `bytes_count()` bytes and one packet to its
//! directional address-port pair. The JSON it writes is the golden file the core is tested against.

use etherparse::PacketBuilder;
use serde_json::json;
use sniffnet_packet_parser::{LinkType, ParsedPacket};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

/// The capturing Mac in every fixture.
pub const LOCAL_V4: [u8; 4] = [192, 168, 1, 10];
pub const LOCAL_V6: [u8; 16] = [0xfd, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x10];
const MAC_LOCAL: [u8; 6] = [0x02, 0, 0, 0, 0, 0x10];
const MAC_ROUTER: [u8; 6] = [0x02, 0, 0, 0, 0, 0x01];

struct Writer {
    buf: Vec<u8>,
    t_us: u64,
}

impl Writer {
    fn new() -> Self {
        let mut buf = Vec::new();
        buf.extend_from_slice(&0xa1b2_c3d4u32.to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&4u16.to_le_bytes());
        buf.extend_from_slice(&0i32.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&65535u32.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes()); // LINKTYPE_ETHERNET
        Self {
            buf,
            t_us: 1_765_000_000_000_000,
        }
    }

    fn packet(&mut self, data: &[u8]) {
        self.t_us += 1_500;
        self.buf
            .extend_from_slice(&((self.t_us / 1_000_000) as u32).to_le_bytes());
        self.buf
            .extend_from_slice(&((self.t_us % 1_000_000) as u32).to_le_bytes());
        self.buf
            .extend_from_slice(&(data.len() as u32).to_le_bytes());
        self.buf
            .extend_from_slice(&(data.len() as u32).to_le_bytes());
        self.buf.extend_from_slice(data);
    }

    fn tcp4(&mut self, out: bool, remote: [u8; 4], lport: u16, rport: u16, payload: usize) {
        let (s, d, sp, dp, sm, dm) = if out {
            (LOCAL_V4, remote, lport, rport, MAC_LOCAL, MAC_ROUTER)
        } else {
            (remote, LOCAL_V4, rport, lport, MAC_ROUTER, MAC_LOCAL)
        };
        let b = PacketBuilder::ethernet2(sm, dm)
            .ipv4(s, d, 64)
            .tcp(sp, dp, 1, 65535);
        let mut v = Vec::new();
        b.write(&mut v, &vec![0x5a; payload]).expect("tcp4");
        self.packet(&v);
    }

    fn udp4(&mut self, out: bool, remote: [u8; 4], lport: u16, rport: u16, payload: usize) {
        let (s, d, sp, dp, sm, dm) = if out {
            (LOCAL_V4, remote, lport, rport, MAC_LOCAL, MAC_ROUTER)
        } else {
            (remote, LOCAL_V4, rport, lport, MAC_ROUTER, MAC_LOCAL)
        };
        let b = PacketBuilder::ethernet2(sm, dm).ipv4(s, d, 64).udp(sp, dp);
        let mut v = Vec::new();
        b.write(&mut v, &vec![0x11; payload]).expect("udp4");
        self.packet(&v);
    }

    fn tcp6(&mut self, out: bool, remote: [u8; 16], lport: u16, rport: u16, payload: usize) {
        let (s, d, sp, dp, sm, dm) = if out {
            (LOCAL_V6, remote, lport, rport, MAC_LOCAL, MAC_ROUTER)
        } else {
            (remote, LOCAL_V6, rport, lport, MAC_ROUTER, MAC_LOCAL)
        };
        let b = PacketBuilder::ethernet2(sm, dm)
            .ipv6(s, d, 64)
            .tcp(sp, dp, 1, 65535);
        let mut v = Vec::new();
        b.write(&mut v, &vec![0x66; payload]).expect("tcp6");
        self.packet(&v);
    }

    fn icmp4(&mut self, out: bool, remote: [u8; 4], seq: u16) {
        let (s, d, sm, dm) = if out {
            (LOCAL_V4, remote, MAC_LOCAL, MAC_ROUTER)
        } else {
            (remote, LOCAL_V4, MAC_ROUTER, MAC_LOCAL)
        };
        let b = PacketBuilder::ethernet2(sm, dm)
            .ipv4(s, d, 64)
            .icmpv4_echo_request(7, seq);
        let mut v = Vec::new();
        b.write(&mut v, &[0u8; 56]).expect("icmp");
        self.packet(&v);
    }

    fn vlan_udp4(&mut self, remote: [u8; 4], payload: usize) {
        let b = PacketBuilder::ethernet2(MAC_LOCAL, MAC_ROUTER)
            .single_vlan(etherparse::VlanId::try_new(42).expect("vlan"))
            .ipv4(LOCAL_V4, remote, 64)
            .udp(5353, 5353);
        let mut v = Vec::new();
        b.write(&mut v, &vec![0x22; payload]).expect("vlan");
        self.packet(&v);
    }

    /// Bytes that no parser accepts (must be skipped, as Sniffnet does).
    fn garbage(&mut self) {
        self.packet(&[0xde, 0xad, 0xbe, 0xef, 0, 1, 2]);
    }
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
}

fn web_session() -> Vec<u8> {
    let mut w = Writer::new();
    let server = [93, 184, 216, 34];
    w.udp4(true, [8, 8, 8, 8], 53001, 53, 32);
    w.udp4(false, [8, 8, 8, 8], 53001, 53, 48);
    w.tcp4(true, server, 52000, 443, 0);
    w.tcp4(false, server, 52000, 443, 0);
    w.tcp4(true, server, 52000, 443, 0);
    w.tcp4(true, server, 52000, 443, 517);
    for i in 0..12 {
        w.tcp4(false, server, 52000, 443, 1200 + i * 10);
        w.tcp4(true, server, 52000, 443, 0);
    }
    w.buf
}

fn mixed() -> Vec<u8> {
    let mut w = Writer::new();
    let v6 = [
        0x2a, 0x00, 0x14, 0x50, 0x40, 0x01, 0x08, 0x12, 0, 0, 0, 0, 0, 0, 0x20, 0x0e,
    ];
    for i in 0..5 {
        w.tcp6(true, v6, 53000, 443, 100 * i);
        w.tcp6(false, v6, 53000, 443, 900);
    }
    for s in 0..4 {
        w.icmp4(true, [1, 1, 1, 1], s);
        w.icmp4(false, [1, 1, 1, 1], s);
    }
    w.vlan_udp4([224, 0, 0, 251], 120);
    w.garbage();
    w.udp4(true, [17, 253, 144, 10], 123, 123, 48);
    w.udp4(false, [17, 253, 144, 10], 123, 123, 48);
    // a local server: remote client connects to our ssh
    w.tcp4(false, [203, 0, 113, 7], 22, 61022, 64);
    w.tcp4(true, [203, 0, 113, 7], 22, 61022, 320);
    w.buf
}

fn many_hosts() -> Vec<u8> {
    let mut w = Writer::new();
    let mut r = Lcg(42);
    for _ in 0..400 {
        let host = [104, 16, r.next(8) as u8, 1 + r.next(20) as u8];
        let lport = 49152 + r.next(64) as u16;
        let rport = [80u16, 443, 8080, 5223][r.next(4) as usize];
        let out = r.next(3) == 0;
        let payload = r.next(1400) as usize;
        w.tcp4(out, host, lport, rport, payload);
    }
    w.buf
}

/// Totals computed the way Sniffnet v1.6.0 computes them.
pub fn sniffnet_reference(path: &Path) -> serde_json::Value {
    let mut cap = pcap::Capture::from_file(path).expect("open pcap");
    let link = LinkType::from_pcap(cap.get_datalink());
    let mut pairs: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let (mut packets, mut bytes, mut skipped) = (0u64, 0u64, 0u64);
    while let Ok(p) = cap.next_packet() {
        let Some(parsed) = ParsedPacket::from_bytes(p.data, link) else {
            skipped += 1;
            continue;
        };
        let b = parsed.bytes_count() as u64;
        let n = &parsed.net_info;
        let t = &parsed.transport_info;
        let port = |p: Option<u16>| p.map_or("-".to_string(), |p| p.to_string());
        let key = format!(
            "{} {} {} {} {}",
            t.protocol,
            n.src_ip,
            port(t.src_port),
            n.dst_ip,
            port(t.dst_port)
        );
        let e = pairs.entry(key).or_default();
        e.0 += b;
        e.1 += 1;
        packets += 1;
        bytes += b;
    }
    let pairs: Vec<_> = pairs
        .into_iter()
        .map(|(k, (b, p))| json!({"pair": k, "bytes": b, "packets": p}))
        .collect();
    json!({
        "source": "Sniffnet v1.6.0 accounting (parse_packets.rs) via sniffnet-packet-parser",
        "packets": packets,
        "bytes": bytes,
        "skipped_unparsable": skipped,
        "pairs": pairs,
    })
}

pub fn generate(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for (name, data) in [
        ("web_session", web_session()),
        ("mixed", mixed()),
        ("many_hosts", many_hosts()),
    ] {
        let pcap = dir.join(format!("{name}.pcap"));
        std::fs::File::create(&pcap)?.write_all(&data)?;
        let golden = sniffnet_reference(&pcap);
        let text = serde_json::to_string_pretty(&golden).map_err(std::io::Error::other)?;
        std::fs::write(dir.join(format!("{name}.golden.json")), text + "\n")?;
        println!("wrote {}", pcap.display());
    }
    Ok(())
}

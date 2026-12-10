//! Starts the core engine on a background thread and hands its snapshots to the UI.
//! S4 replaces pcap with the Network Extension as the main `FlowSource`.

use crate::monitor::favourites::FavouritesFile;
use crate::monitor::history_view::HistoryFeed;
use crate::monitor::view::MonitorFeed;
use springtail_core::Protocol;
use springtail_core::clock::{Clock, SystemClock};
use springtail_core::engine::Engine;
use springtail_core::geo::MmdbGeo;
use springtail_core::model::{AppIdentity, Direction, Endpoint, FlowEvent, FlowKey};
use springtail_core::rdns::{DnsResolver, ReverseDns, SystemResolver};
use springtail_core::source::{
    FlowSource, PacketClassifier, PcapFileSource, PcapLiveSource, SourcePoll,
};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// Folder for Springtail's own files (`~/Library/Application Support/Springtail`).
pub fn support_dir() -> PathBuf {
    std::env::var_os("HOME").map_or_else(std::env::temp_dir, |h| {
        Path::new(&h).join("Library/Application Support/Springtail")
    })
}

/// Traffic history database (S6, R-HIS-01).
pub fn history_path() -> PathBuf {
    support_dir().join("history.sqlite")
}

/// Records live snapshots into the history database at `path` on a background thread,
/// passing every snapshot on. If the database can't be opened, `rx` comes back unchanged.
pub fn with_history(
    rx: mpsc::Receiver<springtail_core::snapshot::CoreSnapshot>,
    path: &Path,
) -> mpsc::Receiver<springtail_core::snapshot::CoreSnapshot> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match springtail_store::HistoryStore::open(path) {
        // A spawn failure consumes `rx`; it only happens when the OS refuses threads.
        Ok(store) => match springtail_store::record_history(rx, store) {
            Ok(tee) => tee.snapshots,
            Err(e) => {
                log::error!("could not start the history thread: {e}");
                mpsc::channel().1
            }
        },
        Err(e) => {
            log::warn!("traffic history is off: {e}");
            rx
        }
    }
}

/// Where the live capture is recorded for File ▸ Export Capture (R-MON-10).
pub fn recording_path() -> PathBuf {
    support_dir().join("current-capture.pcap")
}

/// R-MON-10: copies the live recording to `dest`. The error is a sentence for the user.
pub fn export_recording(src: &Path, dest: &Path) -> Result<(), String> {
    if !src.exists() {
        return Err("No live capture has been recorded yet, so there is nothing to export.".into());
    }
    std::fs::copy(src, dest)
        .map(|_| ())
        .map_err(|e| format!("Couldn’t save the capture to {}: {e}", dest.display()))
}

/// Wires File ▸ Import Capture… (opens the file in a new monitor window) and
/// File ▸ Export Capture… (saves the live recording).
pub fn install_file_actions(
    appearance: std::rc::Rc<dyn crate::theme::SystemAppearance>,
    cx: &mut gpui::App,
) {
    use crate::menus::{ExportPcap, ImportPcap};
    use gpui::PathPromptOptions;
    use gpui::prelude::*;
    cx.on_action(move |_: &ImportPcap, cx| {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open Capture".into()),
        });
        let appearance = appearance.clone();
        cx.spawn(async move |cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            cx.update(|cx| {
                let feed = start_file(&path, vec![]);
                crate::app::open_main_window(feed, appearance, cx).detach_and_log_err(cx);
            });
        })
        .detach();
    });
    cx.on_action(|_: &ExportPcap, cx| {
        let dest = cx.prompt_for_new_path(&home_dir(), Some("Springtail Capture.pcap"));
        cx.spawn(async move |_| {
            let Ok(Ok(Some(dest))) = dest.await else {
                return;
            };
            if let Err(e) = export_recording(&recording_path(), &dest) {
                log::error!("{e}");
            }
        })
        .detach();
    });
}

fn home_dir() -> PathBuf {
    std::env::var_os("HOME").map_or_else(std::env::temp_dir, PathBuf::from)
}

fn spawn(
    source: Box<dyn FlowSource>,
    resolver: Arc<dyn DnsResolver>,
) -> Result<mpsc::Receiver<springtail_core::snapshot::CoreSnapshot>, String> {
    let (tx, rx) = mpsc::channel();
    Engine::new(
        source,
        Arc::new(MmdbGeo::bundled()),
        Arc::new(SystemClock),
        tx,
    )
    .with_reverse_dns(ReverseDns::new(resolver, 4))
    .spawn()
    .map_err(|e| format!("could not start the capture thread: {e}"))?;
    Ok(rx)
}

fn feed(
    rx: Result<mpsc::Receiver<springtail_core::snapshot::CoreSnapshot>, String>,
    history: Option<HistoryFeed>,
) -> MonitorFeed {
    match rx {
        Ok(rx) => MonitorFeed {
            snapshots: Some(rx),
            status: None,
            favourites_file: FavouritesFile::default_location(),
            history,
        },
        Err(status) => MonitorFeed {
            snapshots: None,
            status: Some(status),
            favourites_file: FavouritesFile::default_location(),
            history,
        },
    }
}

/// A read connection to the history database at `path` for the history panel.
pub fn history_reader(path: &Path) -> Option<HistoryFeed> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match springtail_store::HistoryStore::open(path) {
        Ok(store) => Some(HistoryFeed {
            source: Arc::new(std::sync::Mutex::new(store)),
            clock: Arc::new(SystemClock),
        }),
        Err(e) => {
            log::warn!("traffic history can't be shown: {e}");
            None
        }
    }
}

/// Live capture on the default interface, recording to `recording_path()`.
pub fn start_live(device: Option<&str>) -> MonitorFeed {
    let source = PcapLiveSource::open(device).map_err(|e| {
        format!(
            "Springtail can’t capture traffic yet ({e}). Capture needs read access to /dev/bpf*: install Wireshark’s ChmodBPF helper, \
             or open a saved capture with File ▸ Import Capture…. Real per-app monitoring arrives with the network extension."
        )
    });
    let source = source.and_then(|s| {
        let _ = std::fs::create_dir_all(support_dir());
        Ok(match s.with_recording(&recording_path()) {
            Ok(rec) => rec,
            Err(e) => {
                log::warn!("capture will not be recorded: {e}");
                PcapLiveSource::open(device).map_err(|e| e.to_string())?
            }
        })
    });
    // Only live traffic goes into history; demos and imported files don't.
    feed(
        source
            .and_then(|s| spawn(Box::new(s), Arc::new(SystemResolver)))
            .map(|rx| with_history(rx, &history_path())),
        history_reader(&history_path()),
    )
}

/// Replays a capture file (File ▸ Import Capture…).
pub fn start_file(path: &Path, local: Vec<IpAddr>) -> MonitorFeed {
    let source = PcapFileSource::open(path, PacketClassifier::new(local))
        .map_err(|e| format!("Could not open {}: {e}", path.display()));
    feed(
        source.and_then(|s| spawn(Box::new(s), Arc::new(SystemResolver))),
        None,
    )
}

/// Demo mode's own history file, kept apart from the real one.
pub fn demo_history_path() -> PathBuf {
    support_dir().join("demo-history.sqlite")
}

/// Fills an empty history file with a year of made-up app traffic: busier in the day,
/// quieter at weekends. Does nothing if the file already has data.
pub fn seed_demo_history(
    path: &Path,
    now: springtail_core::model::Timestamp,
) -> Result<(), String> {
    use springtail_core::model::Timestamp;
    use springtail_store::{Dimension, HistoryStore, Sample};
    const HOUR: u64 = 3_600_000;
    const DAY: u64 = 24 * HOUR;
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let mut store = HistoryStore::open(path).map_err(|e| e.to_string())?;
    if store.key_count().map_err(|e| e.to_string())? > 0 {
        return Ok(());
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut rand = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % 1000
    };
    // Per-app share of a busy hour, in MB.
    let apps: Vec<(&str, u64)> = DEMO_APPS
        .iter()
        .zip([40u64, 120, 25, 60, 1, 2])
        .map(|((name, _, _), mb)| (*name, mb))
        .collect();
    // Busy hours follow local time.
    let offset_ms = jiff::Timestamp::from_millisecond(now.0 as i64)
        .map(|t| i64::from(jiff::tz::TimeZone::system().to_offset(t).seconds()) * 1000)
        .unwrap_or(0);
    let this_hour = now.0 - now.0 % HOUR;
    let mut samples = Vec::new();
    let mut at = this_hour - 365 * DAY;
    while at < this_hour {
        let local = (at as i64 + offset_ms).max(0) as u64;
        let hour = (local % DAY) / HOUR;
        let weekday = (local / DAY + 4) % 7; // 0 = Sunday
        let weekend = if weekday == 0 || weekday == 6 { 3 } else { 10 };
        let daytime = if (8..23).contains(&hour) { 10 } else { 1 };
        for (name, mb) in &apps {
            let bytes = mb * 1_000_000 * daytime * weekend / 100 * (500 + rand()) / 1000;
            samples.push(Sample {
                at: Timestamp(at),
                dim: Dimension::App,
                key: (*name).into(),
                bytes_in: bytes,
                bytes_out: bytes / 12,
            });
        }
        at += HOUR;
    }
    store.record(&samples).map_err(|e| e.to_string())
}

/// Synthetic traffic for demos and screenshots (`--demo`), with its own history.
pub fn start_demo() -> MonitorFeed {
    let path = demo_history_path();
    if let Err(e) = seed_demo_history(&path, SystemClock.now()) {
        log::warn!("demo history not seeded: {e}");
    }
    feed(
        spawn(demo_source(), Arc::new(DemoResolver)).map(|rx| with_history(rx, &path)),
        history_reader(&path),
    )
}

/// The demo's synthetic traffic, for tests.
#[doc(hidden)]
pub fn demo_source() -> Box<dyn FlowSource> {
    Box::new(DemoSource::new())
}

struct DemoResolver;

impl DnsResolver for DemoResolver {
    fn reverse(&self, ip: IpAddr) -> Option<String> {
        DEMO_HOSTS
            .iter()
            .find(|(_, a, _)| a.parse::<IpAddr>().ok() == Some(ip))
            .map(|(h, _, _)| (*h).to_owned())
    }
}

const DEMO_HOSTS: [(&str, &str, u16); 14] = [
    ("api.github.com", "140.82.112.6", 443),
    ("github.com", "140.82.112.3", 443),
    ("www.apple.com", "17.253.144.10", 443),
    ("gateway.icloud.com", "17.248.211.66", 443),
    ("imap.mail.me.com", "17.42.251.41", 993),
    ("smtp.mail.me.com", "17.42.251.56", 587),
    ("www.google.com", "142.250.185.68", 443),
    ("fonts.gstatic.com", "142.250.185.99", 443),
    ("slack.com", "34.192.236.115", 443),
    ("edge.slack-edge.com", "3.160.150.12", 443),
    ("time.apple.com", "17.253.4.125", 123),
    ("dns.google", "8.8.8.8", 53),
    ("www.bbc.co.uk", "151.101.0.81", 443),
    ("api.spotify.com", "35.186.224.25", 443),
];

const DEMO_APPS: [(&str, &str, &[usize]); 6] = [
    (
        "Safari",
        "/Applications/Safari.app/Contents/MacOS/Safari",
        &[0, 1, 2, 6, 7, 12],
    ),
    (
        "Mail",
        "/System/Applications/Mail.app/Contents/MacOS/Mail",
        &[4, 5],
    ),
    (
        "Slack",
        "/Applications/Slack.app/Contents/MacOS/Slack",
        &[8, 9],
    ),
    (
        "Spotify",
        "/Applications/Spotify.app/Contents/MacOS/Spotify",
        &[13, 6],
    ),
    ("timed", "/usr/libexec/timed", &[10]),
    ("mDNSResponder", "/usr/sbin/mDNSResponder", &[11]),
];

struct DemoSource {
    clock: SystemClock,
    seed: u64,
    /// Connections already opened; this Mac sends the first packet of each.
    opened: std::collections::HashSet<FlowKey>,
}

impl DemoSource {
    fn new() -> Self {
        Self {
            clock: SystemClock,
            seed: 0x5eed,
            opened: std::collections::HashSet::new(),
        }
    }

    fn rand(&mut self, n: u64) -> u64 {
        self.seed = self
            .seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.seed >> 33) % n.max(1)
    }
}

impl FlowSource for DemoSource {
    fn poll(&mut self, max_wait: Duration) -> SourcePoll {
        std::thread::sleep(max_wait.min(Duration::from_millis(200)));
        let now = self.clock.now();
        let mut events = Vec::new();
        for _ in 0..(3 + self.rand(6)) {
            let (name, path, hosts) = DEMO_APPS[self.rand(DEMO_APPS.len() as u64) as usize];
            let (_, ip, port) = DEMO_HOSTS[hosts[self.rand(hosts.len() as u64) as usize]];
            let proto = if port == 53 || port == 123 {
                Protocol::Udp
            } else {
                Protocol::Tcp
            };
            let key = FlowKey {
                protocol: proto,
                local: Endpoint {
                    ip: [192, 168, 1, 10].into(),
                    port: Some(49152 + (name.len() as u16) * 97 + port % 13),
                },
                remote: Endpoint {
                    ip: ip.parse().unwrap_or([0, 0, 0, 0].into()),
                    port: Some(port),
                },
            };
            let app = AppIdentity {
                pid: 300 + name.len() as u32,
                path: path.into(),
                signing_id: Some(format!("com.example.{}", name.to_lowercase())),
                team_id: None,
                display_name: name.into(),
            };
            let incoming = self.rand(3) > 0 && !self.opened.insert(key);
            let size = if incoming {
                400 + self.rand(30_000)
            } else {
                80 + self.rand(1_500)
            };
            events.push(FlowEvent {
                at: now,
                key,
                direction: if incoming {
                    Direction::Incoming
                } else {
                    Direction::Outgoing
                },
                bytes: size,
                packets: 1 + size / 1400,
                app: Some(app),
            });
        }
        SourcePoll::Events(events)
    }
}

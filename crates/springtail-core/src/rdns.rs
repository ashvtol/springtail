//! Asynchronous reverse DNS (R-CORE-05). Lookups run on worker threads; the accounting
//! loop only enqueues requests and collects finished answers, so it never waits.

use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

pub trait DnsResolver: Send + Sync {
    /// Blocking PTR lookup. `None` when there is no name.
    fn reverse(&self, ip: IpAddr) -> Option<String>;
}

/// The operating system resolver.
pub struct SystemResolver;

impl DnsResolver for SystemResolver {
    fn reverse(&self, ip: IpAddr) -> Option<String> {
        dns_lookup::lookup_addr(&ip)
            .ok()
            .filter(|name| name.parse::<IpAddr>().is_err())
    }
}

/// Non-blocking front end for a `DnsResolver`.
pub struct ReverseDns {
    requests: Sender<IpAddr>,
    answers: Receiver<(IpAddr, Option<String>)>,
    asked: HashSet<IpAddr>,
}

impl ReverseDns {
    pub fn new(resolver: Arc<dyn DnsResolver>, workers: usize) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<IpAddr>();
        let (ans_tx, ans_rx) = mpsc::channel();
        let req_rx = Arc::new(Mutex::new(req_rx));
        for i in 0..workers.max(1) {
            let (rx, tx, resolver) = (req_rx.clone(), ans_tx.clone(), resolver.clone());
            let spawned = std::thread::Builder::new()
                .name(format!("springtail-rdns-{i}"))
                .spawn(move || {
                    loop {
                        let next = match rx.lock() {
                            Ok(guard) => guard.recv(),
                            Err(_) => return,
                        };
                        let Ok(ip) = next else { return };
                        if tx.send((ip, resolver.reverse(ip))).is_err() {
                            return;
                        }
                    }
                });
            if let Err(e) = spawned {
                log::error!("could not start reverse DNS worker: {e}");
            }
        }
        Self {
            requests: req_tx,
            answers: ans_rx,
            asked: HashSet::new(),
        }
    }

    /// Queues a lookup once per address. Never blocks.
    pub fn request(&mut self, ip: IpAddr) {
        if self.asked.insert(ip) {
            let _ = self.requests.send(ip);
        }
    }

    /// Answers that arrived since the last call. Never blocks.
    pub fn drain(&mut self) -> Vec<(IpAddr, Option<String>)> {
        self.answers.try_iter().collect()
    }

    pub fn pending(&self) -> usize {
        self.asked.len()
    }
}

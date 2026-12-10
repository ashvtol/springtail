//! Per-connection, host, app, service and country totals (R-CORE-03).

use crate::geo::{CountryCode, GeoInfo, GeoLookup};
use crate::model::{AppIdentity, AppKey, Direction, FlowEvent, FlowKey, Timestamp, Traffic};
use crate::service::Service;
use crate::snapshot::{AppTotals, ConnectionInfo, CountryTotals, HostInfo, ServiceTotals};
use std::collections::HashMap;
use std::net::IpAddr;

#[derive(Debug, Clone)]
struct Conn {
    app: Option<AppIdentity>,
    service: Service,
    traffic: Traffic,
    first_seen: Timestamp,
    last_seen: Timestamp,
    opened_by: Direction,
}

#[derive(Debug, Clone, Default)]
struct Host {
    name: Option<String>,
    geo: GeoInfo,
    traffic: Traffic,
    first_seen: Timestamp,
    last_seen: Timestamp,
}

#[derive(Default)]
pub struct Accounting {
    totals: Traffic,
    connections: HashMap<FlowKey, Conn>,
    hosts: HashMap<IpAddr, Host>,
    apps: HashMap<Option<AppKey>, (Option<AppIdentity>, Traffic)>,
    services: HashMap<Service, Traffic>,
    countries: HashMap<CountryCode, Traffic>,
}

impl Accounting {
    /// Adds one event. Returns the remote IP when it is new, so the caller can start
    /// a reverse DNS lookup for it.
    pub fn apply(&mut self, ev: &FlowEvent, geo: &dyn GeoLookup) -> Option<IpAddr> {
        let (dir, bytes, packets) = (ev.direction, ev.bytes, ev.packets);
        self.totals.add(dir, bytes, packets);

        let conn = self.connections.entry(ev.key).or_insert_with(|| Conn {
            app: None,
            service: Service::for_connection(
                ev.key.protocol,
                ev.key.local.port,
                ev.key.remote.port,
            ),
            traffic: Traffic::default(),
            first_seen: ev.at,
            last_seen: ev.at,
            opened_by: dir,
        });
        if ev.at < conn.first_seen {
            conn.opened_by = dir;
        }
        conn.traffic.add(dir, bytes, packets);
        conn.last_seen = conn.last_seen.max(ev.at);
        conn.first_seen = conn.first_seen.min(ev.at);
        if conn.app.is_none() {
            conn.app.clone_from(&ev.app);
        }
        let app = conn.app.clone();
        let service = conn.service;

        let remote = ev.key.remote.ip;
        let mut new_host = None;
        let host = self.hosts.entry(remote).or_insert_with(|| {
            new_host = Some(remote);
            Host {
                geo: geo.lookup(remote),
                first_seen: ev.at,
                last_seen: ev.at,
                ..Host::default()
            }
        });
        host.traffic.add(dir, bytes, packets);
        host.last_seen = host.last_seen.max(ev.at);
        let country = host.geo.country;

        let app_entry = self
            .apps
            .entry(app.as_ref().map(AppIdentity::key))
            .or_insert_with(|| (app.clone(), Traffic::default()));
        app_entry.1.add(dir, bytes, packets);
        self.services
            .entry(service)
            .or_default()
            .add(dir, bytes, packets);
        if let Some(c) = country {
            self.countries
                .entry(c)
                .or_default()
                .add(dir, bytes, packets);
        }
        new_host
    }

    /// Stores a reverse DNS answer for a host.
    pub fn set_host_name(&mut self, ip: IpAddr, name: Option<String>) {
        if let Some(h) = self.hosts.get_mut(&ip) {
            h.name = name;
        }
    }

    pub fn totals(&self) -> Traffic {
        self.totals
    }

    pub fn connection_traffic(&self, key: &FlowKey) -> Option<Traffic> {
        self.connections.get(key).map(|c| c.traffic)
    }

    pub fn host_traffic(&self, ip: &IpAddr) -> Option<Traffic> {
        self.hosts.get(ip).map(|h| h.traffic)
    }

    pub fn host_name(&self, ip: &IpAddr) -> Option<&str> {
        self.hosts.get(ip).and_then(|h| h.name.as_deref())
    }

    pub fn app_traffic(&self, app: Option<&AppKey>) -> Option<Traffic> {
        self.apps.get(&app.cloned()).map(|(_, t)| *t)
    }

    pub fn service_traffic(&self, s: Service) -> Option<Traffic> {
        self.services.get(&s).copied()
    }

    pub fn country_traffic(&self, c: CountryCode) -> Option<Traffic> {
        self.countries.get(&c).copied()
    }

    pub fn connections(&self) -> Vec<ConnectionInfo> {
        let mut v: Vec<ConnectionInfo> = self
            .connections
            .iter()
            .map(|(key, c)| {
                let host = self.hosts.get(&key.remote.ip);
                ConnectionInfo {
                    key: *key,
                    app: c.app.clone(),
                    service: c.service,
                    traffic: c.traffic,
                    first_seen: c.first_seen,
                    last_seen: c.last_seen,
                    opened_by: c.opened_by,
                    remote_name: host.and_then(|h| h.name.clone()),
                    geo: host.map(|h| h.geo.clone()).unwrap_or_default(),
                }
            })
            .collect();
        v.sort_by_key(|c| c.key);
        v
    }

    pub fn hosts(&self) -> Vec<HostInfo> {
        let mut v: Vec<HostInfo> = self
            .hosts
            .iter()
            .map(|(ip, h)| HostInfo {
                ip: *ip,
                name: h.name.clone(),
                geo: h.geo.clone(),
                traffic: h.traffic,
                first_seen: h.first_seen,
                last_seen: h.last_seen,
            })
            .collect();
        v.sort_by_key(|h| h.ip);
        v
    }

    pub fn apps(&self) -> Vec<AppTotals> {
        let mut v: Vec<AppTotals> = self
            .apps
            .values()
            .map(|(app, t)| AppTotals {
                app: app.clone(),
                traffic: *t,
            })
            .collect();
        v.sort_by(|a, b| a.app.cmp(&b.app));
        v
    }

    pub fn services(&self) -> Vec<ServiceTotals> {
        let mut v: Vec<ServiceTotals> = self
            .services
            .iter()
            .map(|(s, t)| ServiceTotals {
                service: *s,
                category: s.category(),
                traffic: *t,
            })
            .collect();
        v.sort_by_key(|s| s.service);
        v
    }

    pub fn countries(&self) -> Vec<CountryTotals> {
        let mut v: Vec<CountryTotals> = self
            .countries
            .iter()
            .map(|(c, t)| CountryTotals {
                country: *c,
                traffic: *t,
            })
            .collect();
        v.sort_by_key(|c| c.country);
        v
    }
}

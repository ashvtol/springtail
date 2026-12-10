//! `MonitorViewModel`: turns `CoreSnapshot`s into sidebar, tree rows, chart and inspector
//! data (spec 002 Design). Plain Rust, no GPUI, so it is unit-tested directly.

use super::chart::TrafficSeries;
use super::favourites::{Favourite, Favourites};
use super::inspector::Inspector;
use springtail_core::model::{AppIdentity, Traffic};
use springtail_core::snapshot::{ConnectionInfo, CoreSnapshot};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashSet};
use std::hash::{Hash, Hasher};

/// Source-list sidebar entries (R-MON-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SidebarItem {
    All,
    Apps,
    Domains,
    Countries,
    Favourites,
}

impl SidebarItem {
    pub const ALL: [SidebarItem; 5] = [
        Self::All,
        Self::Apps,
        Self::Domains,
        Self::Countries,
        Self::Favourites,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All Connections",
            Self::Apps => "Apps",
            Self::Domains => "Domains",
            Self::Countries => "Countries",
            Self::Favourites => "Favourites",
        }
    }

    /// SF Symbol shown next to the label.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::All => "network",
            Self::Apps => "app",
            Self::Domains => "globe",
            Self::Countries => "flag",
            Self::Favourites => "star",
        }
    }
}

/// One level of the connection tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dimension {
    App,
    Domain,
    Host,
    Country,
}

/// Tree shapes the user can pick (R-MON-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Grouping {
    /// app → domain → host
    AppDomainHost,
    /// country → domain → app
    CountryDomainApp,
    /// domain → host → app
    DomainHostApp,
}

impl Grouping {
    pub fn levels(self) -> [Dimension; 3] {
        match self {
            Self::AppDomainHost => [Dimension::App, Dimension::Domain, Dimension::Host],
            Self::CountryDomainApp => [Dimension::Country, Dimension::Domain, Dimension::App],
            Self::DomainHostApp => [Dimension::Domain, Dimension::Host, Dimension::App],
        }
    }
}

/// Stable row identity: survives snapshot updates (R-MON-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u64);

#[derive(Debug, Clone, PartialEq)]
pub enum RowKind {
    Group(Dimension),
    Connection,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: NodeId,
    pub depth: usize,
    pub kind: RowKind,
    pub label: String,
    /// Service and protocol for connections; connection count for groups.
    pub detail: String,
    pub traffic: Traffic,
    pub expandable: bool,
    pub expanded: bool,
    pub favourite: bool,
    pub country: Option<String>,
}

#[derive(Debug, Clone)]
struct Node {
    id: NodeId,
    kind: RowKind,
    label: String,
    detail: String,
    traffic: Traffic,
    favourite: Option<Favourite>,
    country: Option<String>,
    /// Index into `connections` for leaves.
    connection: Option<usize>,
    children: Vec<Node>,
}

pub struct MonitorViewModel {
    connections: Vec<ConnectionInfo>,
    sidebar: SidebarItem,
    grouping: Grouping,
    query: String,
    expanded: HashSet<NodeId>,
    expand_all: bool,
    selected: Option<NodeId>,
    favourites: Favourites,
    chart: TrafficSeries,
    tree: Vec<Node>,
    rows: Vec<Row>,
    last_seq: u64,
}

impl Default for MonitorViewModel {
    fn default() -> Self {
        Self::new(Favourites::default())
    }
}

fn hash_of(parts: &[&str]) -> NodeId {
    let mut h = DefaultHasher::new();
    parts.hash(&mut h);
    NodeId(h.finish())
}

/// Row ID of a connection: 5-tuple + app (spec 002 Design).
pub fn connection_id(c: &ConnectionInfo) -> NodeId {
    let mut h = DefaultHasher::new();
    c.key.hash(&mut h);
    c.app.as_ref().map(AppIdentity::key).hash(&mut h);
    NodeId(h.finish())
}

/// Second-level domain of a host name: `api.github.com` → `github.com`,
/// `bbc.co.uk` stays `bbc.co.uk`.
pub fn registrable_domain(host: &str) -> String {
    let labels: Vec<&str> = host.trim_end_matches('.').split('.').collect();
    if labels.len() <= 2 || host.parse::<std::net::IpAddr>().is_ok() {
        return host.to_owned();
    }
    let n = labels.len();
    let sld = labels[n - 2];
    let take = if labels[n - 1].len() == 2
        && ["co", "com", "net", "org", "ac", "gov", "edu", "ne", "or"].contains(&sld)
    {
        3
    } else {
        2
    };
    labels[n.saturating_sub(take)..].join(".")
}

pub fn host_label(c: &ConnectionInfo) -> String {
    c.remote_name
        .clone()
        .unwrap_or_else(|| c.key.remote.ip.to_string())
}

pub fn app_label(c: &ConnectionInfo) -> String {
    c.app
        .as_ref()
        .map_or_else(|| "Unknown Process".to_owned(), |a| a.display_name.clone())
}

fn app_key(c: &ConnectionInfo) -> String {
    c.app.as_ref().map_or_else(String::new, |a| a.key().0)
}

fn country_label(c: &ConnectionInfo) -> String {
    c.geo
        .country
        .map_or_else(|| "Unknown".to_owned(), |cc| cc.to_string())
}

fn dimension_value(d: Dimension, c: &ConnectionInfo) -> (String, String, Option<Favourite>) {
    // (grouping key, label, favourite handle)
    match d {
        Dimension::App => (
            app_key(c),
            app_label(c),
            c.app.as_ref().map(|a| Favourite::App(a.key().0)),
        ),
        Dimension::Domain => {
            let d = registrable_domain(&host_label(c));
            (d.clone(), d.clone(), Some(Favourite::Host(d)))
        }
        Dimension::Host => {
            let h = host_label(c);
            (h.clone(), h.clone(), Some(Favourite::Host(h)))
        }
        Dimension::Country => (country_label(c), country_label(c), None),
    }
}

fn add(a: &mut Traffic, b: &Traffic) {
    a.bytes_in += b.bytes_in;
    a.bytes_out += b.bytes_out;
    a.packets_in += b.packets_in;
    a.packets_out += b.packets_out;
}

fn connection_detail(c: &ConnectionInfo) -> String {
    let port = c
        .key
        .remote
        .port
        .map(|p| format!(" · port {p}"))
        .unwrap_or_default();
    format!("{} · {}{port}", c.service, c.key.protocol)
}

impl MonitorViewModel {
    pub fn new(favourites: Favourites) -> Self {
        Self {
            connections: Vec::new(),
            sidebar: SidebarItem::All,
            grouping: Grouping::AppDomainHost,
            query: String::new(),
            expanded: HashSet::new(),
            expand_all: false,
            selected: None,
            favourites,
            chart: TrafficSeries::default(),
            tree: Vec::new(),
            rows: Vec::new(),
            last_seq: 0,
        }
    }

    // ---- inputs ----

    /// New data from the core. Keeps selection, expansion and query (R-MON-02).
    pub fn apply_snapshot(&mut self, snap: &CoreSnapshot) {
        if snap.seq != self.last_seq {
            self.chart.push(
                snap.taken_at.0,
                snap.delta.bytes_in,
                snap.delta.bytes_out,
                snap.delta_ms,
            );
            self.last_seq = snap.seq;
        }
        self.connections.clone_from(&snap.connections);
        self.rebuild();
    }

    pub fn select_sidebar(&mut self, item: SidebarItem) {
        self.sidebar = item;
        self.grouping = match item {
            SidebarItem::Countries => Grouping::CountryDomainApp,
            SidebarItem::Domains => Grouping::DomainHostApp,
            SidebarItem::All | SidebarItem::Apps | SidebarItem::Favourites => {
                Grouping::AppDomainHost
            }
        };
        self.rebuild();
    }

    pub fn set_grouping(&mut self, g: Grouping) {
        self.grouping = g;
        self.rebuild();
    }

    /// Plain-text search over app, host, IP, port, service and country (R-MON-07).
    pub fn set_query(&mut self, q: &str) {
        self.query = q.trim().to_lowercase();
        self.rebuild();
    }

    pub fn toggle_expanded(&mut self, id: NodeId) {
        if !self.expanded.insert(id) {
            self.expanded.remove(&id);
        }
        self.flatten();
    }

    pub fn set_expand_all(&mut self, on: bool) {
        self.expand_all = on;
        self.flatten();
    }

    pub fn select(&mut self, id: Option<NodeId>) {
        self.selected = id;
    }

    pub fn select_index(&mut self, ix: usize) {
        self.selected = self.rows.get(ix).map(|r| r.id);
    }

    /// Moves the selection up or down by `delta` rows (keyboard navigation).
    pub fn move_selection(&mut self, delta: isize) {
        if self.rows.is_empty() {
            return;
        }
        let cur = self.selected_index().map_or(-1, |i| i as isize);
        let next = (cur + delta).clamp(0, self.rows.len() as isize - 1) as usize;
        self.select_index(next);
    }

    /// Stars or un-stars the selected row's app, domain or host (R-MON-09).
    pub fn toggle_favourite_selected(&mut self) -> Option<bool> {
        let id = self.selected?;
        let fav = find(&self.tree, id).and_then(|n| n.favourite.clone())?;
        let on = self.favourites.toggle(fav);
        self.rebuild();
        Some(on)
    }

    // ---- outputs ----

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn sidebar(&self) -> SidebarItem {
        self.sidebar
    }

    pub fn grouping(&self) -> Grouping {
        self.grouping
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn selected(&self) -> Option<NodeId> {
        self.selected
    }

    pub fn selected_index(&self) -> Option<usize> {
        let id = self.selected?;
        self.rows.iter().position(|r| r.id == id)
    }

    pub fn chart(&self) -> &TrafficSeries {
        &self.chart
    }

    pub fn favourites(&self) -> &Favourites {
        &self.favourites
    }

    pub fn connection_count(&self) -> usize {
        self.connections.len()
    }

    /// Inspector content for the selected row (R-MON-05).
    /// Connections the list currently shows (after sidebar and search filters).
    pub fn connections_in_view(&self) -> Vec<&ConnectionInfo> {
        let mut out = Vec::new();
        for n in &self.tree {
            self.collect_leaves(n, &mut out);
        }
        out
    }

    /// Connections under the selected row, or `None` when nothing is selected.
    pub fn selected_connections(&self) -> Option<Vec<&ConnectionInfo>> {
        let node = find(&self.tree, self.selected?)?;
        let mut out = Vec::new();
        self.collect_leaves(node, &mut out);
        Some(out)
    }

    fn collect_leaves<'a>(&'a self, node: &Node, out: &mut Vec<&'a ConnectionInfo>) {
        if let Some(ix) = node.connection {
            out.extend(self.connections.get(ix));
        }
        for child in &node.children {
            self.collect_leaves(child, out);
        }
    }

    pub fn inspector(&self) -> Option<Inspector> {
        let node = find(&self.tree, self.selected?)?;
        Some(match node.connection {
            Some(ix) => Inspector::for_connection(&self.connections[ix]),
            None => Inspector::for_group(
                &node.label,
                group_title(&node.kind),
                node.traffic,
                count_leaves(node),
            ),
        })
    }

    // ---- building ----

    fn matches(&self, c: &ConnectionInfo) -> bool {
        let q = &self.query;
        if q.is_empty() {
            return true;
        }
        let port = c.key.remote.port.map(|p| p.to_string()).unwrap_or_default();
        let local_port = c.key.local.port.map(|p| p.to_string()).unwrap_or_default();
        let app = c.app.as_ref();
        [
            app_label(c),
            app.map(|a| a.path.to_string_lossy().into_owned())
                .unwrap_or_default(),
            host_label(c),
            c.key.remote.ip.to_string(),
            port,
            local_port,
            c.service.to_string(),
            c.key.protocol.to_string(),
            country_label(c),
        ]
        .iter()
        .any(|field| field.to_lowercase().contains(q.as_str()))
    }

    fn is_favourite_connection(&self, c: &ConnectionInfo) -> bool {
        let host = host_label(c);
        let favs = &self.favourites;
        c.app
            .as_ref()
            .is_some_and(|a| favs.contains(&Favourite::App(a.key().0)))
            || favs.contains(&Favourite::Host(host.clone()))
            || favs.contains(&Favourite::Host(registrable_domain(&host)))
            || favs.contains(&Favourite::Service(c.service.to_string()))
    }

    fn rebuild(&mut self) {
        let visible: Vec<usize> = (0..self.connections.len())
            .filter(|&i| {
                let c = &self.connections[i];
                self.matches(c)
                    && (self.sidebar != SidebarItem::Favourites || self.is_favourite_connection(c))
            })
            .collect();
        let levels = self.grouping.levels();
        self.tree = self.build_level(&levels, &visible, &[]);
        self.flatten();
    }

    fn build_level(&self, levels: &[Dimension], conns: &[usize], path: &[&str]) -> Vec<Node> {
        let Some((&dim, rest)) = levels.split_first() else {
            let mut leaves: Vec<Node> = conns
                .iter()
                .map(|&i| {
                    let c = &self.connections[i];
                    let port = c
                        .key
                        .remote
                        .port
                        .map(|p| format!(":{p}"))
                        .unwrap_or_default();
                    Node {
                        id: connection_id(c),
                        kind: RowKind::Connection,
                        label: format!("{}{port}", host_label(c)),
                        detail: connection_detail(c),
                        traffic: c.traffic,
                        favourite: Some(Favourite::Service(c.service.to_string())),
                        country: c.geo.country.map(|cc| cc.to_string()),
                        connection: Some(i),
                        children: Vec::new(),
                    }
                })
                .collect();
            leaves.sort_by(|a, b| a.label.cmp(&b.label).then(a.id.cmp(&b.id)));
            return leaves;
        };
        let mut groups: BTreeMap<String, (String, Option<Favourite>, Vec<usize>)> = BTreeMap::new();
        for &i in conns {
            let (key, label, fav) = dimension_value(dim, &self.connections[i]);
            groups
                .entry(key)
                .or_insert_with(|| (label, fav, Vec::new()))
                .2
                .push(i);
        }
        let mut nodes: Vec<Node> = groups
            .into_iter()
            .map(|(key, (label, fav, members))| {
                let mut p: Vec<&str> = path.to_vec();
                let dim_tag = format!("{dim:?}");
                p.push(&dim_tag);
                p.push(&key);
                let children = self.build_level(rest, &members, &p);
                let mut traffic = Traffic::default();
                for &i in &members {
                    add(&mut traffic, &self.connections[i].traffic);
                }
                let country = if dim == Dimension::Country {
                    Some(label.clone())
                } else {
                    None
                };
                let n = members.len();
                Node {
                    id: hash_of(&p),
                    kind: RowKind::Group(dim),
                    label,
                    detail: if n == 1 {
                        "1 connection".into()
                    } else {
                        format!("{n} connections")
                    },
                    traffic,
                    favourite: fav,
                    country,
                    connection: None,
                    children,
                }
            })
            .collect();
        nodes.sort_by(|a, b| {
            a.label
                .to_lowercase()
                .cmp(&b.label.to_lowercase())
                .then(a.id.cmp(&b.id))
        });
        nodes
    }

    fn flatten(&mut self) {
        let mut rows = Vec::with_capacity(self.connections.len());
        flatten_into(
            &self.tree,
            0,
            &self.expanded,
            self.expand_all,
            &self.favourites,
            &mut rows,
        );
        self.rows = rows;
    }
}

fn flatten_into(
    nodes: &[Node],
    depth: usize,
    expanded: &HashSet<NodeId>,
    all: bool,
    favs: &Favourites,
    out: &mut Vec<Row>,
) {
    for n in nodes {
        let is_open = all || expanded.contains(&n.id);
        out.push(Row {
            id: n.id,
            depth,
            kind: n.kind.clone(),
            label: n.label.clone(),
            detail: n.detail.clone(),
            traffic: n.traffic,
            expandable: !n.children.is_empty(),
            expanded: is_open && !n.children.is_empty(),
            favourite: n.favourite.as_ref().is_some_and(|f| favs.contains(f)),
            country: n.country.clone(),
        });
        if is_open {
            flatten_into(&n.children, depth + 1, expanded, all, favs, out);
        }
    }
}

fn find(nodes: &[Node], id: NodeId) -> Option<&Node> {
    for n in nodes {
        if n.id == id {
            return Some(n);
        }
        if let Some(found) = find(&n.children, id) {
            return Some(found);
        }
    }
    None
}

fn count_leaves(n: &Node) -> usize {
    if n.connection.is_some() {
        1
    } else {
        n.children.iter().map(count_leaves).sum()
    }
}

fn group_title(kind: &RowKind) -> &'static str {
    match kind {
        RowKind::Group(Dimension::App) => "App",
        RowKind::Group(Dimension::Domain) => "Domain",
        RowKind::Group(Dimension::Host) => "Host",
        RowKind::Group(Dimension::Country) => "Country",
        RowKind::Connection => "Connection",
    }
}

//! `MonitorViewModel`: turns `CoreSnapshot`s into sidebar, tree rows, chart and inspector
//! data (spec 002 Design). Plain Rust, no GPUI, so it is unit-tested directly.

use super::chart::TrafficSeries;
use super::favourites::{Favourite, Favourites};
use super::inspector::{Inspector, format_bytes};
use super::search::Query;
use springtail_core::model::{AppIdentity, Timestamp, Traffic};
use springtail_core::snapshot::{ConnectionInfo, CoreSnapshot};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashSet};
use std::hash::{Hash, Hasher};

/// List columns that can be sorted by (R-UI-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SortColumn {
    Name,
    DataIn,
    DataOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Sort {
    pub column: SortColumn,
    pub ascending: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self {
            column: SortColumn::Name,
            ascending: true,
        }
    }
}

/// Source-list sidebar entries (R-MON-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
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
    /// The app's binary, on app group rows (for its icon, R-UI-05).
    pub app_path: Option<std::path::PathBuf>,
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
    app_path: Option<std::path::PathBuf>,
    /// Index into `connections` for leaves.
    connection: Option<usize>,
    children: Vec<Node>,
}

pub struct MonitorViewModel {
    connections: Vec<ConnectionInfo>,
    sidebar: SidebarItem,
    grouping: Grouping,
    query: String,
    parsed: Query,
    /// Time of the latest snapshot; `since:` counts back from it.
    now: Timestamp,
    expanded: HashSet<NodeId>,
    expand_all: bool,
    /// The row the inspector shows: the last one clicked.
    selected: Option<NodeId>,
    /// Every selected row, in the order they were added (R-UI-08).
    selection: Vec<NodeId>,
    /// Where a ⇧-click range starts.
    anchor: Option<NodeId>,
    sort: Sort,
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
            parsed: Query::default(),
            now: Timestamp::default(),
            expanded: HashSet::new(),
            expand_all: false,
            selected: None,
            selection: Vec::new(),
            anchor: None,
            sort: Sort::default(),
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
        self.now = snap.taken_at;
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

    /// Search: plain text over app, host, IP, port, service and country (R-MON-07), plus
    /// tokens such as `app:` and `since:1h` (R-SRC-01; see `search.rs`).
    pub fn set_query(&mut self, q: &str) {
        self.query = q.trim().to_lowercase();
        self.parsed = Query::parse(&self.query);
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

    /// Selects just this row (a plain click), or nothing.
    pub fn select(&mut self, id: Option<NodeId>) {
        self.selected = id;
        self.anchor = id;
        self.selection = id.into_iter().collect();
    }

    pub fn select_index(&mut self, ix: usize) {
        self.select(self.rows.get(ix).map(|r| r.id));
    }

    /// ⌘A: every visible row.
    pub fn select_all(&mut self) {
        self.selection = self.rows.iter().map(|r| r.id).collect();
        if self.selected.is_none() {
            self.selected = self.selection.first().copied();
        }
    }

    /// ⌘-click: adds the row to the selection, or takes it out (R-UI-08).
    pub fn toggle_in_selection(&mut self, id: NodeId) {
        if let Some(i) = self.selection.iter().position(|s| *s == id) {
            self.selection.remove(i);
            if self.selected == Some(id) {
                self.selected = self.selection.last().copied();
            }
        } else {
            self.selection.push(id);
            self.selected = Some(id);
        }
        self.anchor = Some(id);
    }

    /// ⇧-click: selects every visible row from the last clicked one to `id` (R-UI-08).
    pub fn extend_selection_to(&mut self, id: NodeId) {
        let pos = |x: NodeId| self.rows.iter().position(|r| r.id == x);
        let (Some(to), Some(from)) = (pos(id), self.anchor.and_then(pos)) else {
            return self.select(Some(id));
        };
        let (lo, hi) = (from.min(to), from.max(to));
        self.selection = self.rows[lo..=hi].iter().map(|r| r.id).collect();
        self.selected = Some(id);
    }

    pub fn is_selected(&self, id: NodeId) -> bool {
        self.selection.contains(&id)
    }

    /// Selected rows that are still in the list, in list order.
    pub fn selection(&self) -> Vec<NodeId> {
        self.rows
            .iter()
            .map(|r| r.id)
            .filter(|id| self.selection.contains(id))
            .collect()
    }

    pub fn sort(&self) -> Sort {
        self.sort
    }

    pub fn set_sort(&mut self, sort: Sort) {
        self.sort = sort;
        self.rebuild();
    }

    /// A header click: the same column reverses; a new one starts A–Z for names and
    /// biggest first for traffic (R-UI-08).
    pub fn sort_by_column(&mut self, column: SortColumn) {
        let sort = if self.sort.column == column {
            Sort {
                column,
                ascending: !self.sort.ascending,
            }
        } else {
            Sort {
                column,
                ascending: column == SortColumn::Name,
            }
        };
        self.set_sort(sort);
    }

    /// Type-to-select: selects the first visible row whose name starts with `prefix`.
    pub fn type_select(&mut self, prefix: &str) -> bool {
        let prefix = prefix.to_lowercase();
        let hit = self
            .rows
            .iter()
            .find(|r| r.label.to_lowercase().starts_with(&prefix))
            .map(|r| r.id);
        if hit.is_some() {
            self.select(hit);
        }
        hit.is_some()
    }

    /// Copy: one line per selected row, `name, detail, in, out`, tab-separated.
    pub fn selection_text(&self) -> String {
        self.rows
            .iter()
            .filter(|r| self.selection.contains(&r.id))
            .map(|r| {
                format!(
                    "{}\t{}\t{}\t{}",
                    r.label,
                    r.detail,
                    format_bytes(r.traffic.bytes_in),
                    format_bytes(r.traffic.bytes_out)
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Reveal in Finder: each app under the selected rows, once, in list order.
    pub fn selection_app_paths(&self) -> Vec<std::path::PathBuf> {
        let mut out: Vec<std::path::PathBuf> = Vec::new();
        for c in self.selected_connections().unwrap_or_default() {
            if let Some(app) = &c.app
                && !out.contains(&app.path)
            {
                out.push(app.path.clone());
            }
        }
        out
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

    /// Connections under the selected rows, or `None` when nothing is selected.
    pub fn selected_connections(&self) -> Option<Vec<&ConnectionInfo>> {
        let ids = self.selection();
        let ids = if ids.is_empty() {
            self.selected.into_iter().collect()
        } else {
            ids
        };
        let mut out: Vec<&ConnectionInfo> = Vec::new();
        for id in &ids {
            if let Some(node) = find(&self.tree, *id) {
                self.collect_leaves(node, &mut out);
            }
        }
        if ids.is_empty() {
            return None;
        }
        // A row and its parent can both be selected: count each connection once.
        let mut seen = HashSet::new();
        out.retain(|c| seen.insert(c.key));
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

    /// The connection selected in the list, when the selection is one connection (not an
    /// app or host group).
    pub fn selected_connection(&self) -> Option<&ConnectionInfo> {
        let node = find(&self.tree, self.selected?)?;
        node.connection.map(|ix| &self.connections[ix])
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
        self.parsed.is_empty() || self.parsed.matches(c, self.now)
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
                        app_path: None,
                        connection: Some(i),
                        children: Vec::new(),
                    }
                })
                .collect();
            sort_nodes(&mut leaves, self.sort);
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
                let app_path = if dim == Dimension::App {
                    members
                        .first()
                        .and_then(|&i| self.connections[i].app.as_ref())
                        .map(|a| a.path.clone())
                } else {
                    None
                };
                Node {
                    app_path,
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
        sort_nodes(&mut nodes, self.sort);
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

/// Orders one level of the tree by the chosen column; ties fall back to name, then id.
fn sort_nodes(nodes: &mut [Node], sort: Sort) {
    nodes.sort_by(|a, b| {
        let by_name = a
            .label
            .to_lowercase()
            .cmp(&b.label.to_lowercase())
            .then(a.id.cmp(&b.id));
        let primary = match sort.column {
            SortColumn::Name => std::cmp::Ordering::Equal,
            SortColumn::DataIn => a.traffic.bytes_in.cmp(&b.traffic.bytes_in),
            SortColumn::DataOut => a.traffic.bytes_out.cmp(&b.traffic.bytes_out),
        };
        let ord = primary.then(by_name);
        if sort.ascending { ord } else { ord.reverse() }
    });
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
            app_path: n.app_path.clone(),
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

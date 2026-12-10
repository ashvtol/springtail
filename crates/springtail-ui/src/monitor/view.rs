//! The Monitor window (R-MON-01): unified toolbar, source-list sidebar, connection list,
//! inspector. Renders `MonitorViewModel`; holds no behaviour of its own beyond input wiring.

use super::favourites::FavouritesFile;
use super::inspector::{format_bytes, format_rate};
use super::search_field::{SearchEvent, SearchField};
use super::view_model::{MonitorViewModel, NodeId, Row, RowKind, SidebarItem, SortColumn};
use crate::desktop::{self, MenuEntry};
use crate::menus::{
    Copy, Find, FocusNextPane, FocusPreviousPane, RevealInFinder, SelectAll, SortByDataIn,
    SortByDataOut, SortByName, ToggleHistory, ToggleInspector, ToggleMap, ToggleSidebar,
};
use crate::monitor::history_view::{HistoryFeed, HistoryPanel};
use crate::monitor::map::{LatLon, MapModel, World, system_home};
use crate::theme::{self, SYSTEM_FONT, SystemAppearance, Theme, theme};
use crate::window_state::{SavedBounds, SavedLayout};
use gpui::{
    App, Context, Entity, FocusHandle, Focusable, IntoElement, KeyBinding, ParentElement,
    PathBuilder, Render, Role, ScrollStrategy, SharedString, Styled, UniformListScrollHandle,
    Window, actions, canvas, div, point, prelude::*, px, uniform_list,
};
use springtail_core::snapshot::CoreSnapshot;
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

actions!(
    monitor,
    [
        SelectPrevious,
        SelectNext,
        ExpandRow,
        CollapseRow,
        ToggleFavourite
    ]
);

pub fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("up", SelectPrevious, Some("ConnectionList")),
        KeyBinding::new("down", SelectNext, Some("ConnectionList")),
        KeyBinding::new("right", ExpandRow, Some("ConnectionList")),
        KeyBinding::new("left", CollapseRow, Some("ConnectionList")),
        KeyBinding::new("cmd-d", ToggleFavourite, Some("ConnectionList")),
        KeyBinding::new("up", SelectPrevious, Some("Sidebar")),
        KeyBinding::new("down", SelectNext, Some("Sidebar")),
    ]
}

/// The system materials the monitor paints over, made on its first frame (they need the
/// window). Each is `None` where the surface paints its own colour.
#[derive(Default)]
struct Backdrops {
    made: bool,
    sidebar: Option<gpui::NativeView>,
    toolbar: Option<gpui::NativeView>,
    buttons: Option<gpui::NativeView>,
}

impl Backdrops {
    fn make(window: &mut Window, cx: &mut App) -> Self {
        use crate::material::{Surface, backdrop, glass_available, sidebar_material};
        let t = theme(cx).clone();
        let material = sidebar_material(t.translucent_materials, glass_available());
        let mut make = |surface, fallback: crate::theme::Color| {
            let view = backdrop(surface, material, window, cx);
            if let Some(v) = &view {
                v.set_background(fallback, cx);
            }
            view
        };
        Self {
            made: true,
            sidebar: make(Surface::Sidebar, t.palette.sidebar_background),
            toolbar: make(Surface::Toolbar, t.palette.window_background),
            buttons: make(Surface::ToolbarButtons, t.palette.window_background),
        }
    }
}

/// The parts of the window Tab moves between (R-UI-09), in Tab order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Search,
    Sidebar,
    List,
}

/// Where the window's data comes from.
#[derive(Default)]
pub struct MonitorFeed {
    pub snapshots: Option<Receiver<CoreSnapshot>>,
    /// Shown in the empty state, e.g. why capture could not start.
    pub status: Option<String>,
    pub favourites_file: Option<FavouritesFile>,
    /// Traffic history for the history panel; `None` when not recorded (R-HIS-02).
    pub history: Option<HistoryFeed>,
}

/// Width of the Data In / Data Out columns, shared by header and rows so they align.
const BYTES_COLUMN: f32 = 96.;

pub struct MonitorWindow {
    vm: MonitorViewModel,
    feed: Option<Receiver<CoreSnapshot>>,
    status: Option<String>,
    favourites_file: Option<FavouritesFile>,
    search: Entity<SearchField>,
    list_focus: FocusHandle,
    sidebar_focus: FocusHandle,
    /// AppKit materials behind the sidebar and toolbar (R-UI-03, R-UI-06).
    backdrops: Backdrops,
    scroll: UniformListScrollHandle,
    show_sidebar: bool,
    show_inspector: bool,
    history_feed: Option<HistoryFeed>,
    history: Option<Entity<HistoryPanel>>,
    show_map: bool,
    /// The user's approximate location, looked up when the map first opens.
    home: Option<Option<LatLon>>,
    /// Letters typed into the list for type-to-select, and when the last one came.
    typed: (String, std::time::Instant),
    _subscriptions: Vec<gpui::Subscription>,
}

impl MonitorWindow {
    pub fn new(
        feed: MonitorFeed,
        appearance: Rc<dyn SystemAppearance>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(SearchField::new);
        let favourites = feed
            .favourites_file
            .as_ref()
            .map(FavouritesFile::load)
            .unwrap_or_default();
        let mut subs = vec![
            cx.subscribe(&search, |this: &mut Self, _, ev: &SearchEvent, cx| {
                let SearchEvent::Changed(q) = ev;
                this.vm.set_query(q);
                cx.notify();
            }),
        ];
        // R-UI-11: remember the window's frame.
        subs.push(cx.observe_window_bounds(window, |_, window, cx| {
            if let gpui::WindowBounds::Windowed(b) = window.window_bounds() {
                let saved = SavedBounds::from_bounds(b);
                SavedLayout::update(cx, |l| l.bounds = Some(saved));
            }
        }));
        // R-RUI-05: the inspector's matching rules follow rule edits.
        if let Some(rules) = crate::rules::RulesModel::try_get(cx) {
            subs.push(cx.observe(&rules, |_, _, cx| cx.notify()));
        }
        // R-MON-08 / R-UI-02: follow light/dark and accent changes.
        subs.push(cx.observe_window_appearance(window, move |_, _, cx| {
            theme::refresh(appearance.as_ref(), cx);
        }));
        if feed.snapshots.is_some() {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(250))
                        .await;
                    match this.update(cx, |this, cx| this.drain(cx)) {
                        Ok(true) => {}
                        _ => break,
                    }
                }
            })
            .detach();
        }
        let list_focus = cx.focus_handle();
        list_focus.focus(window, cx);
        // R-UI-11: open with the saved sidebar choice and panels.
        let saved = SavedLayout::current(cx);
        let mut vm = MonitorViewModel::new(favourites);
        vm.select_sidebar(saved.sidebar);
        vm.set_sort(saved.sort);
        let history_feed = feed.history;
        let history = saved.show_history.then(|| {
            let feed = history_feed.clone();
            let tz = jiff::tz::TimeZone::system();
            cx.new(|cx| HistoryPanel::new(feed, tz, cx))
        });
        Self {
            vm,
            feed: feed.snapshots,
            status: feed.status,
            favourites_file: feed.favourites_file,
            search,
            list_focus,
            sidebar_focus: cx.focus_handle(),
            backdrops: Backdrops::default(),
            scroll: UniformListScrollHandle::new(),
            show_sidebar: saved.show_sidebar,
            show_inspector: saved.show_inspector,
            history_feed,
            history,
            show_map: saved.show_map,
            home: saved.show_map.then(system_home),
            typed: (String::new(), std::time::Instant::now()),
            _subscriptions: subs,
        }
    }

    pub fn view_model(&self) -> &MonitorViewModel {
        &self.vm
    }

    pub fn view_model_mut(&mut self) -> &mut MonitorViewModel {
        &mut self.vm
    }

    /// Types `text` into the search field, as the user would.
    pub fn set_search_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.search.update(cx, |field, cx| field.set_text(text, cx));
    }

    /// The history panel, while it is shown.
    pub fn history_panel(&self) -> Option<Entity<HistoryPanel>> {
        self.history.clone()
    }

    pub fn toggle_history(&mut self, cx: &mut Context<Self>) {
        if self.history.take().is_none() {
            let feed = self.history_feed.clone();
            let tz = jiff::tz::TimeZone::system();
            self.history = Some(cx.new(|cx| HistoryPanel::new(feed, tz, cx)));
        }
        self.save_layout(cx);
        cx.notify();
    }

    pub fn toggle_map(&mut self, cx: &mut Context<Self>) {
        self.show_map = !self.show_map;
        if self.show_map && self.home.is_none() {
            self.home = Some(system_home());
        }
        self.save_layout(cx);
        cx.notify();
    }

    pub fn toggle_inspector(&mut self, cx: &mut Context<Self>) {
        self.show_inspector = !self.show_inspector;
        self.save_layout(cx);
        cx.notify();
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.show_sidebar = !self.show_sidebar;
        self.save_layout(cx);
        cx.notify();
    }

    pub fn select_sidebar(&mut self, item: SidebarItem, cx: &mut Context<Self>) {
        self.vm.select_sidebar(item);
        self.save_layout(cx);
        cx.notify();
    }

    /// R-UI-11: records what's shown, so the next launch opens the same way.
    fn save_layout(&self, cx: &mut Context<Self>) {
        let (sidebar, show_sidebar, show_inspector) =
            (self.vm.sidebar(), self.show_sidebar, self.show_inspector);
        let (show_history, show_map) = (self.history.is_some(), self.show_map);
        let sort = self.vm.sort();
        SavedLayout::update(cx, |l| {
            l.sort = sort;
            l.sidebar = sidebar;
            l.show_sidebar = show_sidebar;
            l.show_inspector = show_inspector;
            l.show_history = show_history;
            l.show_map = show_map;
        });
    }

    /// What the map shows for the current list and selection (R-MAP-01, R-MAP-02).
    pub fn map_model(&self) -> MapModel {
        let selected = self.vm.selected_connections();
        MapModel::build(
            &self.vm.connections_in_view(),
            selected.as_deref(),
            World::bundled(),
            self.home.flatten(),
        )
    }

    pub fn inspector_visible(&self) -> bool {
        self.show_inspector
    }

    /// Applies the newest pending snapshot. Returns false once the feed is gone.
    fn drain(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(rx) = &self.feed else { return false };
        let mut latest = None;
        loop {
            match rx.try_recv() {
                Ok(s) => latest = Some(s),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.feed = None;
                    break;
                }
            }
        }
        if let Some(s) = latest {
            self.apply_snapshot(&s, cx);
        }
        self.feed.is_some()
    }

    pub fn apply_snapshot(&mut self, snap: &CoreSnapshot, cx: &mut Context<Self>) {
        self.vm.apply_snapshot(snap);
        crate::control_center::LiveTraffic::publish(snap, cx);
        cx.notify();
    }

    fn reveal_selection(&self) {
        if let Some(ix) = self.vm.selected_index() {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
    }

    fn select_previous(&mut self, _: &SelectPrevious, _: &mut Window, cx: &mut Context<Self>) {
        self.vm.move_selection(-1);
        self.reveal_selection();
        cx.notify();
    }

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        self.vm.move_selection(1);
        self.reveal_selection();
        cx.notify();
    }

    fn set_selected_expanded(&mut self, open: bool, cx: &mut Context<Self>) {
        if let Some(row) = self.vm.selected_index().map(|i| self.vm.rows()[i].clone())
            && row.expandable
            && row.expanded != open
        {
            self.vm.toggle_expanded(row.id);
            cx.notify();
        }
    }

    /// The pane holding keyboard focus, if any.
    pub fn focused_pane(&self, window: &Window, cx: &App) -> Option<Pane> {
        if self
            .search
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx)
        {
            Some(Pane::Search)
        } else if self.sidebar_focus.contains_focused(window, cx) {
            Some(Pane::Sidebar)
        } else if self.list_focus.contains_focused(window, cx) {
            Some(Pane::List)
        } else {
            None
        }
    }

    /// R-UI-09: moves focus to the next (or previous) visible pane.
    fn cycle_pane(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let panes: Vec<Pane> = [Pane::Search, Pane::Sidebar, Pane::List]
            .into_iter()
            .filter(|p| *p != Pane::Sidebar || self.show_sidebar)
            .collect();
        let n = panes.len();
        let next = match self
            .focused_pane(window, cx)
            .and_then(|cur| panes.iter().position(|p| *p == cur))
        {
            Some(i) if forward => panes[(i + 1) % n],
            Some(i) => panes[(i + n - 1) % n],
            None => Pane::List,
        };
        self.focus_pane(next, window, cx);
    }

    fn focus_pane(&mut self, pane: Pane, window: &mut Window, cx: &mut Context<Self>) {
        let handle = match pane {
            Pane::Search => self.search.read(cx).focus_handle(cx),
            Pane::Sidebar => self.sidebar_focus.clone(),
            Pane::List => self.list_focus.clone(),
        };
        handle.focus(window, cx);
        cx.notify();
    }

    fn move_sidebar(&mut self, delta: isize, cx: &mut Context<Self>) {
        let all = SidebarItem::ALL;
        let cur = all
            .iter()
            .position(|i| *i == self.vm.sidebar())
            .unwrap_or(0) as isize;
        let next = (cur + delta).clamp(0, all.len() as isize - 1) as usize;
        self.select_sidebar(all[next], cx);
    }

    /// R-UI-08: a header click sorts by that column (again: the other way round).
    pub fn sort_by_column(&mut self, column: SortColumn, cx: &mut Context<Self>) {
        self.vm.sort_by_column(column);
        self.save_layout(cx);
        self.reveal_selection();
        cx.notify();
    }

    /// View ▸ Sort By: that column, in its natural direction.
    fn set_sort_column(&mut self, column: SortColumn, cx: &mut Context<Self>) {
        if self.vm.sort().column != column {
            self.sort_by_column(column, cx);
        }
    }

    fn copy_selection(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let text = self.vm.selection_text();
        if !text.is_empty() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        }
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.vm.select_all();
        cx.notify();
    }

    fn reveal_in_finder(&mut self, cx: &mut Context<Self>) {
        let mut bundles: Vec<std::path::PathBuf> = Vec::new();
        for p in self.vm.selection_app_paths() {
            let b = desktop::app_bundle(&p);
            if !bundles.contains(&b) {
                bundles.push(b);
            }
        }
        if !bundles.is_empty() {
            desktop::shell(cx).reveal(&bundles);
        }
    }

    /// R-UI-08: right-click. The row under the pointer joins the selection unless it's
    /// already in it, then a native menu acts on the whole selection.
    fn open_context_menu(&mut self, id: NodeId, window: &mut Window, cx: &mut Context<Self>) {
        if !self.vm.is_selected(id) {
            self.vm.select(Some(id));
        }
        self.list_focus.focus(window, cx);
        cx.notify();
        let entries = vec![
            MenuEntry::new("Copy", true),
            MenuEntry::new(
                "Reveal in Finder",
                !self.vm.selection_app_paths().is_empty(),
            ),
        ];
        let shell = desktop::shell(cx);
        // The menu runs its own event loop, so show it after this update has finished.
        cx.spawn_in(window, async move |this, cx| {
            let pick = shell.pop_up_menu(&entries);
            this.update_in(cx, |this, window, cx| match pick {
                Some(0) => this.copy_selection(&Copy, window, cx),
                Some(1) => this.reveal_in_finder(cx),
                _ => {}
            })
        })
        .detach();
    }

    /// R-UI-08: letters typed within a second of each other pick the row they begin.
    fn type_to_select(&mut self, ev: &gpui::KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if k.modifiers.control || k.modifiers.platform || k.modifiers.alt || k.modifiers.function {
            return;
        }
        let Some(ch) = k.key_char.as_deref().filter(|c| {
            c.chars().count() == 1 && c.chars().all(|c| !c.is_control() && !c.is_whitespace())
        }) else {
            return;
        };
        let now = std::time::Instant::now();
        if now.duration_since(self.typed.1) > Duration::from_secs(1) {
            self.typed.0.clear();
        }
        self.typed.0.push_str(ch);
        self.typed.1 = now;
        if self.vm.type_select(&self.typed.0) {
            self.reveal_selection();
            cx.notify();
        }
        cx.stop_propagation();
    }

    fn toggle_favourite(&mut self, _: &ToggleFavourite, _: &mut Window, cx: &mut Context<Self>) {
        if self.vm.toggle_favourite_selected().is_some() {
            if let Some(file) = &self.favourites_file
                && let Err(e) = file.save(self.vm.favourites())
            {
                log::error!("could not save favourites: {e}");
            }
            cx.notify();
        }
    }

    fn render_toolbar(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &t.palette;
        let chart = self.vm.chart().clone();
        let (cin, cout) = (p.chart_in, p.chart_out);
        let latest = chart.latest().unwrap_or_default();
        div()
            .id("toolbar")
            .debug_selector(|| "toolbar".into())
            .h(px(52.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(t.spacing.m))
            .pl(px(84.)) // room for the traffic-light buttons
            .pr(px(t.spacing.l))
            .border_b_1()
            .border_color(p.separator)
            .relative()
            .map(|d| {
                match self
                    .backdrops
                    .toolbar
                    .clone()
                    .filter(|_| t.translucent_materials)
                {
                    // R-UI-06: the title-bar material shows through.
                    Some(view) => d.child(div().absolute().inset_0().child(view)),
                    None => d.bg(p.window_background),
                }
            })
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_size(px(t.typography.headline))
                    .child("Network Monitor"),
            )
            .child(
                div()
                    .id("traffic-chart")
                    .role(Role::Image)
                    .aria_label("Traffic in the last five minutes. Click to show traffic history.")
                    .debug_selector(|| "traffic-chart".into())
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_history(cx)))
                    .w(px(240.))
                    .h(px(30.))
                    .rounded(px(t.radius.control))
                    .bg(p.content_background)
                    .border_1()
                    .border_color(p.separator)
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                let peak = chart.peak();
                                let n = chart.len().max(2) as f32;
                                for (series, color) in [(true, cin), (false, cout)] {
                                    let mut path = PathBuilder::stroke(px(1.5));
                                    for (i, pt) in chart.points().enumerate() {
                                        let v = if series {
                                            pt.in_per_sec
                                        } else {
                                            pt.out_per_sec
                                        };
                                        let x = bounds.origin.x
                                            + bounds.size.width * (i as f32 / (n - 1.));
                                        let y = bounds.origin.y
                                            + bounds.size.height * (1. - (v / peak) as f32 * 0.9)
                                            - px(1.);
                                        if i == 0 {
                                            path.move_to(point(x, y))
                                        } else {
                                            path.line_to(point(x, y))
                                        }
                                    }
                                    if chart.len() >= 2
                                        && let Ok(path) = path.build()
                                    {
                                        window.paint_path(path, color);
                                    }
                                }
                            },
                        )
                        .size_full(),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .text_size(px(t.typography.caption))
                    .child(
                        div()
                            .text_color(p.chart_in)
                            .child(format!("↓ {}", format_rate(latest.in_per_sec))),
                    )
                    .child(
                        div()
                            .text_color(p.chart_out)
                            .child(format!("↑ {}", format_rate(latest.out_per_sec))),
                    ),
            )
            .child(div().flex_1())
            .child(self.search.clone())
            .child(self.render_toolbar_buttons(t, cx))
    }

    /// History, map and inspector toggles; on macOS 26 they share a glass capsule.
    fn render_toolbar_buttons(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let capsule = self
            .backdrops
            .buttons
            .clone()
            .filter(|_| t.translucent_materials);
        div()
            .id("toolbar-buttons")
            .debug_selector(|| "toolbar-buttons".into())
            .relative()
            .h(px(30.))
            .px(px(2.))
            .flex()
            .items_center()
            .gap(px(2.))
            .when_some(capsule, |d, view| {
                d.child(div().absolute().inset_0().child(view))
            })
            .child(self.toolbar_button(
                "toggle-history",
                "Show or hide traffic history",
                crate::icons::symbols::HISTORY,
                "≋",
                self.history.is_some(),
                |this, cx| this.toggle_history(cx),
                t,
                cx,
            ))
            .child(self.toolbar_button(
                "toggle-map",
                "Show or hide the world map",
                crate::icons::symbols::MAP,
                "◫",
                self.show_map,
                |this, cx| this.toggle_map(cx),
                t,
                cx,
            ))
            .child(self.toolbar_button(
                "toggle-inspector",
                "Show or hide the inspector",
                crate::icons::symbols::INSPECTOR,
                "ⓘ",
                self.show_inspector,
                |this, cx| this.toggle_inspector(cx),
                t,
                cx,
            ))
    }

    /// A toolbar toggle drawn as an SF Symbol, in the accent colour while on.
    #[allow(clippy::too_many_arguments)]
    fn toolbar_button(
        &self,
        id: &'static str,
        label: &'static str,
        symbol: &'static str,
        glyph: &'static str,
        on: bool,
        toggle: fn(&mut Self, &mut Context<Self>),
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let p = &t.palette;
        let color = if on { p.accent } else { p.secondary_label };
        div()
            .id(id)
            .debug_selector(move || id.into())
            .role(Role::Button)
            .aria_label(label)
            .px(px(t.spacing.s))
            .h(px(26.))
            .flex()
            .items_center()
            .rounded(px(t.radius.control))
            .hover(|s| s.bg(p.separator))
            .on_click(cx.listener(move |this, _, _, cx| toggle(this, cx)))
            .child(symbol_or(symbol, glyph, 16., color, cx))
    }

    fn render_sidebar(&self, focused: bool, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &t.palette;
        let current = self.vm.sidebar();
        // R-UI-03 / R-UI-06: the system material shows through when there is one.
        let backdrop = self
            .backdrops
            .sidebar
            .clone()
            .filter(|_| t.translucent_materials);
        let bg = if backdrop.is_some() {
            gpui::transparent_black()
        } else {
            p.sidebar_background.into()
        };
        div()
            .id("sidebar")
            .role(Role::List)
            .aria_label("Sidebar")
            .debug_selector(|| "sidebar".into())
            .key_context("Sidebar")
            .track_focus(&self.sidebar_focus)
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.move_sidebar(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.move_sidebar(1, cx)))
            .relative()
            .w(px(200.))
            .flex_none()
            .h_full()
            .bg(bg)
            .when_some(backdrop, |d, view| {
                d.child(div().absolute().inset_0().child(view))
            })
            .border_r_1()
            .border_color(p.separator)
            .pt(px(t.spacing.s))
            .px(px(t.spacing.s))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .px(px(t.spacing.s))
                    .pb(px(t.spacing.xs))
                    .text_size(px(t.typography.caption))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(p.secondary_label)
                    .child("Network"),
            )
            .children(SidebarItem::ALL.into_iter().map(|item| {
                let selected = item == current;
                div()
                    .id(SharedString::from(item.label()))
                    .role(Role::ListItem)
                    .aria_label(item.label())
                    .h(px(t.row_height.sidebar))
                    .px(px(t.spacing.s))
                    .flex()
                    .items_center()
                    .gap(px(t.spacing.s))
                    .rounded(px(t.radius.control))
                    .when(selected, |d| d.bg(p.accent.with_alpha(0.22)))
                    .hover(|s| s.bg(p.separator))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_sidebar(item, cx)))
                    .child(div().w(px(16.)).flex().justify_center().child(symbol_or(
                        sidebar_symbol(item),
                        sidebar_glyph(item),
                        15.,
                        p.accent,
                        cx,
                    )))
                    .child(item.label())
            }))
            .when(focused, |d| d.child(focus_ring(t, "sidebar-focus-ring")))
    }

    fn render_list(&self, focused: bool, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = t.palette.clone();
        let count = self.vm.rows().len();
        let sort = self.vm.sort();
        let header_cell = |column: SortColumn, title: &'static str, selector: &'static str| {
            let arrow = match (sort.column == column, sort.ascending) {
                (false, _) => "",
                (true, true) => " ▲",
                (true, false) => " ▼",
            };
            div()
                .id(selector)
                .debug_selector(move || selector.into())
                .role(Role::Button)
                .aria_label(SharedString::from(format!("Sort by {title}")))
                .flex()
                .h_full()
                .items_center()
                .when(sort.column == column, |d| d.text_color(p.label))
                .on_click(cx.listener(move |this, _, _, cx| this.sort_by_column(column, cx)))
                .child(SharedString::from(format!("{title}{arrow}")))
        };
        let header = div()
            .h(px(t.row_height.table))
            .flex_none()
            .flex()
            .items_center()
            .px(px(t.spacing.s))
            .border_b_1()
            .border_color(p.separator)
            .text_size(px(t.typography.caption))
            .text_color(p.secondary_label)
            .child(div().flex_1().h_full().flex().child(header_cell(
                SortColumn::Name,
                "Name",
                "header-name",
            )))
            .child(
                div()
                    .w(px(BYTES_COLUMN))
                    .h_full()
                    .flex_none()
                    .flex()
                    .justify_end()
                    .child(header_cell(
                        SortColumn::DataIn,
                        "Data In",
                        "header-bytes-in",
                    )),
            )
            .child(
                div()
                    .w(px(BYTES_COLUMN))
                    .h_full()
                    .flex_none()
                    .flex()
                    .justify_end()
                    .child(header_cell(
                        SortColumn::DataOut,
                        "Data Out",
                        "header-bytes-out",
                    )),
            );
        let body = if count == 0 {
            self.render_empty(t, cx).into_any_element()
        } else {
            uniform_list(
                "connection-rows",
                count,
                cx.processor(
                    move |this: &mut Self, range: std::ops::Range<usize>, _window, cx| {
                        let t = theme(cx).clone();
                        let mut items = Vec::with_capacity(range.len());
                        for ix in range {
                            let row = this.vm.rows()[ix].clone();
                            let selected = this.vm.is_selected(row.id);
                            items.push(this.render_row(ix, &row, selected, &t, cx));
                        }
                        items
                    },
                ),
            )
            .track_scroll(&self.scroll)
            .flex_1()
            .into_any_element()
        };
        div()
            .id("connection-list")
            .role(Role::Tree)
            .aria_label("Connections")
            .debug_selector(|| "connection-list".into())
            .key_context("ConnectionList")
            .track_focus(&self.list_focus)
            .on_action(cx.listener(Self::select_previous))
            .on_action(cx.listener(Self::select_next))
            .on_action(
                cx.listener(|this, _: &ExpandRow, _, cx| this.set_selected_expanded(true, cx)),
            )
            .on_action(
                cx.listener(|this, _: &CollapseRow, _, cx| this.set_selected_expanded(false, cx)),
            )
            .on_action(cx.listener(Self::toggle_favourite))
            .on_action(cx.listener(Self::copy_selection))
            .on_action(cx.listener(Self::select_all))
            .on_key_down(cx.listener(Self::type_to_select))
            .flex_1()
            .min_w(px(320.))
            .h_full()
            .flex()
            .flex_col()
            .bg(p.content_background)
            .relative()
            .child(header)
            .child(body)
            .when(focused, |d| d.child(focus_ring(t, "list-focus-ring")))
    }

    fn render_row(
        &self,
        ix: usize,
        row: &Row,
        selected: bool,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let p = &t.palette;
        let id = row.id;
        let expandable = row.expandable;
        let fg = if selected { p.selected_text } else { p.label };
        let fg2 = if selected {
            p.selected_text.with_alpha(0.85)
        } else {
            p.secondary_label
        };
        let disclosure = match (expandable, row.expanded) {
            (true, true) => "▾",
            (true, false) => "▸",
            _ => "",
        };
        let label_weight = if matches!(row.kind, RowKind::Group(_)) && row.depth == 0 {
            gpui::FontWeight::MEDIUM
        } else {
            gpui::FontWeight::NORMAL
        };
        div()
            .id(("row", id.0))
            .role(if expandable {
                Role::TreeItem
            } else {
                Role::Row
            })
            .aria_label(SharedString::from(row.label.clone()))
            .debug_selector(move || format!("row-{ix}"))
            .w_full()
            .h(px(t.row_height.table))
            .flex()
            .items_center()
            .pr(px(t.spacing.s))
            .pl(px(t.spacing.s + 16. * row.depth as f32))
            .text_color(fg)
            .when(ix % 2 == 1 && !selected, |d| d.bg(p.alternate_row))
            .when(selected, |d| d.bg(p.selected_content_background))
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(move |this, _, window, cx| this.open_context_menu(id, window, cx)),
            )
            .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, window, cx| {
                // R-UI-08: ⌘-click adds or removes, ⇧-click selects a range.
                let m = ev.modifiers();
                if m.platform {
                    this.vm.toggle_in_selection(id);
                } else if m.shift {
                    this.vm.extend_selection_to(id);
                } else {
                    this.vm.select(Some(id));
                }
                if ev.click_count() == 2 && expandable {
                    this.vm.toggle_expanded(id);
                }
                this.list_focus.focus(window, cx);
                cx.notify();
            }))
            .child(
                div()
                    .id(("disclosure", id.0))
                    .role(Role::Button)
                    .aria_label(if row.expanded { "Collapse" } else { "Expand" })
                    .w(px(14.))
                    .text_color(fg2)
                    .when(expandable, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            this.vm.toggle_expanded(id);
                            cx.stop_propagation();
                            cx.notify();
                        }))
                    })
                    .child(disclosure),
            )
            .child(
                div()
                    .w(px(14.))
                    .text_color(if selected { fg } else { p.ask })
                    .child(if row.favourite { "★" } else { "" }),
            )
            .when_some(
                row.app_path
                    .as_deref()
                    .and_then(|path| crate::icons::app_icon(path, 16., cx)),
                |d, icon| d.child(gpui::img(icon).size(px(16.)).flex_none().mr(px(6.))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_baseline()
                    .gap(px(t.spacing.s))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(
                        div()
                            .flex_none()
                            .font_weight(label_weight)
                            .child(SharedString::from(row.label.clone())),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(px(t.typography.caption))
                            .text_color(fg2)
                            .child(SharedString::from(row.detail.clone())),
                    ),
            )
            .child(
                div()
                    .debug_selector(move || format!("row-{ix}-bytes-in"))
                    .w(px(BYTES_COLUMN))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .text_color(fg2)
                    .child(format_bytes(row.traffic.bytes_in)),
            )
            .child(
                div()
                    .w(px(BYTES_COLUMN))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .text_color(fg2)
                    .child(format_bytes(row.traffic.bytes_out)),
            )
            .into_any_element()
    }

    fn render_empty(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &t.palette;
        let e =
            crate::empty::connections(self.vm.sidebar(), self.vm.query(), self.status.as_deref());
        div()
            .id("empty-state")
            .debug_selector(|| "empty-state".into())
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(t.spacing.s))
            .p(px(t.spacing.xl))
            .child(
                div()
                    .text_size(px(t.typography.title))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(p.secondary_label)
                    .child(e.title),
            )
            .child(
                div()
                    .max_w(px(420.))
                    .text_center()
                    .text_color(p.secondary_label)
                    .child(e.body),
            )
            .when_some(e.action, |d, action| {
                d.child(
                    div()
                        .id("empty-action")
                        .debug_selector(|| "empty-action".into())
                        .role(Role::Button)
                        .aria_label(action.label())
                        .mt(px(t.spacing.s))
                        .px(px(t.spacing.m))
                        .py(px(t.spacing.xs))
                        .rounded(px(t.radius.control))
                        .border_1()
                        .border_color(p.separator)
                        .bg(p.content_background)
                        .hover(|s| s.bg(p.separator))
                        .on_click(cx.listener(move |this, _, _, cx| match action {
                            crate::empty::EmptyAction::ClearSearch => this.set_search_text("", cx),
                            crate::empty::EmptyAction::ShowAllConnections => {
                                this.select_sidebar(SidebarItem::All, cx)
                            }
                        }))
                        .child(action.label()),
                )
            })
    }

    /// R-RUI-05: the rules that match the selected connection; a click opens one in the
    /// Rules window.
    fn render_matching_rules(&self, t: &Theme, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let model = crate::rules::RulesModel::try_get(cx)?;
        let conn = self.vm.selected_connection()?;
        let flow = crate::rules::matching::flow_for(conn);
        let found = crate::rules::matching::matching_rules(
            model.read(cx).library(),
            &flow,
            crate::rules::now(),
        );
        let p = &t.palette;
        let mut list = div()
            .debug_selector(|| "inspector-rules".into())
            .flex()
            .flex_col()
            .gap(px(2.))
            .pb(px(t.spacing.m))
            .child(
                div()
                    .text_size(px(t.typography.caption))
                    .text_color(p.secondary_label)
                    .child("Rules"),
            );
        if found.is_empty() {
            list = list.child(
                div()
                    .text_color(p.tertiary_label)
                    .child("No rule matches this connection."),
            );
        }
        for (i, m) in found.into_iter().enumerate() {
            let id = m.id;
            let (verb, colour) = match m.action {
                springtail_rules::model::Action::Allow => ("Allow", p.allow),
                springtail_rules::model::Action::Deny => ("Deny", p.deny),
            };
            let state = if m.decides {
                "Decides"
            } else if !m.active {
                "Off"
            } else {
                ""
            };
            list = list.child(
                div()
                    .id(("inspector-rule", id.0))
                    .role(Role::Button)
                    .aria_label(SharedString::from(format!(
                        "{verb} {}. Open in Rules",
                        m.summary
                    )))
                    .debug_selector(move || format!("inspector-rule-{i}"))
                    .flex()
                    .items_center()
                    .gap(px(t.spacing.s))
                    .px(px(t.spacing.xs))
                    .py(px(2.))
                    .rounded(px(t.radius.control))
                    .hover(|d| d.bg(p.separator))
                    .when(!m.active, |d| d.opacity(0.55))
                    .on_click(cx.listener(move |_, _, _, cx| crate::rules::reveal_rule(id, cx)))
                    .child(div().w(px(36.)).flex_none().text_color(colour).child(verb))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(SharedString::from(m.summary)),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(t.typography.caption))
                            .text_color(p.secondary_label)
                            .child(state),
                    ),
            );
        }
        Some(list.into_any_element())
    }

    fn render_inspector(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let rules = self.render_matching_rules(t, cx);
        let p = &t.palette;
        let content = match self.vm.inspector() {
            Some(insp) => div()
                .flex()
                .flex_col()
                .gap(px(t.spacing.xs))
                .child(
                    div()
                        .text_size(px(t.typography.title))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(insp.title),
                )
                .child(
                    div()
                        .pb(px(t.spacing.s))
                        .text_color(p.secondary_label)
                        .child(insp.subtitle),
                )
                .when_some(rules, |d, r| d.child(r))
                .children(insp.fields.into_iter().map(|(label, value)| {
                    div()
                        .flex()
                        .flex_col()
                        .pb(px(t.spacing.xs))
                        .child(
                            div()
                                .text_size(px(t.typography.caption))
                                .text_color(p.secondary_label)
                                .child(label),
                        )
                        .child(div().child(value))
                }))
                .when_some(insp.footnote, |d, note| {
                    d.child(
                        div()
                            .pt(px(t.spacing.s))
                            .text_size(px(t.typography.caption))
                            .text_color(p.tertiary_label)
                            .child(note),
                    )
                })
                .into_any_element(),
            None => div()
                .pt(px(t.spacing.xl))
                .text_color(p.secondary_label)
                .child(crate::empty::inspector().body)
                .into_any_element(),
        };
        div()
            .id("inspector")
            .role(Role::Group)
            .aria_label("Inspector")
            .debug_selector(|| "inspector".into())
            .w(px(290.))
            .flex_none()
            .h_full()
            .overflow_y_scroll()
            .border_l_1()
            .border_color(p.separator)
            .bg(p.window_background)
            .p(px(t.spacing.l))
            .child(content)
    }
}

/// R-UI-05: an SF Symbol `points` tall in `color`, or `glyph` as text where macOS can't
/// draw one (off the main thread, or not macOS).
fn symbol_or(
    name: &str,
    glyph: &'static str,
    points: f32,
    color: impl Into<gpui::Hsla>,
    cx: &mut App,
) -> gpui::AnyElement {
    let color: gpui::Hsla = color.into();
    match crate::icons::symbol(name, points, color, cx) {
        Some(image) => gpui::img(image)
            .size(px(points))
            .flex_none()
            .into_any_element(),
        None => div().text_color(color).child(glyph).into_any_element(),
    }
}

fn sidebar_symbol(item: SidebarItem) -> &'static str {
    use crate::icons::symbols;
    match item {
        SidebarItem::All => symbols::ALL_CONNECTIONS,
        SidebarItem::Apps => symbols::APPS,
        SidebarItem::Domains => symbols::DOMAINS,
        SidebarItem::Countries => symbols::COUNTRIES,
        SidebarItem::Favourites => symbols::FAVOURITES,
    }
}

fn sidebar_glyph(item: SidebarItem) -> &'static str {
    match item {
        SidebarItem::All => "◎",
        SidebarItem::Apps => "▣",
        SidebarItem::Domains => "◍",
        SidebarItem::Countries => "⚑",
        SidebarItem::Favourites => "★",
    }
}

impl Focusable for MonitorWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.list_focus.clone()
    }
}

impl Render for MonitorWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focused_pane(window, cx);
        if !self.backdrops.made {
            self.backdrops = Backdrops::make(window, cx);
        }
        let t = theme(cx).clone();
        let p = t.palette.clone();
        div()
            .id("monitor-window")
            .key_context("Monitor")
            .on_action(cx.listener(|this, _: &ToggleInspector, _, cx| this.toggle_inspector(cx)))
            .on_action(cx.listener(|this, _: &ToggleHistory, _, cx| this.toggle_history(cx)))
            .on_action(cx.listener(|this, _: &ToggleMap, _, cx| this.toggle_map(cx)))
            .on_action(cx.listener(|this, _: &ToggleSidebar, window, cx| {
                // Focus can't stay in a sidebar that's gone.
                if this.focused_pane(window, cx) == Some(Pane::Sidebar) {
                    this.focus_pane(Pane::List, window, cx);
                }
                this.toggle_sidebar(cx)
            }))
            .on_action(
                cx.listener(|this, _: &FocusNextPane, window, cx| {
                    this.cycle_pane(true, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &FocusPreviousPane, window, cx| {
                this.cycle_pane(false, window, cx)
            }))
            .on_action(cx.listener(|this, _: &RevealInFinder, _, cx| this.reveal_in_finder(cx)))
            .on_action(
                cx.listener(|this, _: &SortByName, _, cx| {
                    this.set_sort_column(SortColumn::Name, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &SortByDataIn, _, cx| {
                this.set_sort_column(SortColumn::DataIn, cx)
            }))
            .on_action(cx.listener(|this, _: &SortByDataOut, _, cx| {
                this.set_sort_column(SortColumn::DataOut, cx)
            }))
            .on_action(cx.listener(|this, _: &Find, window, cx| {
                let focus = this.search.read(cx).focus_handle(cx);
                focus.focus(window, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .font_family(SYSTEM_FONT)
            .text_size(px(t.typography.body))
            .text_color(p.label)
            .bg(p.window_background)
            .child(self.render_toolbar(&t, cx))
            .when_some(self.history.clone(), |d, h| d.child(h))
            .when(self.show_map, |d| {
                d.child(crate::monitor::map_view::render_map(self.map_model(), &t))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(self.show_sidebar, |d| {
                        d.child(self.render_sidebar(focused == Some(Pane::Sidebar), &t, cx))
                    })
                    .child(self.render_list(focused == Some(Pane::List), &t, cx))
                    .when(self.show_inspector, |d| {
                        d.child(self.render_inspector(&t, cx))
                    }),
            )
    }
}

/// R-UI-09: the keyboard-focus ring drawn inside a focused pane, in the accent colour.
fn focus_ring(t: &Theme, selector: &'static str) -> impl IntoElement {
    div()
        .debug_selector(move || selector.into())
        .absolute()
        .inset_0()
        .border_2()
        .rounded(px(2.))
        .border_color(t.palette.accent.with_alpha(0.55))
}

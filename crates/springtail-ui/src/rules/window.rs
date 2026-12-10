//! The Rules window (R-RUI-01): groups in the sidebar, the rules table, and an editor for
//! the selected rule. Every change goes through [`RulesViewModel`], which saves it at
//! once (R-RUI-02) and can undo it (R-RUI-04).

use super::RulesModel;
use super::view_model::{
    QuickFilter, RuleRow, RulesViewModel, Scope, parse_ports_input, parse_process_input,
    parse_remote_input, port_text, process_text, remote_text,
};
use crate::menus::{Delete, DuplicateRule, Find, NewRule, Redo, Undo};
use crate::monitor::search_field::{SearchEvent, SearchField};
use crate::theme::{Theme, theme};
use crate::widgets::text_field::{TextField, TextFieldEvent};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, IntoElement, KeyBinding,
    ParentElement, Render, Role, SharedString, Styled, Subscription, Window, actions, div,
    prelude::*, px, uniform_list,
};
use springtail_rules::library::{GroupId, Refresh};
use springtail_rules::model::{
    Action, Direction, Lifetime, Mode, Ports, Process, Protocol, Remote, Rule, RuleId,
};
use std::collections::HashMap;

actions!(rules, [SelectPreviousRule, SelectNextRule]);

/// Keys that only work in the Rules window's table.
pub fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("backspace", Delete, Some("RulesTable")),
        KeyBinding::new("up", SelectPreviousRule, Some("RulesTable")),
        KeyBinding::new("down", SelectNextRule, Some("RulesTable")),
    ]
}

/// Name fields for the active profile (sidebar) and the group in view (group panel).
const OTHER_FIELDS: [(&str, &str, &str); 4] = [
    ("profile-name", "Profile name", "Profile name"),
    ("group-name", "Group name", "Group name"),
    (
        "subscribe-url",
        "Address of a rule list to subscribe to",
        "https://…/rules.lsrules",
    ),
    (
        "blocklist-url",
        "Address of a blocklist to add",
        "https://example.com/list.txt",
    ),
];

/// The editor's text fields, by name.
const FIELDS: [(&str, &str, &str); 4] = [
    ("process", "Process", "Any process"),
    ("remote", "Remote host or address", "Anywhere"),
    ("ports", "Port", "Any port"),
    ("note", "Note", "No note"),
];

pub struct RulesWindow {
    model: Entity<RulesViewModel>,
    search: Entity<SearchField>,
    table_focus: FocusHandle,
    fields: HashMap<&'static str, Entity<TextField>>,
    /// Why a field's text was rejected, until it's fixed.
    errors: HashMap<&'static str, String>,
    /// The rule whose values the fields show.
    shown: Option<RuleId>,
    /// The sidebar's subscribe field is open.
    adding_subscription: bool,
    _subs: Vec<Subscription>,
}

impl RulesWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let model = RulesModel::get(cx);
        let search = cx.new(|cx| {
            SearchField::new(cx)
                .with_placeholder("Search rules")
                .with_label("Search rules")
        });
        let mut subs = vec![
            cx.observe(&model, |this, _, cx| {
                this.sync_fields(cx);
                cx.notify();
            }),
            cx.subscribe(&search, |this, _, ev: &SearchEvent, cx| {
                let SearchEvent::Changed(q) = ev;
                this.model.update(cx, |vm, cx| {
                    vm.set_query(q);
                    cx.notify();
                });
            }),
        ];
        let mut fields = HashMap::new();
        for (name, label, placeholder) in FIELDS.into_iter().chain(OTHER_FIELDS) {
            let f = cx
                .new(|cx| TextField::new(&format!("rule-{name}"), label, placeholder, window, cx));
            subs.push(cx.subscribe(&f, move |this, _, ev: &TextFieldEvent, cx| {
                let TextFieldEvent::Submitted(text) = ev;
                this.field_submitted(name, text, cx);
            }));
            fields.insert(name, f);
        }
        let mut this = Self {
            model,
            search,
            table_focus: cx.focus_handle(),
            fields,
            errors: HashMap::new(),
            adding_subscription: false,
            shown: None,
            _subs: subs,
        };
        this.sync_fields(cx);
        this
    }

    /// One of the text fields: the rule editor's "process", "remote", "ports" or "note",
    /// or "profile-name" or "group-name".
    pub fn field(&self, name: &str) -> Entity<TextField> {
        self.fields[name].clone()
    }

    fn edit<R>(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut RulesViewModel) -> R) -> R {
        self.model.update(cx, |vm, cx| {
            vm.set_now(super::now());
            let r = f(vm);
            cx.notify();
            r
        })
    }

    fn selected_rule(&self, cx: &App) -> Option<Rule> {
        let vm = self.model.read(cx);
        vm.selected().and_then(|id| vm.library().rule(id).cloned())
    }

    /// Puts the selected rule's values in the fields. Fields holding rejected text keep
    /// it while the same rule stays selected.
    fn sync_fields(&mut self, cx: &mut Context<Self>) {
        let (profile, group) = {
            let vm = self.model.read(cx);
            let lib = vm.library();
            let group = match vm.scope() {
                Scope::Group(g) => lib.group(g).map(|g| g.name.clone()),
                Scope::All | Scope::Blocklists => None,
            };
            (lib.active_profile().name.clone(), group.unwrap_or_default())
        };
        for (name, text) in [("profile-name", profile), ("group-name", group)] {
            self.fields[name].update(cx, |f, cx| {
                if f.text() != text {
                    f.set_text(&text, cx);
                }
            });
        }
        let rule = self.selected_rule(cx);
        let id = rule.as_ref().map(|r| r.id);
        if id != self.shown {
            self.errors.clear();
            self.shown = id;
        }
        for (name, _, _) in FIELDS {
            if self.errors.contains_key(name) {
                continue;
            }
            let text = match &rule {
                None => String::new(),
                Some(r) => match name {
                    "process" => process_text(&r.process),
                    "remote" => remote_text(&r.remote),
                    "ports" => port_text(r.ports),
                    _ => r.note.clone().unwrap_or_default(),
                },
            };
            self.fields[name].update(cx, |f, cx| {
                f.set_invalid(false, cx);
                if f.text() != text {
                    f.set_text(&text, cx);
                }
            });
        }
    }

    fn field_submitted(&mut self, name: &'static str, text: &str, cx: &mut Context<Self>) {
        let t = text.trim();
        match name {
            "profile-name" if !t.is_empty() => {
                self.edit(cx, |vm| {
                    let id = vm.library().active_profile().id;
                    vm.rename_profile(id, t);
                });
                return;
            }
            "group-name" if !t.is_empty() => {
                self.edit(cx, |vm| {
                    if let Scope::Group(g) = vm.scope() {
                        vm.rename_group(g, t);
                    }
                });
                return;
            }
            "subscribe-url" => {
                if t.is_empty() {
                    self.adding_subscription = false;
                    self.errors.remove(name);
                    cx.notify();
                    return;
                }
                match self.edit(cx, |vm| vm.subscribe(t)) {
                    Ok(_) => {
                        self.adding_subscription = false;
                        self.errors.remove(name);
                        self.fields[name].update(cx, |f, cx| f.set_text("", cx));
                        super::refresh::run_due(cx);
                    }
                    Err(msg) => {
                        self.errors.insert(name, msg);
                    }
                }
                cx.notify();
                return;
            }
            "blocklist-url" => {
                if t.is_empty() {
                    self.errors.remove(name);
                    cx.notify();
                    return;
                }
                match self.edit(cx, |vm| vm.add_blocklist_url(t)) {
                    Ok(_) => {
                        self.errors.remove(name);
                        self.fields[name].update(cx, |f, cx| f.set_text("", cx));
                        super::refresh::run_due(cx);
                    }
                    Err(msg) => {
                        self.errors.insert(name, msg);
                    }
                }
                cx.notify();
                return;
            }
            "profile-name" | "group-name" => {
                // An empty name: put the old one back.
                self.sync_fields(cx);
                return;
            }
            _ => {}
        }
        let Some(mut rule) = self.selected_rule(cx) else {
            return;
        };
        let parsed = match name {
            "process" => parse_process_input(text).map(|p| rule.process = p),
            "remote" => parse_remote_input(text).map(|r| rule.remote = r),
            "ports" => parse_ports_input(text).map(|p| rule.ports = p),
            _ => {
                let t = text.trim();
                rule.note = (!t.is_empty()).then(|| t.to_owned());
                Ok(())
            }
        };
        match parsed {
            Err(msg) => {
                self.errors.insert(name, msg);
                self.fields[name].update(cx, |f, cx| f.set_invalid(true, cx));
                cx.notify();
            }
            Ok(()) => {
                self.errors.remove(name);
                self.update_rule(rule, cx);
                // The model may not change (same value), so sync here too.
                self.sync_fields(cx);
                cx.notify();
            }
        }
    }

    fn update_rule(&mut self, rule: Rule, cx: &mut Context<Self>) {
        if let Err(e) = self.edit(cx, |vm| vm.update(rule)) {
            log::warn!("can't edit rule: {e}");
        }
    }

    fn change_selected(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Rule)) {
        if let Some(mut rule) = self.selected_rule(cx) {
            f(&mut rule);
            self.update_rule(rule, cx);
        }
    }

    /// The group a new rule goes in: the one in view if it's local, else the first local.
    fn target_group(&self, cx: &App) -> Option<GroupId> {
        let vm = self.model.read(cx);
        let lib = vm.library();
        if let Scope::Group(g) = vm.scope()
            && lib.group(g).is_some_and(|g| g.is_local())
        {
            return Some(g);
        }
        lib.groups().iter().find(|g| g.is_local()).map(|g| g.id)
    }

    fn new_rule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(group) = self.target_group(cx) else {
            return;
        };
        let rule = Rule {
            id: RuleId(0),
            action: Action::Allow,
            process: Process::Any,
            direction: Direction::Out,
            remote: Remote::Any,
            ports: Ports::Any,
            protocol: Protocol::Any,
            // Off until the user has said what it's for, so it changes nothing yet.
            enabled: false,
            lifetime: Lifetime::Forever,
            note: None,
        };
        if self.edit(cx, |vm| vm.create(group, rule)).is_ok() {
            self.sync_fields(cx);
            let f = self.fields["remote"].read(cx).focus_handle(cx);
            f.focus(window, cx);
        }
    }

    fn duplicate(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.model.read(cx).selected() else {
            return;
        };
        if let Err(e) = self.edit(cx, |vm| vm.duplicate(id)) {
            log::warn!("can't duplicate: {e}");
        }
    }

    fn delete(&mut self, cx: &mut Context<Self>) {
        let rows = self.model.read(cx).rows();
        let Some(id) = self.model.read(cx).selected() else {
            return;
        };
        // Select the next row (or the one before) so the keyboard can keep going.
        let ix = rows.iter().position(|r| r.id == id);
        let next = ix.and_then(|i| {
            rows.get(i + 1)
                .or_else(|| i.checked_sub(1).and_then(|j| rows.get(j)))
        });
        let next = next.map(|r| r.id);
        if let Err(e) = self.edit(cx, |vm| {
            vm.delete(id)?;
            vm.select(next);
            Ok::<_, springtail_rules::library::LibraryError>(())
        }) {
            log::warn!("can't delete: {e}");
        }
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let rows = self.model.read(cx).rows();
        if rows.is_empty() {
            return;
        }
        let cur = self
            .model
            .read(cx)
            .selected()
            .and_then(|id| rows.iter().position(|r| r.id == id));
        let ix = match cur {
            None => 0,
            Some(i) => (i as isize + delta).clamp(0, rows.len() as isize - 1) as usize,
        };
        let id = rows[ix].id;
        self.model.update(cx, |vm, cx| {
            vm.select(Some(id));
            cx.notify();
        });
    }

    // ---- rendering ----

    fn render_sidebar(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &t.palette;
        let vm = self.model.read(cx);
        let scope = vm.scope();
        let lib = vm.library();
        let total = lib.rules().count();
        let blocklists_on = lib.blocklists().iter().filter(|b| b.enabled).count();
        let item = |g: &springtail_rules::library::RuleGroup| {
            (g.id, g.name.clone(), g.rules.len(), lib.group_enabled(g.id))
        };
        let groups: Vec<_> = lib
            .groups()
            .iter()
            .filter(|g| g.is_local())
            .map(item)
            .collect();
        let subs: Vec<_> = lib
            .groups()
            .iter()
            .filter(|g| !g.is_local())
            .map(item)
            .collect();
        let adding = self.adding_subscription;
        let mut col = div()
            .id("rules-sidebar")
            .debug_selector(|| "rules-sidebar".into())
            .w(px(210.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(t.spacing.s))
            .py(px(t.spacing.s))
            .bg(p.sidebar_background)
            .border_r_1()
            .border_color(p.separator)
            .overflow_y_scroll()
            .child(section_header("Library", t))
            .child(self.sidebar_item(
                "rules-scope-all",
                "All Rules",
                total,
                Scope::All,
                scope,
                None,
                t,
                cx,
            ))
            .child(self.sidebar_item(
                "rules-scope-blocklists",
                "Blocklists",
                blocklists_on,
                Scope::Blocklists,
                scope,
                None,
                t,
                cx,
            ))
            .child(header_with_add(
                "Groups",
                "rules-add-group",
                "New Group",
                t,
                cx.listener(|this, _, _, cx| {
                    this.edit(cx, |vm| {
                        vm.add_group("New Group");
                    });
                }),
            ));
        for (id, name, count, on) in groups {
            col = col.child(self.sidebar_item(
                &format!("rules-group-{}", id.0),
                &name,
                count,
                Scope::Group(id),
                scope,
                Some((id, on)),
                t,
                cx,
            ));
        }
        // R-GRP-02: subscriptions, with + to subscribe by URL.
        col = col.child(header_with_add(
            "Subscriptions",
            "rules-add-subscription",
            "Subscribe to a Rule List",
            t,
            cx.listener(|this, _, window, cx| {
                this.adding_subscription = true;
                let f = this.fields["subscribe-url"].read(cx).focus_handle(cx);
                f.focus(window, cx);
                cx.notify();
            }),
        ));
        if adding {
            col = col.child(
                div()
                    .px(px(t.spacing.xs))
                    .pb(px(t.spacing.xs))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(self.fields["subscribe-url"].clone())
                    .when_some(self.errors.get("subscribe-url"), |d, msg| {
                        d.child(error_text("subscribe-url-error", msg, t))
                    }),
            );
        }
        for (id, name, count, on) in subs {
            col = col.child(self.sidebar_item(
                &format!("rules-group-{}", id.0),
                &name,
                count,
                Scope::Group(id),
                scope,
                Some((id, on)),
                t,
                cx,
            ));
        }
        col.child(self.render_profiles(t, cx))
    }

    /// R-PRF-01: the profiles, the active one's mode and name.
    fn render_profiles(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &t.palette;
        let lib = self.model.read(cx).library();
        let active = lib.active_profile().id;
        let mode = lib.active_profile().mode;
        let profiles: Vec<_> = lib
            .profiles()
            .iter()
            .map(|p| (p.id, p.name.clone()))
            .collect();
        let mut col = div().flex().flex_col().gap(px(2.)).child(header_with_add(
            "Profiles",
            "rules-add-profile",
            "New Profile",
            t,
            cx.listener(|this, _, _, cx| {
                this.edit(cx, |vm| {
                    vm.add_profile("New Profile");
                });
            }),
        ));
        for (id, name) in profiles {
            let on = id == active;
            let sel: SharedString = format!("rules-profile-{}", id.0).into();
            col = col.child(
                div()
                    .id(sel.clone())
                    .role(Role::RadioButton)
                    .aria_label(SharedString::from(format!("Profile {name}")))
                    .debug_selector(move || sel.to_string())
                    .h(px(t.row_height.sidebar))
                    .px(px(t.spacing.s))
                    .flex()
                    .items_center()
                    .gap(px(t.spacing.s))
                    .rounded(px(t.radius.control))
                    .text_size(px(t.typography.body))
                    .hover(|d| d.bg(p.separator))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit(cx, |vm| vm.activate_profile(id));
                    }))
                    .child(
                        div()
                            .w(px(14.))
                            .flex_none()
                            .text_color(p.accent)
                            .child(if on { "●" } else { "" }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .when(on, |d| d.font_weight(gpui::FontWeight::MEDIUM))
                            .child(SharedString::from(name)),
                    ),
            );
        }
        col.child(
            div()
                .pt(px(t.spacing.s))
                .px(px(t.spacing.xs))
                .flex()
                .flex_col()
                .gap(px(t.spacing.s))
                .child(self.fields["profile-name"].clone())
                .child(form_row("When no rule matches", t).child(segmented(
                    "rules-mode",
                    &[
                        ("alert", "Ask", mode == Mode::Alert),
                        ("silent-allow", "Allow", mode == Mode::SilentAllow),
                        ("silent-deny", "Deny", mode == Mode::SilentDeny),
                    ],
                    t,
                    cx,
                    |this, key, cx| {
                        let m = match key {
                            "silent-allow" => Mode::SilentAllow,
                            "silent-deny" => Mode::SilentDeny,
                            _ => Mode::Alert,
                        };
                        this.edit(cx, |vm| vm.set_mode(m));
                    },
                ))),
        )
    }

    /// R-GRP-02/03: a subscription in view, when no rule is selected: where it comes
    /// from, when it last updated or why it failed, how often it refreshes.
    fn render_subscription_panel(
        &self,
        id: GroupId,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let s = self.model.read(cx).subscription_status(id)?;
        let p = &t.palette;
        let status = match (&s.updated, s.rules) {
            (Some(u), 1) => format!("1 rule · updated {u}"),
            (Some(u), n) => format!("{n} rules · updated {u}"),
            (None, _) if s.error.is_none() && super::refresh::available(cx) => {
                "Downloading…".to_owned()
            }
            (None, _) if s.error.is_none() => "Downloads are off in this run".to_owned(),
            (None, _) => "Not downloaded yet".to_owned(),
        };
        let target = springtail_rules::sync::Target::Group(id);
        let refresh = s.refresh;
        Some(
            div()
                .debug_selector(|| "subscription-panel".into())
                .flex()
                .flex_col()
                .gap(px(t.spacing.m))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child("Subscription"),
                )
                .child(
                    div()
                        .text_color(p.secondary_label)
                        .child("Its rules come from the list below and can't be edited here."),
                )
                .child(labelled("Address", s.url.clone(), t))
                .child(form_row("Status", t).child(SharedString::from(status)))
                .when_some(s.error.clone(), |d, e| {
                    d.child(error_text("subscription-error", &e, t))
                })
                .child(form_row("Check for updates", t).child(segmented(
                    "subscription-refresh",
                    &refresh_options(refresh),
                    t,
                    cx,
                    move |this, key, cx| {
                        let r = refresh_from(key);
                        this.edit(cx, |vm| vm.set_subscription_refresh(id, r));
                    },
                )))
                .child(
                    div()
                        .flex()
                        .gap(px(t.spacing.s))
                        .child(button(
                            "subscription-refresh-now",
                            "Refresh Now",
                            false,
                            t,
                            cx.listener(move |this, _, _, cx| {
                                this.edit(cx, |vm| vm.refresh_now(target));
                                super::refresh::run_due(cx);
                            }),
                        ))
                        .child(button(
                            "subscription-delete",
                            "Unsubscribe",
                            true,
                            t,
                            cx.listener(move |this, _, window, cx| {
                                this.edit(cx, |vm| vm.delete_group(id));
                                this.table_focus.focus(window, cx);
                            }),
                        )),
                )
                .into_any_element(),
        )
    }

    /// R-BLK-01..04: the catalogue and the user's own lists, with their status.
    fn render_blocklists(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &t.palette;
        let rows = self.model.read(cx).blocklist_rows();
        let downloads = super::refresh::available(cx);
        let mut list = div().flex().flex_col();
        for (i, row) in rows.into_iter().enumerate() {
            list = list.child(self.render_blocklist_row(i, row, downloads, t, cx));
        }
        div()
            .id("blocklists-view")
            .debug_selector(|| "blocklists-view".into())
            .text_size(px(t.typography.body))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(p.content_background)
            .child(
                div()
                    .flex_none()
                    .p(px(t.spacing.l))
                    .flex()
                    .flex_col()
                    .gap(px(t.spacing.xs))
                    .border_b_1()
                    .border_color(p.separator)
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(px(t.typography.headline))
                            .child("Blocklists"),
                    )
                    .child(div().text_color(p.secondary_label).child(
                        "Lists of known ad, tracking, malware and fraud servers. Springtail \
                         downloads the ones you switch on and keeps them up to date. They \
                         block connections once the network filter is installed.",
                    )),
            )
            .child(
                div()
                    .id("blocklist-rows")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(list),
            )
            .child(
                div()
                    .flex_none()
                    .p(px(t.spacing.m))
                    .flex()
                    .flex_col()
                    .gap(px(t.spacing.xs))
                    .border_t_1()
                    .border_color(p.separator)
                    .child(
                        div()
                            .text_size(px(t.typography.caption))
                            .text_color(p.secondary_label)
                            .child("Add your own list: an https address, or a file on this Mac"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(t.spacing.s))
                            .child(div().flex_1().child(self.fields["blocklist-url"].clone()))
                            .child(button(
                                "blocklist-add-file",
                                "Choose File…",
                                false,
                                t,
                                cx.listener(|this, _, _, cx| this.choose_blocklist_file(cx)),
                            )),
                    )
                    .when_some(self.errors.get("blocklist-url"), |d, msg| {
                        d.child(error_text("blocklist-url-error", msg, t))
                    }),
            )
    }

    fn render_blocklist_row(
        &self,
        ix: usize,
        row: super::view_model::BlocklistRow,
        downloads: bool,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = &t.palette;
        let key: SharedString = row.key.clone().into();
        let on = row.enabled;
        let status = if on && row.entries_pending() && !downloads {
            "Downloads are off in this run".to_owned()
        } else {
            row.status.clone()
        };
        let k = key.clone();
        let mut main = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(SharedString::from(row.name.clone())),
            )
            .child(
                div()
                    .text_size(px(t.typography.caption))
                    .text_color(p.secondary_label)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(SharedString::from(row.detail.clone())),
            )
            .child(
                div()
                    .text_size(px(t.typography.caption))
                    .text_color(p.secondary_label)
                    .child(SharedString::from(status)),
            );
        if let Some(e) = &row.error {
            main = main.child(error_text(&format!("blocklist-{key}-error"), e, t));
        }
        let mut controls = div().flex().flex_none().items_center().gap(px(t.spacing.s));
        if let (true, Some(refresh)) = (on, row.refresh) {
            let k2 = k.clone();
            controls = controls.child(div().w(px(190.)).child(segmented(
                format!("blocklist-{key}-refresh"),
                &refresh_options(refresh),
                t,
                cx,
                move |this, choice, cx| {
                    let r = refresh_from(choice);
                    this.edit(cx, |vm| vm.set_blocklist_refresh_by_key(&k2, r));
                },
            )));
        }
        if on && let Some(id) = row.id {
            let target = springtail_rules::sync::Target::Blocklist(id);
            controls = controls.child(button(
                &format!("blocklist-{key}-refresh-now"),
                "Refresh",
                false,
                t,
                cx.listener(move |this, _, _, cx| {
                    this.edit(cx, |vm| vm.refresh_now(target));
                    super::refresh::run_due(cx);
                }),
            ));
        }
        if row.removable {
            let k3 = k.clone();
            controls = controls.child(button(
                &format!("blocklist-{key}-remove"),
                "Remove",
                true,
                t,
                cx.listener(move |this, _, _, cx| {
                    this.edit(cx, |vm| vm.remove_blocklist(&k3));
                }),
            ));
        }
        let k4 = k.clone();
        div()
            .px(px(t.spacing.l))
            .py(px(t.spacing.s))
            .flex()
            .items_center()
            .gap(px(t.spacing.m))
            .when(ix % 2 == 1, |d| d.bg(p.alternate_row))
            .child(checkbox(
                format!("blocklist-{key}-enabled"),
                on,
                if on {
                    "Switch list off"
                } else {
                    "Switch list on"
                },
                t,
                cx.listener(move |this, _, _, cx| {
                    this.edit(cx, |vm| vm.set_blocklist_enabled_by_key(&k4, !on));
                    super::refresh::run_due(cx);
                }),
            ))
            .child(main)
            .child(controls)
            .into_any_element()
    }

    fn choose_blocklist_file(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Add Blocklist".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.edit(cx, |vm| vm.add_blocklist_file(&path));
                super::refresh::run_due(cx);
            });
        })
        .detach();
    }

    /// The group in view, when no rule is selected: its name and Delete.
    fn render_group_panel(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let vm = self.model.read(cx);
        let Scope::Group(id) = vm.scope() else {
            return None;
        };
        let g = vm.library().group(id)?;
        if !g.is_local() {
            return self.render_subscription_panel(id, t, cx);
        }
        let count = g.rules.len();
        let p = &t.palette;
        Some(
            div()
                .debug_selector(|| "group-panel".into())
                .flex()
                .flex_col()
                .gap(px(t.spacing.m))
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("Group"))
                .child(form_row("Name", t).child(self.fields["group-name"].clone()))
                .child(
                    div()
                        .text_color(p.secondary_label)
                        .child(SharedString::from(match count {
                            0 => "No rules yet. Choose File ▸ New Rule to add one.".to_owned(),
                            1 => "1 rule.".to_owned(),
                            n => format!("{n} rules."),
                        })),
                )
                .child(
                    div()
                        .id("group-delete")
                        .role(Role::Button)
                        .aria_label("Delete Group")
                        .debug_selector(|| "group-delete".into())
                        .self_start()
                        .px(px(t.spacing.m))
                        .h(px(24.))
                        .flex()
                        .items_center()
                        .rounded(px(t.radius.control))
                        .bg(p.separator)
                        .text_color(p.deny)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.edit(cx, |vm| vm.delete_group(id));
                            // The panel (and any field in it) is gone: keep keys working.
                            this.table_focus.focus(window, cx);
                        }))
                        .child("Delete Group"),
                )
                .into_any_element(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn sidebar_item(
        &self,
        selector: &str,
        name: &str,
        count: usize,
        scope: Scope,
        current: Scope,
        group: Option<(GroupId, bool)>,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = &t.palette;
        let sel: SharedString = selector.to_owned().into();
        let selected = scope == current;
        let fg = if selected { p.selected_text } else { p.label };
        div()
            .id(sel.clone())
            .role(Role::ListItem)
            .aria_label(SharedString::from(name.to_owned()))
            .debug_selector({
                let s = sel.clone();
                move || s.to_string()
            })
            .h(px(t.row_height.sidebar))
            .px(px(t.spacing.s))
            .flex()
            .items_center()
            .gap(px(t.spacing.s))
            .rounded(px(t.radius.control))
            .text_size(px(t.typography.body))
            .text_color(fg)
            .when(selected, |d| d.bg(p.selected_content_background))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.model.update(cx, |vm, cx| {
                    vm.set_scope(scope);
                    cx.notify();
                });
            }))
            .when_some(group, |d, (id, on)| {
                d.child(checkbox(
                    format!("{sel}-enabled"),
                    on,
                    if on {
                        "Turn group off"
                    } else {
                        "Turn group on"
                    },
                    t,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.edit(cx, |vm| vm.set_group_enabled(id, !on));
                    }),
                ))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(SharedString::from(name.to_owned())),
            )
            .child(
                div()
                    .text_size(px(t.typography.caption))
                    .text_color(if selected { fg } else { p.secondary_label })
                    .child(SharedString::from(count.to_string())),
            )
            .into_any_element()
    }

    fn render_filters(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.model.read(cx).filter();
        let mut bar = div()
            .flex()
            .flex_none()
            .gap(px(t.spacing.xs))
            .px(px(t.spacing.s))
            .py(px(t.spacing.xs))
            .border_b_1()
            .border_color(t.palette.separator);
        for f in QuickFilter::ALL {
            let on = current == Some(f);
            let key = match f {
                QuickFilter::RecentlyChanged => "recently-changed",
                QuickFilter::Deny => "deny",
                QuickFilter::Disabled => "disabled",
                QuickFilter::Redundant => "redundant",
            };
            bar = bar.child(chip(
                format!("rules-filter-{key}"),
                f.label(),
                on,
                t,
                cx.listener(move |this, _, _, cx| {
                    this.model.update(cx, |vm, cx| {
                        vm.set_filter(if on { None } else { Some(f) });
                        cx.notify();
                    });
                }),
            ));
        }
        bar
    }

    fn render_table(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &t.palette;
        let rows = self.model.read(cx).rows();
        let count = rows.len();
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(24.))
            .px(px(t.spacing.s))
            .gap(px(t.spacing.s))
            .border_b_1()
            .border_color(p.separator)
            .text_size(px(t.typography.caption))
            .text_color(p.secondary_label)
            .child(div().w(px(18.)))
            .child(column("rules-col-action", "Action", Some(56.)))
            .child(column("rules-col-process", "Process", None))
            .child(column("rules-col-remote", "Remote", None))
            .child(column("rules-col-port", "Port", Some(120.)))
            .child(column("rules-col-group", "Group", Some(100.)));
        let body: AnyElement = if count == 0 {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .text_color(p.secondary_label)
                .child({
                    let vm = self.model.read(cx);
                    let searching = !vm.query().trim().is_empty() || vm.filter().is_some();
                    let local = match vm.scope() {
                        Scope::Group(g) => vm.library().group(g).map(|g| g.is_local()),
                        _ => None,
                    };
                    if searching {
                        "No rules match."
                    } else if local == Some(false) {
                        "No rules from this subscription yet."
                    } else if local == Some(true) || vm.library().rules().next().is_none() {
                        "No rules yet. Choose File ▸ New Rule to add one."
                    } else {
                        "No rules match."
                    }
                })
                .into_any_element()
        } else {
            uniform_list(
                "rule-rows",
                count,
                cx.processor(
                    move |this: &mut Self, range: std::ops::Range<usize>, _w, cx| {
                        let t = theme(cx).clone();
                        let rows = this.model.read(cx).rows();
                        let selected = this.model.read(cx).selected();
                        range
                            .filter_map(|ix| {
                                rows.get(ix)
                                    .map(|r| this.render_row(ix, r, selected == Some(r.id), &t, cx))
                            })
                            .collect::<Vec<_>>()
                    },
                ),
            )
            .flex_1()
            .into_any_element()
        };
        div()
            .id("rules-table")
            .debug_selector(|| "rules-table".into())
            .key_context("RulesTable")
            .track_focus(&self.table_focus)
            .on_action(cx.listener(|this, _: &Delete, _, cx| this.delete(cx)))
            .on_action(
                cx.listener(|this, _: &SelectPreviousRule, _, cx| this.move_selection(-1, cx)),
            )
            .on_action(cx.listener(|this, _: &SelectNextRule, _, cx| this.move_selection(1, cx)))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(p.content_background)
            .child(self.render_filters(t, cx))
            .child(header)
            .child(body)
    }

    fn render_row(
        &self,
        ix: usize,
        row: &RuleRow,
        selected: bool,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = &t.palette;
        let id = row.id;
        let on = row.enabled;
        let fg = if selected {
            p.selected_text
        } else if on {
            p.label
        } else {
            p.tertiary_label
        };
        let (verb, colour) = match row.action {
            Action::Allow => ("Allow", p.allow),
            Action::Deny => ("Deny", p.deny),
        };
        let label = format!(
            "{verb} {} to {}, {}",
            row.process, row.remote, row.port_protocol
        );
        let cell = |text: &str, w: Option<f32>| {
            let d = div()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(SharedString::from(text.to_owned()));
            match w {
                Some(w) => d.w(px(w)).flex_none(),
                None => d.flex_1().min_w_0(),
            }
        };
        let read_only = row.read_only;
        div()
            .id(("rule-row", id.0))
            .role(Role::Row)
            .aria_label(SharedString::from(label))
            .debug_selector(move || format!("rule-row-{ix}"))
            .w_full()
            .h(px(t.row_height.table))
            .px(px(t.spacing.s))
            .flex()
            .items_center()
            .gap(px(t.spacing.s))
            .text_size(px(t.typography.body))
            .text_color(fg)
            .when(ix % 2 == 1 && !selected, |d| d.bg(p.alternate_row))
            .when(selected, |d| d.bg(p.selected_content_background))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.model.update(cx, |vm, cx| {
                    vm.select(Some(id));
                    cx.notify();
                });
                this.table_focus.focus(window, cx);
            }))
            .child(div().w(px(18.)).flex_none().child(if read_only {
                div().into_any_element()
            } else {
                checkbox(
                    format!("rule-row-{ix}-enabled"),
                    on,
                    if on { "Disable rule" } else { "Enable rule" },
                    t,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if let Err(e) = this.edit(cx, |vm| vm.set_enabled(id, !on)) {
                            log::warn!("can't switch rule: {e}");
                        }
                    }),
                )
                .into_any_element()
            }))
            .child(cell(verb, Some(56.)).text_color(if selected { fg } else { colour }))
            .child(cell(&row.process, None))
            .child(cell(&row.remote, None))
            .child(cell(&row.port_protocol, Some(120.)))
            .child(cell(&row.group_name, Some(100.)).text_color(if selected {
                fg
            } else {
                p.secondary_label
            }))
            .into_any_element()
    }

    fn render_editor(&self, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let p = &t.palette;
        let shell = div()
            .id("rule-editor")
            .debug_selector(|| "rule-editor".into())
            .w(px(300.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(t.spacing.m))
            .p(px(t.spacing.l))
            .bg(p.window_background)
            .border_l_1()
            .border_color(p.separator)
            .text_size(px(t.typography.body))
            .text_color(p.label)
            .overflow_y_scroll();
        let Some(rule) = self.selected_rule(cx) else {
            if let Some(panel) = self.render_group_panel(t, cx) {
                return shell.child(panel);
            }
            return shell.child(
                div()
                    .debug_selector(|| "rule-editor-empty".into())
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(t.spacing.s))
                    .text_color(p.secondary_label)
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("No Rule Selected"),
                    )
                    .child("Select a rule to edit it."),
            );
        };
        let read_only = self
            .model
            .read(cx)
            .library()
            .group_of(rule.id)
            .and_then(|g| self.model.read(cx).library().group(g))
            .is_some_and(|g| !g.is_local());
        if read_only {
            return shell
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("Subscribed Rule"))
                .child(div().text_color(p.secondary_label).child("Rules from a subscription can't be edited. Duplicate it into one of your groups to change it."))
                .child(labelled("Process", process_text(&rule.process), t))
                .child(labelled("Remote", remote_text(&rule.remote), t))
                .child(labelled("Port", port_text(rule.ports), t));
        }
        let action = rule.action;
        let protocol = rule.protocol;
        let direction = rule.direction;
        shell
            .child(form_row("Action", t).child(segmented(
                "rule-action",
                &[
                    ("allow", "Allow", action == Action::Allow),
                    ("deny", "Deny", action == Action::Deny),
                ],
                t,
                cx,
                |this, key, cx| {
                    let a = if key == "allow" {
                        Action::Allow
                    } else {
                        Action::Deny
                    };
                    this.change_selected(cx, |r| r.action = a);
                },
            )))
            .child(self.field_row("process", "Process", t))
            .child(self.field_row("remote", "Remote", t))
            .child(self.field_row("ports", "Port", t))
            .child(form_row("Protocol", t).child(segmented(
                "rule-protocol",
                &[
                    ("any", "Any", protocol == Protocol::Any),
                    ("tcp", "TCP", protocol == Protocol::Tcp),
                    ("udp", "UDP", protocol == Protocol::Udp),
                    ("icmp", "ICMP", protocol == Protocol::Icmp),
                ],
                t,
                cx,
                |this, key, cx| {
                    let pr = match key {
                        "tcp" => Protocol::Tcp,
                        "udp" => Protocol::Udp,
                        "icmp" => Protocol::Icmp,
                        _ => Protocol::Any,
                    };
                    this.change_selected(cx, |r| r.protocol = pr);
                },
            )))
            .child(form_row("Direction", t).child(segmented(
                "rule-direction",
                &[
                    ("out", "Outgoing", direction == Direction::Out),
                    ("in", "Incoming", direction == Direction::In),
                    ("both", "Both", direction == Direction::Both),
                ],
                t,
                cx,
                |this, key, cx| {
                    let d = match key {
                        "in" => Direction::In,
                        "both" => Direction::Both,
                        _ => Direction::Out,
                    };
                    this.change_selected(cx, |r| r.direction = d);
                },
            )))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(t.spacing.s))
                    .child(checkbox(
                        "rule-enabled".into(),
                        rule.enabled,
                        if rule.enabled {
                            "Disable rule"
                        } else {
                            "Enable rule"
                        },
                        t,
                        cx.listener(move |this, _, _, cx| {
                            let on = !rule.enabled;
                            this.change_selected(cx, |r| r.enabled = on);
                        }),
                    ))
                    .child("Enabled"),
            )
            .child(self.field_row("note", "Note", t))
    }

    fn field_row(&self, name: &'static str, label: &str, t: &Theme) -> impl IntoElement {
        let mut row = form_row(label, t).child(self.fields[name].clone());
        if let Some(msg) = self.errors.get(name) {
            row = row.child(
                div()
                    .debug_selector(move || format!("rule-{name}-error"))
                    .text_size(px(t.typography.caption))
                    .text_color(t.palette.deny)
                    .child(SharedString::from(msg.clone())),
            );
        }
        row
    }
}

impl Focusable for RulesWindow {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.table_focus.clone()
    }
}

impl Render for RulesWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(cx).clone();
        let p = &t.palette;
        let can_add = self.target_group(cx).is_some();
        div()
            .key_context("Rules")
            .on_action(cx.listener(|this, _: &NewRule, window, cx| this.new_rule(window, cx)))
            .on_action(cx.listener(|this, _: &DuplicateRule, _, cx| this.duplicate(cx)))
            .on_action(cx.listener(|this, _: &Undo, _, cx| {
                this.edit(cx, |vm| vm.undo());
            }))
            .on_action(cx.listener(|this, _: &Redo, _, cx| {
                this.edit(cx, |vm| vm.redo());
            }))
            .on_action(cx.listener(|this, _: &Find, window, cx| {
                let f = this.search.read(cx).focus_handle(cx);
                f.focus(window, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(p.window_background)
            .text_color(p.label)
            .font_family(crate::theme::SYSTEM_FONT)
            .child(
                div()
                    .h(px(52.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .pl(px(88.))
                    .pr(px(t.spacing.m))
                    .gap(px(t.spacing.m))
                    .border_b_1()
                    .border_color(p.separator)
                    .child(
                        div()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_size(px(t.typography.headline))
                            .child("Rules"),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("rules-add")
                            .role(Role::Button)
                            .aria_label("New Rule")
                            .debug_selector(|| "rules-add".into())
                            .px(px(t.spacing.s))
                            .h(px(24.))
                            .flex()
                            .items_center()
                            .rounded(px(t.radius.control))
                            .text_color(if can_add { p.label } else { p.tertiary_label })
                            .hover(|d| d.bg(p.separator))
                            .on_click(cx.listener(|this, _, window, cx| this.new_rule(window, cx)))
                            .child("＋"),
                    )
                    .child(div().w(px(220.)).child(self.search.clone())),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(self.render_sidebar(&t, cx))
                    .map(|d| {
                        if self.model.read(cx).scope() == Scope::Blocklists {
                            d.child(self.render_blocklists(&t, cx))
                        } else {
                            d.child(self.render_table(&t, cx))
                                .child(self.render_editor(&t, cx))
                        }
                    }),
            )
    }
}

// ---- small controls ----

fn section_header(text: &'static str, t: &Theme) -> impl IntoElement {
    div()
        .pt(px(t.spacing.s))
        .pb(px(2.))
        .px(px(t.spacing.s))
        .text_size(px(t.typography.caption))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(t.palette.secondary_label)
        .child(text)
}

fn column(selector: &'static str, text: &'static str, width: Option<f32>) -> impl IntoElement {
    let d = div()
        .debug_selector(move || selector.into())
        .overflow_hidden()
        .whitespace_nowrap()
        .child(text);
    match width {
        Some(w) => d.w(px(w)).flex_none(),
        None => d.flex_1().min_w_0(),
    }
}

fn form_row(label: &str, t: &Theme) -> gpui::Div {
    div().flex().flex_col().gap(px(t.spacing.xs)).child(
        div()
            .text_size(px(t.typography.caption))
            .text_color(t.palette.secondary_label)
            .child(SharedString::from(label.to_owned())),
    )
}

fn labelled(label: &str, value: String, t: &Theme) -> impl IntoElement {
    form_row(label, t).child(SharedString::from(value))
}

fn checkbox(
    selector: String,
    checked: bool,
    label: &'static str,
    t: &Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let p = &t.palette;
    let sel: SharedString = selector.into();
    div()
        .id(sel.clone())
        .role(Role::CheckBox)
        .aria_label(label)
        .debug_selector(move || sel.to_string())
        .size(px(14.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .border_1()
        .border_color(if checked { p.accent } else { p.secondary_label })
        .when(checked, |d| d.bg(p.accent))
        .text_size(px(10.))
        .text_color(p.selected_text)
        .on_click(on_click)
        .child(if checked { "✓" } else { "" })
}

fn chip(
    selector: String,
    text: &'static str,
    on: bool,
    t: &Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let p = &t.palette;
    let sel: SharedString = selector.into();
    div()
        .id(sel.clone())
        .role(Role::Button)
        .aria_label(text)
        .debug_selector(move || sel.to_string())
        .px(px(t.spacing.s))
        .h(px(20.))
        .flex()
        .items_center()
        .rounded(px(10.))
        .text_size(px(t.typography.caption))
        .when(on, |d| d.bg(p.accent).text_color(p.selected_text))
        .when(!on, |d| d.bg(p.separator).text_color(p.label))
        .on_click(on_click)
        .child(text)
}

/// A row of mutually exclusive buttons; `options` are (key, label, selected).
fn segmented(
    prefix: impl Into<SharedString>,
    options: &[(&'static str, &'static str, bool)],
    t: &Theme,
    cx: &mut Context<RulesWindow>,
    on_select: impl Fn(&mut RulesWindow, &'static str, &mut Context<RulesWindow>) + Clone + 'static,
) -> impl IntoElement {
    let prefix: SharedString = prefix.into();
    let p = &t.palette;
    let mut bar = div()
        .flex()
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(t.radius.control))
        .bg(p.separator);
    for &(key, label, on) in options {
        let sel: SharedString = format!("{prefix}-{key}").into();
        bar = bar.child(
            div()
                .id(sel.clone())
                .role(Role::RadioButton)
                .aria_label(label)
                .debug_selector(move || sel.to_string())
                .flex_1()
                .h(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(t.radius.control - 1.))
                .text_size(px(t.typography.caption))
                .when(on, |d| d.bg(p.content_background).text_color(p.label))
                .when(!on, |d| d.text_color(p.secondary_label))
                .on_click({
                    let on_select = on_select.clone();
                    cx.listener(move |this, _, _, cx| on_select(this, key, cx))
                })
                .child(label),
        );
    }
    bar
}

/// A sidebar section title with a small + button.
fn header_with_add(
    text: &'static str,
    selector: &'static str,
    label: &'static str,
    t: &Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .child(div().flex_1().child(section_header(text, t)))
        .child(
            div()
                .id(selector)
                .role(Role::Button)
                .aria_label(label)
                .debug_selector(move || selector.into())
                .px(px(t.spacing.s))
                .pt(px(t.spacing.s))
                .text_color(t.palette.secondary_label)
                .hover(|d| d.text_color(t.palette.label))
                .on_click(on_click)
                .child("+"),
        )
}

fn error_text(selector: &str, msg: &str, t: &Theme) -> impl IntoElement {
    let sel: SharedString = selector.to_owned().into();
    div()
        .debug_selector(move || sel.to_string())
        .text_size(px(t.typography.caption))
        .text_color(t.palette.deny)
        .child(SharedString::from(msg.to_owned()))
}

fn button(
    selector: &str,
    label: &'static str,
    destructive: bool,
    t: &Theme,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let p = &t.palette;
    let sel: SharedString = selector.to_owned().into();
    div()
        .id(sel.clone())
        .role(Role::Button)
        .aria_label(label)
        .debug_selector(move || sel.to_string())
        .flex_none()
        .px(px(t.spacing.m))
        .h(px(22.))
        .flex()
        .items_center()
        .rounded(px(t.radius.control))
        .bg(p.separator)
        .text_size(px(t.typography.caption))
        .text_color(if destructive { p.deny } else { p.label })
        .on_click(on_click)
        .child(label)
}

fn refresh_options(r: Refresh) -> [(&'static str, &'static str, bool); 3] {
    [
        ("hourly", "Hourly", r == Refresh::Hourly),
        ("daily", "Daily", r == Refresh::Daily),
        ("weekly", "Weekly", r == Refresh::Weekly),
    ]
}

fn refresh_from(key: &str) -> Refresh {
    match key {
        "hourly" => Refresh::Hourly,
        "weekly" => Refresh::Weekly,
        _ => Refresh::Daily,
    }
}

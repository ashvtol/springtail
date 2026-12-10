//! The Rules window (R-RUI-01, R-RUI-02, R-RUI-04, R-GRP-01).
use gpui::{Entity, Focusable, Modifiers, TestAppContext, VisualTestContext};
use springtail_rules::library::{Library, LibraryFile};
use springtail_rules::model::*;
use springtail_ui::rules::view_model::Scope;
use springtail_ui::rules::window::RulesWindow;
use springtail_ui::rules::{self, RulesModel};
use springtail_ui::theme::{self, Appearance, FakeSystemAppearance};
use springtail_ui::widgets::text_field::TextField;

fn deny(host: &str) -> Rule {
    Rule {
        id: RuleId(0),
        action: Action::Deny,
        process: Process::Any,
        direction: Direction::Out,
        remote: Remote::Host(host.into()),
        ports: Ports::Any,
        protocol: Protocol::Any,
        enabled: true,
        lifetime: Lifetime::Forever,
        note: None,
    }
}

fn open(
    cx: &mut TestAppContext,
    file: Option<LibraryFile>,
) -> (Entity<RulesWindow>, &mut VisualTestContext) {
    let mut lib = Library::default();
    let g = lib.groups()[0].id;
    lib.add_rule(g, deny("ads.example")).expect("ok");
    lib.add_rule(g, deny("tracker.example")).expect("ok");
    cx.update(|cx| {
        theme::install(&FakeSystemAppearance(Appearance::light()), cx);
        springtail_ui::menus::install(cx);
        cx.bind_keys(rules::window::key_bindings());
        rules::install(lib, file, cx);
    });
    let (view, vcx) = cx.add_window_view(RulesWindow::new);
    vcx.run_until_parked();
    (view, vcx)
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let at = cx.debug_bounds(selector).expect(selector).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

fn rules_of(cx: &mut VisualTestContext) -> Vec<Rule> {
    cx.update(|_, cx| {
        RulesModel::get(cx)
            .read(cx)
            .library()
            .rules()
            .map(|(_, r)| r.clone())
            .collect()
    })
}

fn field(view: &Entity<RulesWindow>, cx: &mut VisualTestContext, name: &str) -> Entity<TextField> {
    view.read_with(cx, |v, _| v.field(name))
}

/// Puts `text` in an editor field and presses Return.
fn enter(view: &Entity<RulesWindow>, cx: &mut VisualTestContext, name: &str, text: &str) {
    let f = field(view, cx, name);
    cx.update(|window, cx| {
        f.update(cx, |f, cx| f.set_text(text, cx));
        let h = f.read(cx).focus_handle(cx);
        h.focus(window, cx);
    });
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

/// R-RUI-01: sidebar | rules table | rule editor, with the table's columns.
#[gpui::test]
fn r_rui_01_rules_window_layout(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx, None);
    let side = cx.debug_bounds("rules-sidebar").expect("sidebar");
    let table = cx.debug_bounds("rules-table").expect("table");
    let editor = cx.debug_bounds("rule-editor").expect("editor");
    assert!(side.origin.x < table.origin.x && table.origin.x < editor.origin.x);
    for col in [
        "rules-col-action",
        "rules-col-process",
        "rules-col-remote",
        "rules-col-port",
        "rules-col-group",
    ] {
        assert!(cx.debug_bounds(col).is_some(), "{col}");
    }
    assert!(cx.debug_bounds("rule-row-1").is_some());
    assert!(cx.debug_bounds("rule-row-2").is_none(), "two rules");
    assert!(
        cx.debug_bounds("rule-editor-empty").is_some(),
        "nothing selected yet"
    );
}

/// R-RUI-01 / R-RUI-02: selecting a rule fills the editor; a field edit is saved; bad
/// input shows why and changes nothing.
#[gpui::test]
fn r_rui_01_edit_in_editor(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().expect("dir");
    let file = LibraryFile(dir.path().join("rules.json"));
    let (view, cx) = open(cx, Some(file.clone()));
    click(cx, "rule-row-0");
    let remote = field(&view, cx, "remote");
    assert_eq!(
        cx.update(|_, cx| remote.read(cx).text().to_owned()),
        "ads.example"
    );
    enter(&view, cx, "remote", "*.ads.example");
    assert_eq!(rules_of(cx)[0].remote, Remote::Domain("ads.example".into()));
    assert_eq!(
        file.load().rules().next().map(|(_, r)| r.remote.clone()),
        Some(Remote::Domain("ads.example".into())),
        "saved"
    );
    enter(&view, cx, "ports", "https");
    assert!(
        cx.debug_bounds("rule-ports-error").is_some(),
        "says what's wrong"
    );
    assert_eq!(rules_of(cx)[0].ports, Ports::Any, "unchanged");
    enter(&view, cx, "ports", "443");
    assert!(cx.debug_bounds("rule-ports-error").is_none());
    assert_eq!(rules_of(cx)[0].ports, Ports::Single(443));
    click(cx, "rule-action-allow");
    assert_eq!(rules_of(cx)[0].action, Action::Allow);
    click(cx, "rule-protocol-udp");
    assert_eq!(rules_of(cx)[0].protocol, Protocol::Udp);
}

/// R-RUI-02 / R-RUI-04: ⌘N creates, ⌘D duplicates, Delete deletes, ⌘Z undoes, and the
/// row's checkbox disables.
#[gpui::test]
fn r_rui_02_window_commands(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx, None);
    click(cx, "rule-row-0");
    cx.simulate_keystrokes("cmd-d");
    assert_eq!(rules_of(cx).len(), 3);
    cx.simulate_keystrokes("backspace");
    assert_eq!(rules_of(cx).len(), 2);
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(rules_of(cx).len(), 3, "undone");
    cx.simulate_keystrokes("shift-cmd-z");
    assert_eq!(rules_of(cx).len(), 2, "redone");
    cx.simulate_keystrokes("cmd-n");
    assert_eq!(rules_of(cx).len(), 3, "new rule");
    click(cx, "rule-row-0-enabled");
    assert!(!rules_of(cx)[0].enabled);
}

/// R-GRP-01: a group's checkbox in the sidebar switches its rules on or off.
#[gpui::test]
fn r_grp_01_sidebar_switches_group(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx, None);
    click(cx, "rules-group-1-enabled");
    let effective = cx.update(|_, cx| RulesModel::get(cx).read(cx).library().effective().0);
    assert!(effective.rules.is_empty(), "group off");
    click(cx, "rules-group-1");
    assert!(
        cx.debug_bounds("rule-row-1").is_some(),
        "its rules still listed"
    );
    let scope = cx.update(|_, cx| RulesModel::get(cx).read(cx).scope());
    assert_eq!(
        scope,
        Scope::Group(springtail_rules::library::GroupId(1)),
        "sidebar narrows the table"
    );
}

/// R-RUI-03: the quick filter chips.
#[gpui::test]
fn r_rui_03_filter_chips(cx: &mut TestAppContext) {
    let (_view, cx) = open(cx, None);
    click(cx, "rule-row-1-enabled");
    click(cx, "rules-filter-disabled");
    assert!(cx.debug_bounds("rule-row-0").is_some());
    assert!(
        cx.debug_bounds("rule-row-1").is_none(),
        "only the disabled one"
    );
    click(cx, "rules-filter-disabled");
    assert!(cx.debug_bounds("rule-row-1").is_some(), "chip off again");
}

/// R-PRF-01: the sidebar lists profiles; clicking one makes it active, and the mode
/// buttons set the active profile's mode.
#[gpui::test]
fn r_prf_01_sidebar_profiles(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, None);
    click(cx, "rules-add-profile");
    let active = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            RulesModel::get(cx)
                .read(cx)
                .library()
                .active_profile()
                .clone()
        })
    };
    assert_eq!(active(cx).id.0, 2, "new profile is active");
    click(cx, "rules-mode-silent-deny");
    assert_eq!(active(cx).mode, Mode::SilentDeny);
    enter(&view, cx, "profile-name", "Travel");
    assert_eq!(active(cx).name, "Travel");
    click(cx, "rules-profile-1");
    assert_eq!(active(cx).id.0, 1);
    assert_eq!(active(cx).mode, Mode::Alert);
    let name = field(&view, cx, "profile-name");
    assert_eq!(
        cx.update(|_, cx| name.read(cx).text().to_owned()),
        "Default",
        "field follows"
    );
}

/// R-GRP-01: groups are added from the sidebar, renamed in the group panel, and deleted
/// (undoably).
#[gpui::test]
fn r_grp_01_add_rename_delete_group(cx: &mut TestAppContext) {
    let (view, cx) = open(cx, None);
    click(cx, "rules-add-group");
    assert!(cx.debug_bounds("rules-group-2").is_some());
    assert!(
        cx.debug_bounds("group-panel").is_some(),
        "shown for the new, selected group"
    );
    enter(&view, cx, "group-name", "Games");
    let name = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            RulesModel::get(cx)
                .read(cx)
                .library()
                .groups()
                .get(1)
                .map(|g| g.name.clone())
        })
    };
    assert_eq!(name(cx).as_deref(), Some("Games"));
    click(cx, "group-delete");
    assert_eq!(name(cx), None);
    cx.simulate_keystrokes("cmd-z");
    assert_eq!(name(cx).as_deref(), Some("Games"));
}

mod sync_window {
    use super::*;
    use springtail_rules::library::{GroupSource, Refresh};
    use springtail_rules::sync::{Fetched, Fetcher, Validators};
    use std::sync::{Arc, Mutex};

    /// R-BLK-01 / R-BLK-02 / R-BLK-03: the Blocklists view lists the catalogue; a
    /// checkbox switches a list on, and its refresh period can be chosen.
    #[gpui::test]
    fn r_blk_02_blocklists_view(cx: &mut TestAppContext) {
        let (_view, cx) = open(cx, None);
        click(cx, "rules-scope-blocklists");
        assert!(cx.debug_bounds("blocklists-view").is_some());
        assert!(
            cx.debug_bounds("rules-table").is_none(),
            "replaces the rules table"
        );
        click(cx, "blocklist-blp-ads-enabled");
        let on = cx.update(|_, cx| {
            RulesModel::get(cx)
                .read(cx)
                .blocklist_rows()
                .into_iter()
                .find(|r| r.key == "blp-ads")
                .map(|r| (r.enabled, r.refresh))
        });
        assert_eq!(on, Some((true, Some(Refresh::Daily))));
        click(cx, "blocklist-blp-ads-refresh-hourly");
        let refresh = cx.update(|_, cx| RulesModel::get(cx).read(cx).blocklist_rows()[0].refresh);
        assert_eq!(refresh, Some(Refresh::Hourly));
    }

    /// R-BLK-04: a custom list by URL from the field at the bottom; a bad address says why.
    #[gpui::test]
    fn r_blk_04_add_url_in_window(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, None);
        click(cx, "rules-scope-blocklists");
        enter(&view, cx, "blocklist-url", "lists.example");
        assert!(cx.debug_bounds("blocklist-url-error").is_some());
        enter(&view, cx, "blocklist-url", "https://lists.example/x.txt");
        assert!(cx.debug_bounds("blocklist-url-error").is_none());
        assert!(cx.debug_bounds("blocklist-custom-1-enabled").is_some());
        click(cx, "blocklist-custom-1-remove");
        assert!(cx.debug_bounds("blocklist-custom-1-enabled").is_none());
    }

    /// R-GRP-02: subscribing from the sidebar, then choosing how often it refreshes.
    #[gpui::test]
    fn r_grp_02_subscribe_in_window(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, None);
        click(cx, "rules-add-subscription");
        enter(
            &view,
            cx,
            "subscribe-url",
            "https://example.com/ads.lsrules",
        );
        assert!(cx.debug_bounds("subscription-panel").is_some());
        click(cx, "subscription-refresh-weekly");
        let refresh = cx.update(|_, cx| {
            let vm = RulesModel::get(cx).read(cx);
            let g = vm
                .library()
                .groups()
                .iter()
                .find(|g| !g.is_local())
                .map(|g| g.id);
            g.and_then(|g| vm.subscription_status(g)).map(|s| s.refresh)
        });
        assert_eq!(refresh, Some(Refresh::Weekly));
    }

    struct Fake(Mutex<usize>);
    impl Fetcher for Fake {
        fn fetch(&self, _url: &str, _v: &Validators) -> Result<Fetched, String> {
            *self.0.lock().expect("lock") += 1;
            Ok(Fetched::Body {
                text:
                    r#"{"rules":[{"action":"deny","process":"any","remote-hosts":["a.example"]}]}"#
                        .into(),
                etag: None,
                last_modified: None,
            })
        }
    }

    /// R-GRP-02: the refresher downloads what's due in the background and records it.
    #[gpui::test]
    fn r_grp_02_refresher_applies_downloads(cx: &mut TestAppContext) {
        let (_view, cx) = open(cx, None);
        let dir = tempfile::tempdir().expect("dir");
        let fake = Arc::new(Fake(Mutex::new(0)));
        let copies = springtail_rules::sync::DirCopies(dir.path().to_owned());
        cx.update(|_, cx| {
            springtail_ui::rules::refresh::install(fake.clone(), copies, false, cx);
            RulesModel::get(cx).update(cx, |vm, _| {
                vm.subscribe("https://example.com/a.lsrules").expect("ok");
            });
            springtail_ui::rules::refresh::run_due(cx);
        });
        cx.run_until_parked();
        let rules = cx.update(|_, cx| {
            let vm = RulesModel::get(cx).read(cx);
            vm.library()
                .groups()
                .iter()
                .find(|g| matches!(g.source, GroupSource::Subscription(_)))
                .map(|g| g.rules.len())
        });
        assert_eq!(rules, Some(1));
        assert_eq!(*fake.0.lock().expect("lock"), 1);
        cx.update(|_, cx| springtail_ui::rules::refresh::run_due(cx));
        cx.run_until_parked();
        assert_eq!(*fake.0.lock().expect("lock"), 1, "nothing due now");
    }

    /// R-GRP-02: a refresh asked for while one is running isn't started twice, and isn't
    /// lost: it runs when the first finishes.
    #[gpui::test]
    fn r_grp_02_refresher_runs_one_at_a_time(cx: &mut TestAppContext) {
        let (_view, cx) = open(cx, None);
        let dir = tempfile::tempdir().expect("dir");
        let fake = Arc::new(Fake(Mutex::new(0)));
        let copies = springtail_rules::sync::DirCopies(dir.path().to_owned());
        cx.update(|_, cx| {
            springtail_ui::rules::refresh::install(fake.clone(), copies, false, cx);
            let model = RulesModel::get(cx);
            model
                .update(cx, |vm, _| {
                    vm.subscribe("https://example.com/a.lsrules").map(|_| ())
                })
                .expect("ok");
            springtail_ui::rules::refresh::run_due(cx);
            // Still running: this one waits for the first run to finish.
            model
                .update(cx, |vm, _| {
                    vm.subscribe("https://example.com/b.lsrules").map(|_| ())
                })
                .expect("ok");
            springtail_ui::rules::refresh::run_due(cx);
        });
        cx.run_until_parked();
        assert_eq!(*fake.0.lock().expect("lock"), 2, "a once, then b once");
        let filled = cx.update(|_, cx| {
            RulesModel::get(cx)
                .read(cx)
                .library()
                .groups()
                .iter()
                .filter(|g| !g.is_local() && !g.rules.is_empty())
                .count()
        });
        assert_eq!(filled, 2);
    }
}

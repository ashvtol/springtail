//! R-RUI-05: the monitor's inspector lists the rules that match the selected connection,
//! and opens them in the Rules window.
use gpui::{Modifiers, TestAppContext};
use springtail_rules::library::Library;
use springtail_rules::model::*;
use springtail_ui::monitor::fixtures::{conn, small};
use springtail_ui::monitor::view::{MonitorFeed, MonitorWindow, key_bindings};
use springtail_ui::rules::matching::{flow_for, matching_rules};
use springtail_ui::rules::{self, RulesModel};
use springtail_ui::theme::{self, Appearance, FakeSystemAppearance, SystemAppearance};
use std::rc::Rc;

fn rule(action: Action, process: Process, remote: Remote, ports: Ports) -> Rule {
    Rule {
        id: RuleId(0),
        action,
        process,
        direction: Direction::Out,
        remote,
        ports,
        protocol: Protocol::Any,
        enabled: true,
        lifetime: Lifetime::Forever,
        note: None,
    }
}

fn safari() -> Process {
    Process::Signed {
        signing_id: "com.example.safari".into(),
        team_id: None,
    }
}

/// Library: [0] deny Safari → *.github.com, [1] allow any → port 443, [2] allow Mail,
/// [3] disabled deny any, and in a switched-off group [4] allow any → github.com.
fn library() -> Library {
    let mut lib = Library::default();
    let mine = lib.groups()[0].id;
    let off = lib.add_group("Off");
    let d = Remote::Domain("github.com".into());
    lib.add_rule(mine, rule(Action::Deny, safari(), d.clone(), Ports::Any))
        .expect("ok");
    lib.add_rule(
        mine,
        rule(Action::Allow, Process::Any, Remote::Any, Ports::Single(443)),
    )
    .expect("ok");
    let mail = Process::Signed {
        signing_id: "com.example.mail".into(),
        team_id: None,
    };
    lib.add_rule(mine, rule(Action::Allow, mail, Remote::Any, Ports::Any))
        .expect("ok");
    let mut disabled = rule(Action::Deny, Process::Any, Remote::Any, Ports::Any);
    disabled.enabled = false;
    lib.add_rule(mine, disabled).expect("ok");
    lib.add_rule(
        off,
        rule(
            Action::Allow,
            Process::Any,
            Remote::Host("github.com".into()),
            Ports::Any,
        ),
    )
    .expect("ok");
    lib.set_group_enabled(off, false);
    lib
}

/// R-RUI-05: every rule that would match is listed, disabled ones and those in
/// switched-off groups included but marked; the one that decides is marked.
#[test]
fn r_rui_05_matching_rules_for_connection() {
    let lib = library();
    let c = conn(
        Some("Safari"),
        Some("github.com"),
        "140.82.112.3",
        443,
        None,
        (1, 1),
    );
    let flow = flow_for(&c);
    assert_eq!(flow.remote_host.as_deref(), Some("github.com"));
    assert_eq!(
        (flow.port, flow.protocol, flow.direction),
        (443, Protocol::Tcp, Direction::Out)
    );
    let found = matching_rules(&lib, &flow, Timestamp(0));
    let ids: Vec<u64> = found.iter().map(|m| m.id.0).collect();
    assert_eq!(ids, [1, 2, 4, 5], "Mail's rule doesn't match");
    let deciding: Vec<u64> = found.iter().filter(|m| m.decides).map(|m| m.id.0).collect();
    assert_eq!(deciding, [1], "the specific deny wins over allow-443");
    let active: Vec<bool> = found.iter().map(|m| m.active).collect();
    assert_eq!(
        active,
        [true, true, false, false],
        "disabled and group-off marked"
    );
    // An unknown process only matches rules for any process.
    let anon = conn(None, None, "203.0.113.7", 22, None, (1, 1));
    let ids: Vec<u64> = matching_rules(&lib, &flow_for(&anon), Timestamp(0))
        .iter()
        .map(|m| m.id.0)
        .collect();
    assert_eq!(ids, [4]);
}

/// R-RUI-05: selecting a connection shows its rules in the inspector; clicking one opens
/// the Rules window with it selected.
#[gpui::test]
fn r_rui_05_inspector_lists_matching_rules(cx: &mut TestAppContext) {
    let fake: Rc<dyn SystemAppearance> = Rc::new(FakeSystemAppearance(Appearance::light()));
    cx.update(|cx| {
        theme::install(fake.as_ref(), cx);
        springtail_ui::menus::install(cx);
        springtail_ui::app::install_window_actions(cx);
        cx.bind_keys(key_bindings());
        rules::install(library(), None, cx);
    });
    let (view, cx) = cx.add_window_view(move |window, cx| {
        MonitorWindow::new(MonitorFeed::default(), fake.clone(), window, cx)
    });
    view.update(cx, |v, cx| {
        v.apply_snapshot(&small(), cx);
        let vm = v.view_model_mut();
        vm.set_expand_all(true);
        let id = vm
            .rows()
            .iter()
            .find(|r| r.label == "github.com:443")
            .expect("row")
            .id;
        vm.select(Some(id));
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("inspector-rules").is_some(),
        "a Rules section"
    );
    assert!(cx.debug_bounds("inspector-rule-3").is_some(), "four rules");
    assert!(cx.debug_bounds("inspector-rule-4").is_none());
    let at = cx.debug_bounds("inspector-rule-0").expect("first").center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
    let selected = cx.update(|_, cx| RulesModel::get(cx).read(cx).selected());
    assert_eq!(selected, Some(RuleId(1)));
    let opened = cx.update(|_, cx| {
        cx.windows().iter().any(|w| {
            w.downcast::<springtail_ui::rules::window::RulesWindow>()
                .is_some()
        })
    });
    assert!(opened, "Rules window open");
}

//! The rules view model: editing, undo, quick filters, search (R-RUI-02..04).
use proptest::prelude::*;
use rstest::rstest;
use springtail_rules::library::{Library, LibraryFile};
use springtail_rules::model::*;
use springtail_ui::rules::view_model::{QuickFilter, RulesViewModel, Scope};

const DAY: u64 = 86_400_000;
const NOW: Timestamp = Timestamp(100 * DAY);

fn rule(action: Action, remote: Remote) -> Rule {
    Rule {
        id: RuleId(0),
        action,
        process: Process::Any,
        direction: Direction::Out,
        remote,
        ports: Ports::Any,
        protocol: Protocol::Any,
        enabled: true,
        lifetime: Lifetime::Forever,
        note: None,
    }
}

fn host(h: &str) -> Remote {
    Remote::Host(h.into())
}

fn vm() -> RulesViewModel {
    let mut vm = RulesViewModel::new(Library::default(), None);
    vm.set_now(NOW);
    vm
}

fn mine(vm: &RulesViewModel) -> springtail_rules::library::GroupId {
    vm.library().groups()[0].id
}

/// R-RUI-02: create, edit, duplicate, disable and delete, each saved straight away.
#[test]
fn r_rui_02_edits_are_saved() {
    let dir = tempfile::tempdir().expect("dir");
    let file = LibraryFile(dir.path().join("rules.json"));
    let mut vm = RulesViewModel::new(Library::default(), Some(file.clone()));
    vm.set_now(NOW);
    let g = mine(&vm);
    let saved = |f: &LibraryFile| f.load().rules().map(|(_, r)| r.clone()).collect::<Vec<_>>();

    let a = vm
        .create(g, rule(Action::Deny, host("ads.example")))
        .expect("created");
    assert_eq!(saved(&file).len(), 1, "saved on create");
    assert_eq!(vm.selected(), Some(a), "a new rule is selected");

    let mut edited = vm.library().rule(a).expect("rule").clone();
    edited.remote = host("tracker.example");
    vm.update(edited).expect("updated");
    assert_eq!(saved(&file)[0].remote, host("tracker.example"));

    let copy = vm.duplicate(a).expect("duplicated");
    let rules = saved(&file);
    assert_eq!(rules.len(), 2);
    assert_eq!(
        (rules[0].id, rules[1].id),
        (a, copy),
        "copy right after the original"
    );
    assert_eq!(rules[1].remote, rules[0].remote);

    vm.set_enabled(a, false).expect("disabled");
    assert!(!saved(&file)[0].enabled);

    vm.delete(copy).expect("deleted");
    assert_eq!(saved(&file).len(), 1);
    assert_eq!(file.load().changed_at(a), Some(NOW), "change time saved");

    let sub = vm
        .library_mut_for_test()
        .add_subscription("Ads", "https://x.example/a.lsrules");
    assert!(
        vm.create(sub, rule(Action::Deny, host("x"))).is_err(),
        "read-only"
    );
}

/// R-RUI-04: deletes and edits can be undone and redone; a new edit clears redo.
#[test]
fn r_rui_04_undo_redo_restores() {
    let mut vm = vm();
    let g = mine(&vm);
    let a = vm.create(g, rule(Action::Deny, host("a"))).expect("ok");
    let b = vm.create(g, rule(Action::Allow, host("b"))).expect("ok");
    vm.delete(a).expect("deleted");
    assert!(vm.library().rule(a).is_none());
    assert!(vm.undo());
    let ids: Vec<_> = vm.library().rules().map(|(_, r)| r.id).collect();
    assert_eq!(ids, [a, b], "back in its place");
    assert!(vm.redo());
    assert!(vm.library().rule(a).is_none());
    assert!(vm.undo());
    vm.set_enabled(b, false).expect("ok");
    assert!(!vm.can_redo(), "a new edit clears redo");
    let same = vm.library().rule(b).expect("b").clone();
    vm.update(same).expect("ok");
    // That changed nothing, so one undo goes straight back to before the disable.
    assert!(vm.undo());
    assert!(vm.library().rule(b).expect("b").enabled);
}

#[derive(Debug, Clone)]
enum Op {
    Create(bool),
    Update(usize),
    Duplicate(usize),
    Toggle(usize),
    Delete(usize),
}

fn arb_op() -> impl Strategy<Value = Op> {
    prop_oneof![
        any::<bool>().prop_map(Op::Create),
        (0usize..8).prop_map(Op::Update),
        (0usize..8).prop_map(Op::Duplicate),
        (0usize..8).prop_map(Op::Toggle),
        (0usize..8).prop_map(Op::Delete),
    ]
}

proptest! {
    /// R-RUI-04: any sequence of edits, fully undone, gives back the original rules;
    /// fully redone, gives back the edited ones.
    #[test]
    fn r_rui_04_undo_redo_any_sequence(ops in proptest::collection::vec(arb_op(), 0..25)) {
        let mut vm = vm();
        let g = mine(&vm);
        vm.create(g, rule(Action::Deny, host("seed"))).expect("seed");
        while vm.undo() {}
        vm.create(g, rule(Action::Deny, host("seed"))).expect("seed");
        let start = vm.library().groups().to_vec();
        let mut steps = 0;
        for op in ops {
            let ids: Vec<RuleId> = vm.library().rules().map(|(_, r)| r.id).collect();
            let pick = |i: usize| ids.get(i % ids.len().max(1)).copied();
            let done = match op {
                Op::Create(deny) => {
                    let action = if deny { Action::Deny } else { Action::Allow };
                    vm.create(g, rule(action, host("n"))).is_ok()
                }
                Op::Update(i) => pick(i).is_some_and(|id| {
                    let mut r = vm.library().rule(id).expect("rule").clone();
                    // Always a real change: an edit that changes nothing isn't recorded.
                    r.ports = if r.ports == Ports::Any { Ports::Single(443) } else { Ports::Any };
                    vm.update(r).is_ok()
                }),
                Op::Duplicate(i) => pick(i).is_some_and(|id| vm.duplicate(id).is_ok()),
                Op::Toggle(i) => pick(i).is_some_and(|id| {
                    let on = vm.library().rule(id).expect("rule").enabled;
                    vm.set_enabled(id, !on).is_ok()
                }),
                Op::Delete(i) => pick(i).is_some_and(|id| vm.delete(id).is_ok()),
            };
            steps += usize::from(done);
        }
        let end = vm.library().groups().to_vec();
        let mut undone = 0;
        while vm.undo() { undone += 1; }
        prop_assert_eq!(undone, steps + 1, "every edit is one undo step");
        // The seed's own creation was undone too; redo it to compare with `start`.
        prop_assert!(vm.redo());
        prop_assert_eq!(vm.library().groups(), &start[..]);
        while vm.redo() {}
        prop_assert_eq!(vm.library().groups(), &end[..]);
    }
}

/// R-RUI-03: the quick filters.
#[rstest]
#[case::deny(QuickFilter::Deny, &["deny-old", "deny-off", "deny-a", "deny-b"])]
#[case::disabled(QuickFilter::Disabled, &["deny-off"])]
#[case::recently_changed(QuickFilter::RecentlyChanged, &["deny-a", "deny-b", "allow-c"])]
#[case::redundant(QuickFilter::Redundant, &["deny-b"])]
fn r_rui_03_quick_filters(#[case] filter: QuickFilter, #[case] expect: &[&str]) {
    let mut vm = vm();
    let g = mine(&vm);
    // An old rule: changed 30 days ago.
    vm.set_now(Timestamp(NOW.0 - 30 * DAY));
    vm.create(g, rule(Action::Deny, host("deny-old")))
        .expect("ok");
    let off = vm
        .create(g, rule(Action::Deny, host("deny-off")))
        .expect("ok");
    vm.set_enabled(off, false).expect("ok");
    vm.set_now(NOW);
    vm.create(g, rule(Action::Deny, Remote::Domain("deny-a".into())))
        .expect("ok");
    // Covered by the domain rule above, so redundant.
    vm.create(g, rule(Action::Deny, host("deny-b")))
        .expect("ok");
    vm.create(g, rule(Action::Allow, host("allow-c")))
        .expect("ok");
    let mut r = vm.library().rule(RuleId(4)).expect("deny-b").clone();
    r.remote = Remote::Host("deny-b.deny-a".into());
    r.note = Some("deny-b".into());
    vm.update(r).expect("ok");
    vm.set_filter(Some(filter));
    let shown: Vec<String> = vm
        .rows()
        .iter()
        .map(|r| {
            r.note
                .clone()
                .unwrap_or_else(|| r.remote.trim_start_matches("*.").to_owned())
        })
        .collect();
    assert_eq!(shown, expect);
}

/// R-RUI-01 / R-RUI-03: search matches any column, and the sidebar scope narrows to a
/// group.
#[test]
fn r_rui_03_search_and_scope() {
    let mut vm = vm();
    let g = mine(&vm);
    let work = vm.library_mut_for_test().add_group("Work");
    vm.create(g, rule(Action::Deny, host("ads.example")))
        .expect("ok");
    let mut r = rule(Action::Allow, host("git.example"));
    r.ports = Ports::Single(22);
    vm.create(work, r).expect("ok");
    vm.set_query("GIT");
    assert_eq!(vm.rows().len(), 1);
    vm.set_query("22");
    assert_eq!(vm.rows()[0].remote, "git.example");
    vm.set_query("work");
    assert_eq!(vm.rows().len(), 1, "group name is searchable");
    vm.set_query("");
    vm.set_scope(Scope::Group(g));
    assert_eq!(vm.rows().len(), 1);
    assert_eq!(vm.rows()[0].remote, "ads.example");
}

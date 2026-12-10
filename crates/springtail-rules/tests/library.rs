//! The rule library: groups, profiles and the file they live in (R-GRP-01, R-PRF-01).
mod common;

use common::rule;
use springtail_rules::library::{GroupSource, Library, LibraryFile};
use springtail_rules::model::*;

fn deny_host(id: u64, host: &str) -> Rule {
    rule(
        id,
        Action::Deny,
        Process::Any,
        Remote::Host(host.into()),
        Ports::Any,
    )
}

/// R-GRP-01: rules belong to groups; switching a group off drops all of its rules from
/// what the engine runs, and switching it on brings them back.
#[test]
fn r_grp_01_groups_switch_as_a_whole() {
    let mut lib = Library::default();
    let mine = lib.groups()[0].id;
    let work = lib.add_group("Work");
    let a = lib
        .add_rule(mine, deny_host(0, "a.example"))
        .expect("added");
    let b = lib
        .add_rule(work, deny_host(0, "b.example"))
        .expect("added");
    let c = lib
        .add_rule(work, deny_host(0, "c.example"))
        .expect("added");
    assert_ne!(a, b, "IDs are unique across groups");
    let ids = |lib: &Library| {
        lib.effective()
            .0
            .rules
            .iter()
            .map(|r| r.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&lib), [a, b, c], "a new group starts on");
    lib.set_group_enabled(work, false);
    assert_eq!(ids(&lib), [a]);
    assert!(!lib.group_enabled(work));
    lib.set_group_enabled(work, true);
    assert_eq!(ids(&lib), [a, b, c]);
    assert_eq!(lib.group_of(c), Some(work));
    lib.remove_group(work);
    assert_eq!(ids(&lib), [a]);
    assert!(
        lib.profiles().iter().all(|p| !p.groups.contains(&work)),
        "profiles forget it"
    );
}

/// R-PRF-01: a profile is a named set of enabled groups plus a mode, and exactly one is
/// active; the engine runs the active profile's rules and mode.
#[test]
fn r_prf_01_effective_rules_follow_profile() {
    let mut lib = Library::default();
    let mine = lib.groups()[0].id;
    let work = lib.add_group("Work");
    lib.add_rule(mine, deny_host(0, "a.example"))
        .expect("added");
    lib.add_rule(work, deny_host(0, "b.example"))
        .expect("added");
    let home = lib.active_profile().id;
    let office = lib.add_profile("Office", Mode::SilentDeny);
    assert_eq!(lib.active_profile().id, home, "adding doesn't switch");
    lib.activate(office).expect("exists");
    lib.set_group_enabled(mine, false);
    let (set, mode) = lib.effective();
    assert_eq!(mode, Mode::SilentDeny);
    assert_eq!(set.rules.len(), 1, "only Work in Office");
    lib.activate(home).expect("exists");
    assert_eq!(lib.effective().0.rules.len(), 2, "Home still has both");
    assert_eq!(lib.effective().1, Mode::Alert);
    assert!(
        lib.remove_profile(home).is_err(),
        "can't remove the active profile"
    );
    lib.remove_profile(office).expect("removed");
    assert!(
        lib.remove_profile(home).is_err(),
        "can't remove the last profile"
    );
    assert!(lib.activate(office).is_err(), "gone");
}

/// R-GRP-01: subscribed groups are read-only.
#[test]
fn r_grp_01_subscribed_groups_are_read_only() {
    let mut lib = Library::default();
    let sub = lib.add_subscription("Ads", "https://example.com/ads.lsrules");
    assert!(matches!(
        lib.group(sub).expect("group").source,
        GroupSource::Subscription(_)
    ));
    assert!(lib.add_rule(sub, deny_host(0, "x.example")).is_err());
}

/// R-GRP-01 / R-PRF-01: the library is saved as JSON and read back; a damaged file is
/// kept aside and the library starts fresh instead of failing.
#[test]
fn r_prf_01_library_file_roundtrip() {
    let dir = tempfile::tempdir().expect("dir");
    let file = LibraryFile(dir.path().join("rules.json"));
    assert_eq!(file.load(), Library::default(), "no file yet");
    let mut lib = Library::default();
    let work = lib.add_group("Work");
    lib.add_rule(work, deny_host(0, "b.example"))
        .expect("added");
    lib.add_profile("Office", Mode::SilentAllow);
    file.save(&lib).expect("save");
    assert_eq!(file.load(), lib);
    std::fs::write(&file.0, "{ broken").expect("write");
    assert_eq!(file.load(), Library::default());
    let kept = dir.path().join("rules.json.damaged");
    assert_eq!(std::fs::read_to_string(kept).expect("kept"), "{ broken");
}

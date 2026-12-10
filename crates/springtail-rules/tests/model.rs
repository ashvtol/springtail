//! S3-T1: rule and flow types, JSON form (R-RULES-01, R-RULES-09 roundtrip).

use proptest::prelude::*;
use springtail_rules::model::*;
mod common;
use common::arb_ruleset;

/// R-RULES-01: a rule carries every field the spec lists, and the JSON form names them plainly.
#[test]
fn r_rules_01_rule_has_all_fields_in_json() {
    let rule = Rule {
        id: RuleId(7),
        action: Action::Deny,
        process: Process::Signed {
            signing_id: "com.apple.Safari".into(),
            team_id: Some("APPLE".into()),
        },
        direction: Direction::Out,
        remote: Remote::Domain("example.com".into()),
        ports: Ports::Range(8000, 8100),
        protocol: Protocol::Tcp,
        enabled: true,
        lifetime: Lifetime::Until(Timestamp(1_000)),
        note: Some("test".into()),
    };
    let json = serde_json::to_value(&rule).expect("serialize");
    for key in [
        "id",
        "action",
        "process",
        "direction",
        "remote",
        "ports",
        "protocol",
        "enabled",
        "lifetime",
        "note",
    ] {
        assert!(json.get(key).is_some(), "missing {key} in {json}");
    }
    assert_eq!(json["action"], "deny");
    assert_eq!(json["direction"], "out");
    assert_eq!(json["remote"]["domain"], "example.com");
}

/// R-RULES-01: every process, remote and port variant can be written and read back.
#[test]
fn r_rules_01_all_variants_parse() {
    let json = r#"{
        "rules": [
          {"id":1,"action":"allow","process":"any","direction":"both","remote":"any",
           "ports":"any","protocol":"any","enabled":true,"lifetime":"forever"},
          {"id":2,"action":"deny","process":{"path":"/usr/bin/curl"},"direction":"in",
           "remote":{"host":"api.example.com"},"ports":{"single":443},"protocol":"udp",
           "enabled":false,"lifetime":"until_app_quits","note":"n"},
          {"id":3,"action":"allow","process":{"group":"browsers"},"direction":"out",
           "remote":{"ip":"10.0.0.1"},"ports":{"range":[1,1024]},"protocol":"icmp",
           "enabled":true,"lifetime":{"until":5}},
          {"id":4,"action":"deny","process":{"signed":{"signing_id":"x"}},"direction":"out",
           "remote":{"cidr":"192.168.0.0/16"},"ports":"any","protocol":"tcp",
           "enabled":true,"lifetime":"forever"},
          {"id":5,"action":"deny","process":"any","direction":"out",
           "remote":"local_network","ports":"any","protocol":"any",
           "enabled":true,"lifetime":"forever"}
        ],
        "groups": {"browsers":[{"path":"/Applications/Firefox.app"}]}
    }"#;
    let set: Ruleset = serde_json::from_str(json).expect("parse");
    assert_eq!(set.rules.len(), 5);
    assert_eq!(set.rules[1].process, Process::Path("/usr/bin/curl".into()));
    assert_eq!(set.rules[2].ports, Ports::Range(1, 1024));
    assert_eq!(set.rules[4].remote, Remote::LocalNetwork);
    assert_eq!(set.groups["browsers"].len(), 1);
}

proptest! {
    /// R-RULES-09: serialising a ruleset to JSON and parsing it back gives the same ruleset.
    #[test]
    fn r_rules_09_json_roundtrip(set in arb_ruleset()) {
        let json = set.to_json().expect("serialize");
        let back = Ruleset::from_json(&json).expect("parse");
        prop_assert_eq!(back, set);
    }
}

proptest! {
    /// R-RULES-01: every rule field survives the short text form (used by the CLI and tests).
    #[test]
    fn r_rules_01_text_form_roundtrip(rule in common::arb_rule(5)) {
        let rule = Rule { note: None, ..rule };
        let text = springtail_rules::text::format_rule(&rule);
        prop_assert_eq!(springtail_rules::text::parse_rule(&text).expect(&text), rule);
    }
}

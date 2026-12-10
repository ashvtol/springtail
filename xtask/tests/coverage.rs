use std::path::PathBuf;
use xtask::coverage;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// R-FND-05: requirement IDs in Approved/Done specs without a matching test are reported.
#[test]
fn r_fnd_05_coverage_script_flags_missing_req() {
    let report = coverage::check(&fixtures().join("specs"), &[fixtures().join("code")]);
    assert_eq!(report.required, vec!["R-BAZ-10", "R-FOO-01", "R-FOO-02"]);
    assert_eq!(report.missing, vec!["R-FOO-02"]);
    assert!(report.render().contains("R-FOO-02"));
}

/// R-FND-05: a test only counts when the ID is a whole prefix segment (r_foo_1 must not cover R-FOO-10).
#[test]
fn r_fnd_05_id_match_is_exact() {
    assert!(coverage::test_covers("r_foo_10_thing", "R-FOO-10"));
    assert!(coverage::test_covers("r_foo_10", "R-FOO-10"));
    assert!(!coverage::test_covers("r_foo_100_thing", "R-FOO-10"));
    assert!(!coverage::test_covers("r_foo_1_thing", "R-FOO-10"));
}

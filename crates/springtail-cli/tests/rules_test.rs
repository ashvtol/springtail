//! S3-T9: `springtail rules test` checks a flow against a rules file from the command line.

use std::path::PathBuf;
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_springtail"))
        .args(args)
        .output()
        .expect("run springtail");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// R-RULES-02: the CLI prints the verdict and the rule that decided it.
#[test]
fn r_rules_02_cli_prints_verdict_and_rule() {
    let rules = fixture("rules.json");
    let (code, out, err) = run(&[
        "rules",
        "test",
        "--rules",
        rules.to_str().expect("path"),
        "--flow",
        "path=/usr/bin/curl host=api.example.com ip=93.184.216.34 port=443",
    ]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out.trim(),
        "deny (rule 2: 2 deny app=/usr/bin/curl remote=domain:example.com port=443 proto=any dir=out)"
    );
}

/// R-RULES-04: with no matching rule the CLI reports the mode's default.
#[test]
fn r_rules_04_cli_reports_mode_default() {
    let rules = fixture("rules.json");
    let path = rules.to_str().expect("path");
    let flow = "path=/bin/other ip=8.8.8.8 port=53 proto=udp";
    let (_, alert, _) = run(&["rules", "test", "--rules", path, "--flow", flow]);
    assert_eq!(alert.trim(), "ask (no rule matched: alert mode default)");
    let (_, silent, _) = run(&[
        "rules",
        "test",
        "--rules",
        path,
        "--flow",
        flow,
        "--mode",
        "silent-allow",
    ]);
    assert_eq!(
        silent.trim(),
        "allow (no rule matched: silent-allow mode default)"
    );
}

/// R-RULES-09 / R-RULES-11: an .lsrules file works as the rules file, and its
/// short-form denied lists act as a blocklist.
#[test]
fn r_rules_11_cli_lsrules_blocklist() {
    let rules = fixture("trackers.lsrules");
    let (code, out, err) = run(&[
        "rules",
        "test",
        "--rules",
        rules.to_str().expect("path"),
        "--flow",
        "path=/bin/a host=cdn.tracker.example ip=1.2.3.4 port=443",
    ]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(out.trim(), "deny (blocklist: Trackers)");
}

/// The CLI explains bad input and exits with status 2.
#[test]
fn r_rules_01_cli_rejects_bad_flow() {
    let rules = fixture("rules.json");
    let (code, _, err) = run(&[
        "rules",
        "test",
        "--rules",
        rules.to_str().expect("path"),
        "--flow",
        "path=/bin/a port=443",
    ]);
    assert_eq!(code, 2);
    assert!(err.contains("flow needs ip="), "{err}");
}

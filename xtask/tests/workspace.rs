use std::process::Command;

/// R-FND-01: the workspace contains every crate from IMPLEMENTATION_PLAN §2.
#[test]
fn r_fnd_01_workspace_members() {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
        .output()
        .expect("cargo metadata runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid json");
    let names: Vec<&str> = meta["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .filter_map(|p| p["name"].as_str())
        .collect();
    for want in [
        "springtail-core",
        "springtail-rules",
        "springtail-store",
        "springtail-ipc",
        "springtail-ffi",
        "springtail-ui",
        "springtail-cli",
    ] {
        assert!(
            names.contains(&want),
            "workspace is missing {want}; has {names:?}"
        );
    }
}

fn repo_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn repo_file(rel: &str) -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

/// R-FND-02: CI runs fmt, clippy -D warnings and nextest on Linux and macOS on every push.
#[test]
fn r_fnd_02_ci_runs_checks_on_linux_and_macos() {
    let ci = repo_file(".github/workflows/ci.yml");
    assert!(ci.contains("push:"), "CI must trigger on push");
    for needle in [
        "ubuntu-latest",
        "macos-",
        "cargo fmt --all --check",
        "-D warnings",
        "cargo nextest run",
    ] {
        assert!(ci.contains(needle), "CI workflow is missing `{needle}`");
    }
}

/// R-FND-06: the Sniffnet fork lives in vendor/sniffnet, pinned to v1.6.0, and CI runs its tests.
#[test]
fn r_fnd_06_sniffnet_fork_pinned_and_tested() {
    let manifest = repo_file("vendor/sniffnet/Cargo.toml");
    assert!(manifest.contains("name = \"sniffnet\""));
    assert!(
        manifest.contains("version = \"1.6.0\""),
        "fork must stay at v1.6.0"
    );
    let ci = repo_file(".github/workflows/ci.yml");
    assert!(
        ci.contains("working-directory: vendor/sniffnet"),
        "CI must run the fork's test suite"
    );
    // The nmap-derived services.txt isn't in this repo (licence), so CI fetches it from the
    // pinned upstream commit before building the fork.
    let upstream = repo_file("vendor/UPSTREAM.md");
    let pin = "92eeafe66747ee7e20247912891a5df01a442ddc";
    assert!(
        upstream.contains(pin),
        "UPSTREAM.md names the pinned commit"
    );
    assert!(
        ci.contains(&format!(
            "GyulyVGC/sniffnet/{pin}/resources/services/services.txt"
        )),
        "CI must restore services.txt from the pinned commit"
    );
}

/// R-FND-06: MaxMind's GeoLite2 databases aren't in this repo (their licence requires
/// deleting copies within 30 days of each update). CI gives the fork Springtail's DB-IP Lite
/// databases under the file names Sniffnet expects.
#[test]
fn r_fnd_06_no_geolite_databases_in_tree() {
    let root = repo_root();
    for name in ["GeoLite2-Country.mmdb", "GeoLite2-ASN.mmdb"] {
        assert!(
            !root
                .join("vendor/sniffnet/resources/DB")
                .join(name)
                .exists(),
            "{name} must not be in the tree"
        );
    }
    let geo = repo_file("crates/springtail-core/src/geo.rs");
    assert!(!geo.contains("GeoLite2-Country.mmdb") && !geo.contains("GeoLite2-ASN.mmdb"));
    let ci = repo_file(".github/workflows/ci.yml");
    for (ours, theirs) in [
        ("dbip-country-lite.mmdb", "GeoLite2-Country.mmdb"),
        ("dbip-asn-lite.mmdb", "GeoLite2-ASN.mmdb"),
    ] {
        assert!(
            ci.contains(&format!(
                "crates/springtail-core/data/geo/{ours} vendor/sniffnet/resources/DB/{theirs}"
            )),
            "CI must copy {ours} into the fork as {theirs}"
        );
    }
}

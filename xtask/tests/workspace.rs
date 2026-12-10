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

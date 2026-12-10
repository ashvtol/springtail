use std::process::Command;

/// R-CORE-01: springtail-core must not depend on iced, gpui or any UI crate.
#[test]
fn r_core_01_no_ui_deps() {
    let out = Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            "springtail-core",
            "-e",
            "normal,build",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo tree runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let tree = String::from_utf8_lossy(&out.stdout);
    let banned = [
        "iced",
        "gpui",
        "winit",
        "objc2-app-kit",
        "cocoa",
        "egui",
        "plotters",
        "rfd",
    ];
    let hits: Vec<&str> = tree
        .lines()
        .filter(|l| {
            let name = l.split_whitespace().next().unwrap_or("");
            banned.iter().any(|b| {
                name == *b
                    || name.starts_with(&format!("{b}-"))
                    || name.starts_with(&format!("{b}_"))
            })
        })
        .collect();
    assert!(
        hits.is_empty(),
        "UI crates in springtail-core's dependency tree: {hits:?}"
    );
}

//! R-UI-15: every control has a label VoiceOver can read.
//!
//! GPUI's test window drops AccessKit tree updates, so this reads the views' source: each
//! element chain that takes a click must also set `.aria_label(..)` (GPUI exposes an
//! element with an id, a role and a label to VoiceOver).
use std::path::Path;

/// The element chain around byte `at`: back to the `div()` that starts it, forward to the
/// next `div()` (where a child element starts).
fn chain(src: &str, at: usize) -> &str {
    let start = src[..at].rfind("div()").unwrap_or(0);
    let end = src[at..].find("div()").map_or(src.len(), |i| at + i);
    &src[start..end]
}

fn unlabelled(src: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for pat in [".on_click(", ".on_mouse_down("] {
        for (at, _) in src.match_indices(pat) {
            if !chain(src, at).contains(".aria_label(") {
                out.push(src[..at].lines().count());
            }
        }
    }
    out
}

#[test]
fn r_ui_15_controls_have_labels() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut missing = Vec::new();
    let mut checked = 0;
    for entry in walk(&root) {
        let src = std::fs::read_to_string(&entry).expect("read");
        checked += src.matches(".on_click(").count();
        for line in unlabelled(&src) {
            missing.push(format!(
                "{}:{line}",
                entry.strip_prefix(&root).expect("under src").display()
            ));
        }
    }
    assert!(checked > 10, "found the views");
    assert!(
        missing.is_empty(),
        "controls without .aria_label: {missing:#?}"
    );
}

#[test]
fn r_ui_15_checker_finds_missing_labels() {
    let bad = "div().id(\"x\").on_click(f).child(div().child(\"y\"))";
    let good = "div().id(\"x\").aria_label(\"X\").on_click(f).child(div())";
    assert_eq!(unlabelled(bad), [1]);
    assert!(unlabelled(good).is_empty());
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).expect("dir").flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
    out
}

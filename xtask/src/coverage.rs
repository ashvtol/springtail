//! Requirement coverage (R-FND-05).
//!
//! Every requirement ID (`R-AREA-NN`) in a spec whose status is `Approved` or `Done`
//! must be covered by at least one function whose name starts with the snake-case
//! form of the ID (`r_area_nn` followed by `_` or the end of the name).

use regex::Regex;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct Report {
    /// Requirement IDs from Approved/Done specs, sorted.
    pub required: Vec<String>,
    /// Required IDs with no covering test, sorted.
    pub missing: Vec<String>,
}

impl Report {
    pub fn render(&self) -> String {
        let mut out = String::new();
        let covered = self.required.len() - self.missing.len();
        let _ = writeln!(
            out,
            "requirement coverage: {covered}/{} covered",
            self.required.len()
        );
        for id in &self.missing {
            let _ = writeln!(
                out,
                "  MISSING {id} (expected a test named {}_…)",
                snake(id)
            );
        }
        out
    }
}

/// Snake-case form of a requirement ID: `R-CORE-07` → `r_core_07`.
pub fn snake(id: &str) -> String {
    id.to_ascii_lowercase().replace('-', "_")
}

/// True when the function name `test_name` covers requirement `id`.
pub fn test_covers(test_name: &str, id: &str) -> bool {
    let prefix = snake(id);
    match test_name.strip_prefix(&prefix) {
        Some(rest) => rest.is_empty() || rest.starts_with('_'),
        None => false,
    }
}

fn spec_is_active(text: &str) -> bool {
    text.lines()
        .find(|l| l.starts_with("Status:"))
        .map(|l| {
            let s = l.trim_start_matches("Status:").trim_start();
            s.starts_with("Approved") || s.starts_with("Done")
        })
        .unwrap_or(false)
}

fn files_with_ext(root: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            files_with_ext(&p, ext, out);
        } else if p.extension().is_some_and(|x| x == ext) {
            out.push(p);
        }
    }
}

pub fn required_ids(specs: &Path) -> BTreeSet<String> {
    let id_re = Regex::new(r"\*\*(R-[A-Z]+-\d+)\*\*").expect("static regex");
    let mut files = Vec::new();
    files_with_ext(specs, "md", &mut files);
    let mut ids = BTreeSet::new();
    for f in files {
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        if !spec_is_active(&text) {
            continue;
        }
        ids.extend(id_re.captures_iter(&text).map(|c| c[1].to_string()));
    }
    ids
}

pub fn test_names(code_roots: &[PathBuf]) -> BTreeSet<String> {
    let fn_re = Regex::new(r"(?m)^\s*(?:pub\s+)?(?:async\s+)?fn\s+(r_[a-z]+_\d+\w*)")
        .expect("static regex");
    let mut files = Vec::new();
    for r in code_roots {
        files_with_ext(r, "rs", &mut files);
    }
    let mut names = BTreeSet::new();
    for f in files {
        let Ok(text) = std::fs::read_to_string(&f) else {
            continue;
        };
        names.extend(fn_re.captures_iter(&text).map(|c| c[1].to_string()));
    }
    names
}

pub fn check(specs: &Path, code_roots: &[PathBuf]) -> Report {
    let required = required_ids(specs);
    let names = test_names(code_roots);
    let missing = required
        .iter()
        .filter(|id| !names.iter().any(|n| test_covers(n, id)))
        .cloned()
        .collect();
    Report {
        required: required.into_iter().collect(),
        missing,
    }
}

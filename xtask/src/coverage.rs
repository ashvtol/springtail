//! Requirement coverage (R-FND-05): stub, implemented in S0-T7.
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct Report {
    pub required: Vec<String>,
    pub missing: Vec<String>,
}

impl Report {
    pub fn render(&self) -> String {
        String::new()
    }
}

pub fn check(_specs: &Path, _code_roots: &[PathBuf]) -> Report {
    Report::default()
}

//! Repo tooling. `cargo run -p xtask -- req-coverage` checks requirement coverage (R-FND-05).

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("req-coverage") => {
            let root = workspace_root();
            let report = xtask::coverage::check(
                &root.join("specs"),
                &[root.join("crates"), root.join("xtask")],
            );
            print!("{}", report.render());
            if report.missing.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Some("gen-pcap") => {
            match xtask::pcap_fixtures::generate(&workspace_root().join("tests/fixtures/pcap")) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("gen-pcap failed: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("usage: cargo xtask <req-coverage|gen-pcap>");
            ExitCode::FAILURE
        }
    }
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(PathBuf::from)
        .unwrap_or_default()
}

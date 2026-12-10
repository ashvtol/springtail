//! springtail-rules: rule model, matcher and engine (spec 003). Pure Rust, no I/O.

pub mod analysis;
#[doc(hidden)]
pub mod bench_support;
pub mod compiled;
pub mod engine;
pub mod library;
pub mod lsrules;
pub mod matcher;
pub mod model;
pub mod sync;
pub mod text;

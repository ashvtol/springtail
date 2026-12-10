//! Network Monitor (spec 002). `view_model` is plain Rust and holds all behaviour;
//! `view` renders it with GPUI.

pub mod chart;
pub mod favourites;
pub mod fixtures;
pub mod history;
pub mod history_view;
pub mod inspector;
pub mod map;
pub mod map_view;
pub mod search;
pub mod search_field;
pub mod view;
pub mod view_model;

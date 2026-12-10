//! Springtail's GPUI app.
//!
//! Views render view models only (see specs/002 Design). Platform glue (status item,
//! system appearance, SF Symbols) sits behind traits so it can be faked in tests.

pub mod app;
pub mod theme;
pub mod control_center;
pub mod menus;
pub mod status_item;

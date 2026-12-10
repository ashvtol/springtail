//! Springtail's GPUI app.
//!
//! Views render view models only (see specs/002 Design). Platform glue (status item,
//! system appearance, SF Symbols) sits behind traits so it can be faked in tests.

pub mod app;
pub mod capture;
pub mod control_center;
pub mod desktop;
pub mod empty;
pub mod icons;
pub mod material;
pub mod menus;
pub mod monitor;
pub mod net;
pub mod rules;
pub mod status_item;
pub mod theme;
pub mod widgets;
pub mod window_state;

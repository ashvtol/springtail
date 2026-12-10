//! R-UI-03 / R-UI-06: the sidebar's backdrop material.
use springtail_ui::material::{Material, sidebar_material};

/// R-UI-03: with transparency allowed, the sidebar uses the system's translucent
/// sidebar material; with Reduce Transparency it is a solid colour.
#[test]
fn r_ui_03_sidebar_material() {
    assert_eq!(sidebar_material(true, false), Material::Vibrancy);
    assert_eq!(sidebar_material(false, false), Material::Solid);
}

/// R-UI-06: where the system has Liquid Glass (macOS 26 and later) the sidebar is glass;
/// Reduce Transparency still wins.
#[test]
fn r_ui_06_glass_where_available() {
    assert_eq!(sidebar_material(true, true), Material::Glass);
    assert_eq!(sidebar_material(false, true), Material::Solid);
}

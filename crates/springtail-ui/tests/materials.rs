//! R-UI-03 / R-UI-06: backdrop materials for the sidebar, toolbar and Control Center.
use springtail_ui::material::{
    Backdrop, Base, Glass, Material, Surface, backdrop_for, sidebar_material,
};

/// R-UI-03: with transparency allowed, surfaces use the system's translucent
/// materials; with Reduce Transparency they are solid colours.
#[test]
fn r_ui_03_sidebar_material() {
    assert_eq!(sidebar_material(true, false), Material::Vibrancy);
    assert_eq!(sidebar_material(false, false), Material::Solid);
    for s in Surface::ALL {
        assert_eq!(backdrop_for(s, Material::Solid), None, "{s:?} solid");
    }
}

/// R-UI-06: where the system has Liquid Glass (macOS 26 and later) the sidebar is glass;
/// Reduce Transparency still wins.
#[test]
fn r_ui_06_glass_where_available() {
    assert_eq!(sidebar_material(true, true), Material::Glass);
    assert_eq!(sidebar_material(false, true), Material::Solid);
    assert_eq!(
        backdrop_for(Surface::Sidebar, Material::Glass),
        Some(Backdrop {
            base: Some(Base::Sidebar),
            glass: Some(Glass {
                inset: 8.,
                radius: 12.
            })
        })
    );
    assert_eq!(
        backdrop_for(Surface::Sidebar, Material::Vibrancy),
        Some(Backdrop {
            base: Some(Base::Sidebar),
            glass: None
        })
    );
}

/// R-UI-06: the toolbar has the title-bar material; on macOS 26 its buttons sit in a
/// glass capsule, and on macOS 15 they have none.
#[test]
fn r_ui_06_toolbar_glass() {
    let bar = Backdrop {
        base: Some(Base::Titlebar),
        glass: None,
    };
    assert_eq!(
        backdrop_for(Surface::Toolbar, Material::Vibrancy),
        Some(bar)
    );
    assert_eq!(backdrop_for(Surface::Toolbar, Material::Glass), Some(bar));
    assert_eq!(
        backdrop_for(Surface::ToolbarButtons, Material::Vibrancy),
        None
    );
    let capsule = backdrop_for(Surface::ToolbarButtons, Material::Glass).expect("capsule");
    assert_eq!(
        capsule.base, None,
        "glass over the title bar, no second material"
    );
    assert_eq!(
        capsule.glass,
        Some(Glass {
            inset: 0.,
            radius: 15.
        })
    );
}

/// R-UI-06: the Control Center panel (popover or detached) is popover material,
/// with glass over it on macOS 26.
#[test]
fn r_ui_06_control_center_glass() {
    assert_eq!(
        backdrop_for(Surface::Panel, Material::Vibrancy),
        Some(Backdrop {
            base: Some(Base::Popover),
            glass: None
        })
    );
    assert_eq!(
        backdrop_for(Surface::Panel, Material::Glass),
        Some(Backdrop {
            base: Some(Base::Popover),
            glass: Some(Glass {
                inset: 0.,
                radius: 0.
            })
        })
    );
}

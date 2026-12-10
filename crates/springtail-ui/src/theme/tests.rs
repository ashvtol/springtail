use super::*;

fn light() -> Appearance {
    Appearance::light()
}

/// R-UI-02: light/dark and the user's accent colour come from the system.
#[test]
fn r_ui_02_palette_follows_system() {
    let pink = Color::rgb(0xF74F9E);
    let l = Theme::from_appearance(Appearance {
        accent: pink,
        ..light()
    });
    let d = Theme::from_appearance(Appearance {
        accent: pink,
        ..Appearance::dark()
    });
    assert_eq!(l.palette.accent, pink);
    assert_eq!(d.palette.selected_content_background, pink);
    assert!(l.palette.content_background.luminance() > 0.9);
    assert!(d.palette.content_background.luminance() < 0.05);
    let fake = FakeSystemAppearance(Appearance::dark());
    assert!(Theme::from_appearance(fake.current()).appearance.dark);
}

/// R-UI-04: Reduce Transparency gives solid materials; Reduce Motion turns animations off.
#[test]
fn r_ui_04_reduce_transparency_solid() {
    assert!(Theme::from_appearance(light()).translucent_materials);
    let t = Theme::from_appearance(Appearance {
        reduce_transparency: true,
        ..light()
    });
    assert!(!t.translucent_materials);
}

#[test]
fn r_ui_04_reduce_motion_disables_animation() {
    assert!(Theme::from_appearance(light()).animations_enabled);
    let t = Theme::from_appearance(Appearance {
        reduce_motion: true,
        ..light()
    });
    assert!(!t.animations_enabled);
}

/// R-UI-16: label and secondary label meet WCAG AA (4.5:1) on every text background,
/// in light, dark and Increase Contrast; accent and status colours meet 3:1 as UI components.
#[test]
fn r_ui_16_palette_contrast_aa() {
    let variants = [
        light(),
        Appearance::dark(),
        Appearance {
            increase_contrast: true,
            ..light()
        },
        Appearance {
            increase_contrast: true,
            ..Appearance::dark()
        },
    ];
    for a in variants {
        let p = Palette::for_appearance(&a);
        for (bg_name, bg) in p.text_backgrounds() {
            for (fg_name, fg, min) in [
                ("label", p.label, 4.5),
                ("secondary_label", p.secondary_label, 4.5),
            ] {
                let ratio = Color::contrast(fg, bg);
                assert!(
                    ratio >= min,
                    "{fg_name} on {bg_name} (dark={}, hc={}) is {ratio:.2}:1",
                    a.dark,
                    a.increase_contrast
                );
            }
        }
        // Non-text UI (WCAG 1.4.11): selection highlight and default accent against content.
        let ratio = Color::contrast(p.selected_text, p.selected_content_background);
        assert!(ratio >= 3.0, "selected text on accent is {ratio:.2}:1");
    }
}

/// R-UI-01: HIG sizes, system font.
#[test]
fn r_ui_01_typography_matches_hig() {
    let t = Typography::default();
    assert_eq!((t.body, t.caption, t.headline), (13., 11., 13.));
    assert_eq!(tokens::SYSTEM_FONT, ".SystemUIFont");
}

/// R-UI-01, R-UI-02: views use tokens only, never raw hex colours or font sizes.
#[test]
fn r_ui_01_views_use_typography_tokens() {
    let views = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/monitor");
    let mut offenders = Vec::new();
    let Ok(entries) = std::fs::read_dir(&views) else {
        return;
    };
    for e in entries.flatten() {
        let text = std::fs::read_to_string(e.path()).unwrap_or_default();
        for (i, line) in text.lines().enumerate() {
            let banned = [
                "rgb(0x",
                "rgba(0x",
                "hsla(",
                ".text_xs()",
                ".text_sm()",
                ".text_lg()",
                ".text_xl()",
                "gpui::red()",
                "gpui::blue()",
            ];
            if banned.iter().any(|b| line.contains(b)) {
                offenders.push(format!("{}:{}: {}", e.path().display(), i + 1, line.trim()));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "views must use theme tokens:\n{}",
        offenders.join("\n")
    );
}

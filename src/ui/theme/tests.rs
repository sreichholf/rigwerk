use eframe::egui;
use egui::Color32;

use super::{
    control_face, dash_colour, focus_ring, font, hex, hover_cursor, led_colour, palette,
    path_colour_names, row_fill, type_size, Face, Palette, TypeRole, DARK, FOCUS_RING_RADIUS,
    FOCUS_RING_WIDTH, LIGHT,
};

fn channel(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(color: Color32) -> f64 {
    0.2126 * channel(color.r()) + 0.7152 * channel(color.g()) + 0.0722 * channel(color.b())
}

/// WCAG 2 contrast ratio.
fn contrast(foreground: Color32, background: Color32) -> f64 {
    let lighter = luminance(foreground).max(luminance(background));
    let darker = luminance(foreground).min(luminance(background));
    (lighter + 0.05) / (darker + 0.05)
}

#[test]
fn quiet_text_reads_on_a_panel_and_stays_quieter_than_body_text() {
    for (theme, p) in palettes() {
        let on_strip = contrast(p.text3, p.strip);
        assert!(
            on_strip >= 4.5,
            "{theme}: text3 on strip is {on_strip:.3}:1, below WCAG AA 4.5:1"
        );
        let on_slot = contrast(p.text3, p.slot);
        assert!(
            on_slot >= 4.5,
            "{theme}: text3 on slot is {on_slot:.3}:1, below WCAG AA 4.5:1"
        );
        assert!(
            on_strip < contrast(p.text2, p.strip),
            "{theme}: text3 stays quieter than text2"
        );
        assert!(
            contrast(p.text2, p.strip) < contrast(p.text, p.strip),
            "{theme}: text2 stays quieter than text"
        );
    }

    // That blue-grey on the dark strip is below 4.5.
    let previous = Color32::from_rgb(89, 102, 122);
    assert!(contrast(previous, DARK.strip) < 4.5);
}

#[test]
fn every_token_is_the_value_the_spec_prints() {
    let tokens: [(&str, Color32, u32, Color32, u32); 23] = [
        ("bg", DARK.bg, 0x171819, LIGHT.bg, 0xecebe7),
        ("bar", DARK.bar, 0x101112, LIGHT.bar, 0xf6f5f0),
        ("strip", DARK.strip, 0x202224, LIGHT.strip, 0xfcfbf7),
        ("slot", DARK.slot, 0x292c2e, LIGHT.slot, 0xefeee9),
        ("well", DARK.well, 0x121415, LIGHT.well, 0xe3e3de),
        (
            "floor_low",
            DARK.floor_low,
            0x0d0f10,
            LIGHT.floor_low,
            0xd9dad5,
        ),
        ("sheet", DARK.sheet, 0x242729, LIGHT.sheet, 0xfdfcf8),
        ("line", DARK.line, 0x35393b, LIGHT.line, 0xd7d8d2),
        ("line2", DARK.line2, 0x474d50, LIGHT.line2, 0xc1c4bd),
        ("shadow", DARK.shadow, 0x090b0c, LIGHT.shadow, 0xbfc2bb),
        ("text", DARK.text, 0xf0e9dc, LIGHT.text, 0x242625),
        ("text2", DARK.text2, 0xb9b8b2, LIGHT.text2, 0x535953),
        ("text3", DARK.text3, 0xa19f97, LIGHT.text3, 0x646c64),
        ("led_off", DARK.led_off, 0x858780, LIGHT.led_off, 0x7c847b),
        ("accent", DARK.accent, 0xd79459, LIGHT.accent, 0xa35c28),
        (
            "accent_text",
            DARK.accent_text,
            0xefb77d,
            LIGHT.accent_text,
            0x8c4a0b,
        ),
        (
            "accent_bg",
            DARK.accent_bg,
            0x392d23,
            LIGHT.accent_bg,
            0xf3e5d4,
        ),
        ("warn", DARK.warn, 0xffd45e, LIGHT.warn, 0x7d5400),
        ("error", DARK.error, 0xff6350, LIGHT.error, 0xd23f2c),
        (
            "error_text",
            DARK.error_text,
            0xff8871,
            LIGHT.error_text,
            0xb52f1e,
        ),
        ("ok_text", DARK.ok_text, 0xb2cc8e, LIGHT.ok_text, 0x526f36),
        ("meter", DARK.meter, 0xded4c2, LIGHT.meter, 0x4a4b46),
        (
            "meter_hot",
            DARK.meter_hot,
            0xffd45e,
            LIGHT.meter_hot,
            0x7d5400,
        ),
    ];
    for (name, dark, dark_hex, light, light_hex) in tokens {
        assert_eq!(dark, hex(dark_hex), "dark `{name}`");
        assert_eq!(light, hex(light_hex), "light `{name}`");
    }
    let paths = [
        ("Blue", 0x7fb2d6, 0x3f7fae),
        ("Violet", 0xc49bd8, 0x8d5bb0),
        ("Green", 0x9cc48a, 0x5f8f4a),
        ("Rose", 0xe39aa6, 0xb5566a),
    ];
    assert_eq!(paths.len(), DARK.path.len());
    for (index, (name, dark, light)) in paths.into_iter().enumerate() {
        assert_eq!(DARK.path[index], hex(dark), "dark path `{name}`");
        assert_eq!(LIGHT.path[index], hex(light), "light path `{name}`");
    }
    assert_eq!(path_colour_names(), paths.map(|(name, _, _)| name));
}

#[test]
fn a_control_face_lights_its_border_and_keeps_its_fill() {
    let p = &DARK;
    assert_eq!(
        control_face(p, false, false, false, p.slot, p.text),
        (p.slot, p.line2, p.text)
    );
    assert_eq!(
        control_face(p, false, true, false, p.slot, p.text),
        (p.slot, p.accent, p.text)
    );
    assert_eq!(
        control_face(p, false, true, true, p.slot, p.text),
        (p.accent_bg, p.accent, p.text)
    );
    assert_eq!(
        control_face(p, true, false, false, p.slot, p.text2),
        (p.accent_bg, p.accent, p.accent_text)
    );
    assert_eq!(
        control_face(p, true, true, false, p.slot, p.text2),
        (p.accent_bg, p.accent_text, p.accent_text)
    );
    assert_eq!(row_fill(p, false, false), p.slot);
    assert_eq!(row_fill(p, false, true), p.line);
    assert_eq!(row_fill(p, true, true), p.accent_bg);
    assert_eq!(dash_colour(p, true, false), p.line2);
    assert_eq!(dash_colour(p, true, true), p.accent);
    assert_eq!(dash_colour(p, false, true), p.line2);
    assert_eq!(led_colour(p, false, false), p.led_off);
    assert_eq!(led_colour(p, false, true), p.text2);
    assert_eq!(led_colour(p, true, false), p.accent);
    assert_eq!(led_colour(p, true, true), p.accent_text);
}

#[test]
fn the_focus_ring_geometry_is_the_control_spec() {
    assert_eq!(FOCUS_RING_RADIUS, 4);
    assert_eq!(FOCUS_RING_WIDTH, 1.5);
    let ring = focus_ring(&DARK);
    assert_eq!(ring.width, FOCUS_RING_WIDTH);
    assert_eq!(ring.color, DARK.accent);
}

#[test]
fn the_floor_group_labels_read_on_the_floor() {
    for (theme, p) in palettes() {
        for (surface, colour) in [("well", p.well), ("floor_low", p.floor_low)] {
            let ratio = contrast(p.text2, colour);
            assert!(ratio >= 4.5, "{theme}: text2 on {surface} is {ratio:.2}:1");
        }
    }
}

fn palettes() -> [(&'static str, &'static Palette); 2] {
    [("dark", &DARK), ("light", &LIGHT)]
}

/// Every token against every surface must reach `minimum`.  Failures are
/// collected, so one run lists them all.
fn check_pairs(
    theme: &str,
    tokens: &[(&str, Color32)],
    surfaces: &[(&str, Color32)],
    minimum: f64,
    failures: &mut Vec<String>,
) {
    for (token, colour) in tokens {
        for (surface, background) in surfaces {
            let ratio = contrast(*colour, *background);
            if ratio < minimum {
                failures.push(format!(
                    "{theme}: {token} on {surface} is {ratio:.2}:1, below {minimum}:1"
                ));
            }
        }
    }
}

#[test]
fn text_tokens_read_on_every_text_surface() {
    let mut failures = Vec::new();
    for (theme, p) in palettes() {
        let text = [
            ("text", p.text),
            ("text2", p.text2),
            ("text3", p.text3),
            ("accent_text", p.accent_text),
            ("warn", p.warn),
            ("error_text", p.error_text),
            ("ok_text", p.ok_text),
        ];
        let surfaces = [
            ("bg", p.bg),
            ("bar", p.bar),
            ("strip", p.strip),
            ("sheet", p.sheet),
            ("slot", p.slot),
        ];
        check_pairs(theme, &text, &surfaces, 4.5, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn state_colours_stand_out_on_strips_and_slots() {
    let mut failures = Vec::new();
    for (theme, p) in palettes() {
        let mut states = vec![
            ("accent", p.accent),
            ("led_off", p.led_off),
            ("meter", p.meter),
            ("meter_hot", p.meter_hot),
            ("warn", p.warn),
        ];
        states.extend(
            ["path 1", "path 2", "path 3", "path 4"]
                .into_iter()
                .zip(p.path),
        );
        let surfaces = [("strip", p.strip), ("slot", p.slot)];
        check_pairs(theme, &states, &surfaces, 3.0, &mut failures);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn meter_hot_is_warn_and_no_two_paths_share_a_colour() {
    for (theme, p) in palettes() {
        assert_eq!(p.meter_hot, p.warn, "{theme}");
        for (i, a) in p.path.iter().enumerate() {
            for b in &p.path[i + 1..] {
                assert_ne!(a, b, "{theme}: two paths share a colour");
            }
        }
    }
}

/// The word a path colour reads as, from its own channels: the channel it
/// carries most names it, and a blue with more red than green is the violet.
fn path_colour_name(colour: Color32) -> &'static str {
    let (r, g, b) = (colour.r(), colour.g(), colour.b());
    if g > r && g > b {
        "Green"
    } else if r > b {
        "Rose"
    } else if r > g {
        "Violet"
    } else {
        "Blue"
    }
}

#[test]
fn every_path_colour_has_its_name_in_order() {
    for (theme, p) in palettes() {
        assert_eq!(path_colour_names().len(), p.path.len(), "{theme}");
        for (index, colour) in p.path.iter().enumerate() {
            assert_eq!(
                path_colour_name(*colour),
                path_colour_names()[index],
                "{theme}: path colour {index} reads as the wrong name"
            );
        }
    }
}

#[test]
fn the_type_scale_is_the_spec() {
    let scale = [
        (TypeRole::Micro, 10.0),
        (TypeRole::GridHeader, 11.0),
        (TypeRole::Secondary, 12.0),
        (TypeRole::Body, 13.0),
        (TypeRole::Control, 14.0),
        (TypeRole::Title, 15.0),
        (TypeRole::Heading, 18.0),
        (TypeRole::TunerString, 22.0),
        (TypeRole::Display, 32.0),
        (TypeRole::TunerCents, 44.0),
        (TypeRole::TunerNote, 104.0),
    ];
    for (role, size) in scale {
        assert_eq!(type_size(role), size, "{role:?}");
    }
}

#[test]
fn egui_text_styles_follow_the_type_scale() {
    use super::configure_style;
    let ctx = egui::Context::default();
    configure_style(&ctx);
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let style = ctx.style_of(theme);
        assert_eq!(
            style.text_styles[&egui::TextStyle::Button].size,
            type_size(TypeRole::Control),
            "{theme:?}: bare buttons and combos must match segmented / outline controls"
        );
        assert_eq!(
            style.text_styles[&egui::TextStyle::Body].size,
            type_size(TypeRole::Body),
            "{theme:?}"
        );
        assert_eq!(
            style.text_styles[&egui::TextStyle::Small].size,
            type_size(TypeRole::Secondary),
            "{theme:?}"
        );
        assert_eq!(
            style.text_styles[&egui::TextStyle::Heading].size,
            type_size(TypeRole::Heading),
            "{theme:?}"
        );
        assert_eq!(
            style.text_styles[&egui::TextStyle::Monospace].size,
            type_size(TypeRole::Secondary),
            "{theme:?}"
        );
    }
}

#[test]
fn font_names_the_bundled_family() {
    let id = font(Face::MonoMedium, TypeRole::Secondary);
    assert_eq!(id.size, 12.0);
    assert_eq!(id.family, egui::FontFamily::Name("mono-medium".into()));
    assert_eq!(
        font(Face::SansSemibold, TypeRole::Heading).family,
        egui::FontFamily::Name("sans-semibold".into())
    );
}

#[test]
fn a_click_is_a_hand_and_a_plain_drag_is_not() {
    assert_eq!(
        hover_cursor(egui::Sense::click(), true),
        Some(egui::CursorIcon::PointingHand)
    );
    assert_eq!(
        hover_cursor(egui::Sense::click_and_drag(), true),
        Some(egui::CursorIcon::PointingHand)
    );
    assert_eq!(hover_cursor(egui::Sense::drag(), true), None);
    assert_eq!(hover_cursor(egui::Sense::hover(), true), None);
    assert_eq!(hover_cursor(egui::Sense::click(), false), None);
    // A click target that takes no focus (the sheet blocker, the scrim) is
    // not a control.
    assert_eq!(hover_cursor(egui::Sense::CLICK, true), None);
}

#[test]
fn palette_follows_the_theme() {
    let ctx = egui::Context::default();
    ctx.set_theme(egui::Theme::Light);
    assert_eq!(palette(&ctx), &LIGHT);
    ctx.set_theme(egui::Theme::Dark);
    assert_eq!(palette(&ctx), &DARK);
}

#[test]
fn hardware_controls_meet_the_non_text_contrast() {
    use super::pedal_material as material;

    // Letters on a cap are text.
    let letter = contrast(material::CREAM_INK, material::FADER_GRIP);
    assert!(letter >= 4.5, "cream on the grip is {letter:.2}:1");
    for (theme, p) in palettes() {
        // A cap's rim is its edge on whatever panel it sits on.
        for (surface, colour) in [
            ("bg", p.bg),
            ("strip", p.strip),
            ("slot", p.slot),
            ("sheet", p.sheet),
        ] {
            let rim = contrast(material::SWITCH_RIM, colour);
            assert!(rim >= 3.0, "{theme}: cap rim on {surface} is {rim:.2}:1");
        }
        let lamp = contrast(p.accent, material::INK);
        assert!(
            lamp >= 3.0,
            "{theme}: a lit lamp against a dark one is {lamp:.2}:1"
        );
        let level = contrast(p.text3, p.shadow);
        assert!(
            level >= 3.0,
            "{theme}: the level line in its slot is {level:.2}:1"
        );
        let meter = contrast(p.meter, p.well);
        assert!(
            meter >= 3.0,
            "{theme}: the meter on its track is {meter:.2}:1"
        );
    }
}

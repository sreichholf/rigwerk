use std::sync::Arc;

use eframe::egui;
use egui::epaint::text::{FontDefinitions, Fonts, TextOptions};
use egui::{FontFamily, FontId};

use super::{definitions, Face};

const IN_EVERY_FACE: &str = "AZaz09 −·±≈Ø∞…‹›×°µ–—“”";
const ARROWS: &str = "→←↑↓";
const UI_CHARACTERS: &str = "AZaz09 −·→←↑↓±≈Ø∞…‹›×°µ–—“”⇧▴▾";

fn fonts(definitions: FontDefinitions) -> Fonts {
    Fonts::new(TextOptions::default(), definitions)
}

#[test]
fn a_family_is_built_once_and_keeps_its_name() {
    for face in Face::ALL {
        let first = face.family();
        let second = face.family();
        let (FontFamily::Name(first), FontFamily::Name(second)) = (first, second) else {
            panic!("{} is not a named family", face.name());
        };
        assert_eq!(&*first, face.name());
        assert!(Arc::ptr_eq(&first, &second), "{} was rebuilt", face.name());
    }
}

#[test]
fn every_face_is_a_named_family_led_by_its_own_data() {
    let defs = definitions();
    for face in Face::ALL {
        let chain = &defs.families[&face.family()];
        assert_eq!(chain[0], face.data_key(), "{}", face.name());
        assert!(defs.font_data.contains_key(face.data_key()));
        assert!(chain.len() > 1, "{} has no fallback", face.name());
    }
    assert_eq!(
        defs.families[&FontFamily::Proportional],
        defs.families[&Face::Sans.family()]
    );
    assert_eq!(
        defs.families[&FontFamily::Monospace],
        defs.families[&Face::Mono.family()]
    );
}

#[test]
fn egui_default_fonts_stay_as_fallbacks() {
    let defaults = FontDefinitions::default();
    let defs = definitions();
    for (family, face) in [
        (FontFamily::Proportional, Face::Sans),
        (FontFamily::Monospace, Face::Mono),
    ] {
        let chain = &defs.families[&face.family()];
        for name in &defaults.families[&family] {
            assert!(chain.contains(name), "{} lost {name}", face.name());
        }
    }
}

#[test]
fn each_face_draws_letters_numbers_and_punctuation_itself() {
    for face in Face::ALL {
        let mut only = FontDefinitions::empty();
        only.font_data.insert(
            face.data_key().to_owned(),
            definitions().font_data[face.data_key()].clone(),
        );
        only.families
            .insert(FontFamily::Proportional, vec![face.data_key().to_owned()]);
        let mut fonts = fonts(only);
        let id = FontId::proportional(13.0);
        for c in IN_EVERY_FACE.chars().chain(if face.is_mono() {
            ARROWS.chars()
        } else {
            "".chars()
        }) {
            assert!(fonts.has_glyph(&id, c), "{} has no {c:?}", face.name());
        }
    }
}

#[test]
fn every_family_draws_all_ui_characters_with_its_fallbacks() {
    let mut fonts = fonts(definitions());
    for face in Face::ALL {
        let id = FontId::new(13.0, face.family());
        assert!(
            fonts.has_glyphs(&id, UI_CHARACTERS),
            "{} cannot draw {UI_CHARACTERS}",
            face.name()
        );
    }
}

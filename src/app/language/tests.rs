use std::collections::{BTreeMap, BTreeSet};

use super::{catalogue_entries, LOCALES};

#[test]
fn a_tag_takes_its_language() {
    assert_eq!(super::supported("de"), Some("de"));
    assert_eq!(super::supported("de-AT"), Some("de"));
    assert_eq!(super::supported("es-419"), Some("es"));
    assert_eq!(super::supported("en_US"), Some("en"));
    assert_eq!(super::supported("fr"), None);
    assert_eq!(super::supported(""), None);
}

#[test]
fn a_saved_choice_wins_over_the_platform() {
    assert_eq!(
        super::selection(Some("de"), None, Some("es")),
        ("de", Some("de"))
    );
    assert_eq!(super::selection(None, None, Some("de-AT")), ("de", None));
    assert_eq!(super::selection(None, None, Some("fr")), ("en", None));
    assert_eq!(super::selection(None, None, None), ("en", None));
    // An unreadable value follows the platform and is not stored as a choice.
    assert_eq!(super::selection(Some("fr"), None, Some("de")), ("de", None));
}

#[test]
fn a_run_override_changes_the_run_not_the_choice() {
    assert_eq!(
        super::selection(Some("de"), Some("es"), Some("en")),
        ("es", Some("de"))
    );
    assert_eq!(super::selection(None, Some("de"), Some("es")), ("de", None));
}

#[test]
fn every_language_is_named_in_itself() {
    for locale in LOCALES {
        let name = super::native_name(locale);
        assert!(!name.is_empty());
        if locale != "en" {
            assert_ne!(name, "English", "{locale} falls back to English");
        }
    }
    assert_eq!(super::native_name("de"), "Deutsch");
    assert_eq!(super::native_name("es"), "Español");
}

#[test]
fn a_catalogue_entry_is_read_in_each_language() {
    assert_eq!(t!("setup.appearance.language", locale = "en"), "Language");
    assert_eq!(t!("setup.appearance.language", locale = "de"), "Sprache");
    assert_eq!(t!("setup.appearance.language", locale = "es"), "Idioma");
}

#[test]
fn every_entry_has_every_shipped_language() {
    let mut missing = Vec::new();
    for (file, key, texts) in catalogue_entries() {
        for locale in LOCALES {
            if texts.get(locale).is_none_or(|text| text.trim().is_empty()) {
                missing.push(format!("{file}: {key} has no {locale}"));
            }
        }
        for locale in texts.keys() {
            if !LOCALES.contains(&locale.as_str()) {
                missing.push(format!(
                    "{file}: {key} names {locale}, which is not shipped"
                ));
            }
        }
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}

#[test]
fn every_entry_names_the_same_placeholders_in_each_language() {
    fn placeholders(text: &str) -> BTreeSet<&str> {
        let mut names = BTreeSet::new();
        let mut rest = text;
        while let Some(start) = rest.find("%{") {
            let after = &rest[start + 2..];
            let Some(end) = after.find('}') else {
                break;
            };
            names.insert(&after[..end]);
            rest = &after[end + 1..];
        }
        names
    }

    let mut wrong = Vec::new();
    for (file, key, texts) in catalogue_entries() {
        let en = placeholders(texts.get("en").map(String::as_str).unwrap_or_default());
        for locale in LOCALES {
            if locale == "en" {
                continue;
            }
            let names = placeholders(texts.get(locale).map(String::as_str).unwrap_or_default());
            if names != en {
                wrong.push(format!(
                    "{file}: {key}.{locale} names {names:?}, en names {en:?}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_key_is_written_once() {
    let mut seen = BTreeMap::new();
    let mut twice = Vec::new();
    for (file, key, _) in catalogue_entries() {
        if let Some(first) = seen.insert(key.clone(), file.clone()) {
            twice.push(format!("{key} in {first} and {file}"));
        }
    }
    assert!(twice.is_empty(), "{}", twice.join("\n"));
}

#[test]
fn a_translation_is_written_once() {
    let mut by_triple: std::collections::BTreeMap<(String, String, String), Vec<String>> =
        std::collections::BTreeMap::new();
    for (_, key, texts) in catalogue_entries() {
        let triple = (
            texts.get("en").cloned().unwrap_or_default(),
            texts.get("de").cloned().unwrap_or_default(),
            texts.get("es").cloned().unwrap_or_default(),
        );
        by_triple.entry(triple).or_default().push(key);
    }
    let repeated: Vec<String> = by_triple
        .values()
        .filter(|keys| keys.len() > 1)
        .map(|keys| keys.join(", "))
        .collect();
    assert!(
        repeated.is_empty(),
        "one translation under more than one key:\n{}",
        repeated.join("\n")
    );
}

#[test]
fn a_key_names_its_place() {
    for (file, key, _) in catalogue_entries() {
        assert!(
            key.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_')),
            "{file}: {key} is not a dotted lowercase key"
        );
        assert!(
            key.starts_with("common.") || key.matches('.').count() >= 2,
            "{file}: {key} is not <area>.<place>.<thing> or common.<word>"
        );
        assert!(
            !key.starts_with('.') && !key.ends_with('.') && !key.contains(".."),
            "{file}: {key} has an empty part"
        );
    }
}

//! The interface language.  `rust-i18n` holds the catalogue; this module
//! picks the catalogue a saved choice names.
//!
//! A language is never named in the current language: a person who cannot
//! read the screen still has to find their own in the list.

use crate::app::RigWerkApp;

/// The catalogues this build ships.  English is the fallback.
pub(crate) const LOCALES: [&str; 3] = ["en", "de", "es"];

/// The language's own name, for the picker.
pub(crate) fn native_name(locale: &str) -> &'static str {
    match locale {
        "de" => "Deutsch",
        "es" => "Español",
        _ => "English",
    }
}

/// The catalogue a saved or reported tag names.  `de-AT` and `es-419`
/// take their language; a tag this build does not ship has none.
pub(crate) fn supported(tag: &str) -> Option<&'static str> {
    let language = tag.split(['-', '_']).next().unwrap_or("");
    LOCALES.into_iter().find(|locale| *locale == language)
}

/// The locale this run reads, and the choice to store.  A run override
/// changes only the first, and the platform fallback is not a choice: a
/// later language change on the platform must still be followed.
pub(crate) fn selection(
    preferred: Option<&str>,
    run: Option<&'static str>,
    system: Option<&str>,
) -> (&'static str, Option<&'static str>) {
    let choice = preferred.and_then(supported);
    let locale = run
        .or(choice)
        .or_else(|| system.and_then(supported))
        .unwrap_or("en");
    (locale, choice)
}

/// Tests always read English, so a machine's locale cannot change what a
/// test sees.
#[cfg(not(test))]
pub(crate) fn system_locale() -> Option<String> {
    sys_locale::get_locale()
}

#[cfg(test)]
pub(crate) fn system_locale() -> Option<String> {
    None
}

/// `RIGWERK_LANG` picks the language for one run and is not saved, the way
/// the other screenshot overrides work.  Tests ignore it.
#[cfg(not(test))]
pub(crate) fn run_override() -> Option<&'static str> {
    supported(&std::env::var("RIGWERK_LANG").ok()?)
}

#[cfg(test)]
pub(crate) fn run_override() -> Option<&'static str> {
    None
}

/// Redirects the `t!` lookups that follow.  `apply_preferences` calls it
/// before the first frame is drawn.
pub(crate) fn apply(locale: &str) {
    rust_i18n::set_locale(locale);
}

impl RigWerkApp {
    pub(crate) fn set_language(&mut self, locale: &'static str) {
        self.language = locale;
        self.language_choice = Some(locale);
        apply(locale);
    }
}

/// Every key in `locales/`, as `(file, key, locale -> text)`.  One file per
/// language; a duplicate key in a file fails here, before YAML can collapse
/// it.
#[cfg(test)]
pub(crate) fn catalogue_entries(
) -> Vec<(String, String, std::collections::BTreeMap<String, String>)> {
    use std::collections::{BTreeMap, BTreeSet};

    fn field<'a>(map: &'a serde_yaml::Mapping, key: &str) -> Option<&'a serde_yaml::Value> {
        map.iter()
            .find(|(name, _)| name.as_str() == Some(key))
            .map(|(_, value)| value)
    }

    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
    let mut by_locale = Vec::new();
    for locale in LOCALES {
        let name = format!("{locale}.yml");
        let text = std::fs::read_to_string(dir.join(&name))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        let mut seen = BTreeSet::new();
        for line in text.lines() {
            let Some((key, _)) = line.split_once(':') else {
                continue;
            };
            if key.is_empty()
                || key.starts_with(' ')
                || key.starts_with('#')
                || key.starts_with('_')
            {
                continue;
            }
            assert!(seen.insert(key), "{name}: {key} is written twice");
        }
        let root: serde_yaml::Value = serde_yaml::from_str(&text)
            .unwrap_or_else(|error| panic!("{name} does not parse: {error}"));
        let root = root.as_mapping().expect("the catalogue is a mapping");
        assert_eq!(
            field(root, "_version").and_then(|value| value.as_u64()),
            Some(1),
            "{name} is not a version 1 catalogue"
        );
        let mut entries = BTreeMap::new();
        for (key, value) in root {
            let key = key.as_str().expect("a key is a string");
            if key == "_version" {
                continue;
            }
            let value = value
                .as_str()
                .unwrap_or_else(|| panic!("{name}: {key} is not a string"));
            entries.insert(key.to_owned(), value.to_owned());
        }
        by_locale.push((locale, entries));
    }

    let mut keys = BTreeSet::new();
    for (_, entries) in &by_locale {
        keys.extend(entries.keys().cloned());
    }
    let mut out = Vec::new();
    for key in keys {
        let mut texts = BTreeMap::new();
        for (locale, entries) in &by_locale {
            if let Some(text) = entries.get(&key) {
                texts.insert((*locale).to_owned(), text.clone());
            }
        }
        out.push(("en.yml".to_owned(), key, texts));
    }
    out
}

#[cfg(test)]
mod tests;

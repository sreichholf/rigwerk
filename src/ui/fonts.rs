//! Bundled Barlow (`assets/fonts`, SIL OFL) for the sans faces and IBM
//! Plex Mono subsets for the numeric ones.  egui's fonts stay as the
//! fallback, and Hack is last on the sans side: of those, only Hack draws
//! ⇧, ▴ and ▾.

use std::sync::{Arc, OnceLock};

use eframe::egui;
use egui::{FontData, FontDefinitions, FontFamily};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Face {
    Sans,
    SansMedium,
    SansSemibold,
    Mono,
    MonoMedium,
}

impl Face {
    pub(crate) const ALL: [Self; 5] = [
        Self::Sans,
        Self::SansMedium,
        Self::SansSemibold,
        Self::Mono,
        Self::MonoMedium,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Sans => "sans",
            Self::SansMedium => "sans-medium",
            Self::SansSemibold => "sans-semibold",
            Self::Mono => "mono",
            Self::MonoMedium => "mono-medium",
        }
    }

    pub(crate) fn family(self) -> FontFamily {
        let index = self.index();
        debug_assert_eq!(Face::ALL[index], self);
        families()[index].clone()
    }

    /// The position in [`Face::ALL`].  Exhaustive, so a new face cannot be
    /// added without giving it a slot.
    fn index(self) -> usize {
        match self {
            Self::Sans => 0,
            Self::SansMedium => 1,
            Self::SansSemibold => 2,
            Self::Mono => 3,
            Self::MonoMedium => 4,
        }
    }

    fn is_mono(self) -> bool {
        matches!(self, Self::Mono | Self::MonoMedium)
    }

    fn data_key(self) -> &'static str {
        match self {
            Self::Sans => "barlow-sans-regular",
            Self::SansMedium => "barlow-sans-medium",
            Self::SansSemibold => "barlow-sans-semibold",
            Self::Mono => "plex-mono-regular",
            Self::MonoMedium => "plex-mono-medium",
        }
    }

    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Sans => include_bytes!("../../assets/fonts/Barlow-Regular.ttf"),
            Self::SansMedium => include_bytes!("../../assets/fonts/Barlow-Medium.ttf"),
            Self::SansSemibold => include_bytes!("../../assets/fonts/Barlow-SemiBold.ttf"),
            Self::Mono => include_bytes!("../../assets/fonts/RigWerkMono-Regular.ttf"),
            Self::MonoMedium => include_bytes!("../../assets/fonts/RigWerkMono-Medium.ttf"),
        }
    }
}

/// The key egui's default fonts use for Hack.
const HACK: &str = "Hack";

/// One named family per face, built once.  A `FontId` takes the family by
/// value, so building it per label would allocate its name every call.
fn families() -> &'static [FontFamily; Face::ALL.len()] {
    static FAMILIES: OnceLock<[FontFamily; Face::ALL.len()]> = OnceLock::new();
    FAMILIES.get_or_init(|| Face::ALL.map(|face| FontFamily::Name(face.name().into())))
}

pub(crate) fn definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    let proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let monospace = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    let mut sans_fallback = proportional;
    if fonts.font_data.contains_key(HACK) && !sans_fallback.iter().any(|name| name == HACK) {
        sans_fallback.push(HACK.to_owned());
    }
    for face in Face::ALL {
        fonts.font_data.insert(
            face.data_key().to_owned(),
            Arc::new(FontData::from_static(face.bytes())),
        );
        let fallback = if face.is_mono() {
            &monospace
        } else {
            &sans_fallback
        };
        let chain = std::iter::once(face.data_key().to_owned())
            .chain(fallback.iter().cloned())
            .collect();
        fonts.families.insert(face.family(), chain);
    }
    for (family, face) in [
        (FontFamily::Proportional, Face::Sans),
        (FontFamily::Monospace, Face::Mono),
    ] {
        let chain = fonts.families[&face.family()].clone();
        fonts.families.insert(family, chain);
    }
    fonts
}

pub(crate) fn install(ctx: &egui::Context) {
    ctx.set_fonts(definitions());
}

#[cfg(test)]
mod tests;

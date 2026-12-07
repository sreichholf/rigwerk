//! Sends are indexed by saved position, not by slot.  The app maps them
//! in `install_paths`.

use super::serde_util::skip_unreadable;
use crate::app::presence::StagePresence;
use rigwerk_audio::{
    sanitize_send, CabSettings, CompressorSettings, DoubleSettings, EqSettings, GateSettings,
    LegacyNamSettings, NamBlockSettings, PathFeed, PathMix, PitchSettings, PluginPref,
    MAX_NAM_BLOCKS, MAX_PATHS, SEND_OFF_DB,
};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct PathPref {
    pub(crate) name: String,
    pub(crate) colour: u8,
    /// Only taps 1 and 2, the path's L and R, are used.
    pub(crate) routes: [[bool; 4]; 2],
    pub(crate) mono: bool,
    pub(crate) output_channels: [bool; 2],
    pub(crate) eq: EqSettings,
    pub(crate) eq_post: EqSettings,
    pub(crate) gate: GateSettings,
    #[serde(default, skip_serializing_if = "CompressorSettings::is_unset")]
    pub(crate) compressor: CompressorSettings,
    #[serde(default, skip_serializing_if = "DoubleSettings::is_unset")]
    pub(crate) double: DoubleSettings,
    #[serde(default, skip_serializing_if = "PitchSettings::is_unset")]
    pub(crate) pitch: PitchSettings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) nam_blocks: Vec<NamBlockSettings>,
    /// An older save's single NAM stage.  [`Self::sanitize`] folds it
    /// into `nam_blocks` and clears it, so a save never writes it again.
    #[serde(default, skip_serializing_if = "LegacyNamSettings::is_unset")]
    pub(crate) amp: LegacyNamSettings,
    /// Which built-in stages the path's chain shows.  A hidden stage is
    /// cleared off by [`Self::sanitize`].
    #[serde(default, skip_serializing_if = "StagePresence::all_shown")]
    pub(crate) shown: StagePresence,
    #[serde(default, skip_serializing_if = "CabSettings::is_unset")]
    pub(crate) cab: CabSettings,
    #[serde(deserialize_with = "skip_unreadable")]
    pub(crate) plugins: Vec<PluginPref>,
    /// Skips every effect without changing each effect's own bypass.
    #[serde(default)]
    pub(crate) chain_bypass: bool,
    pub(crate) level_db: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(crate) match_db: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(crate) pan: f32,
    pub(crate) mute: bool,
    pub(crate) solo: bool,
    /// An older save is the input.
    #[serde(default, skip_serializing_if = "is_input")]
    pub(crate) feed: PathFeed,
    /// By saved position.  [`Self::mix`] does not read it.  A bad entry,
    /// or RON `()`, keeps its index, so later sends do not move.
    #[serde(
        default,
        deserialize_with = "stored_sends",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub(crate) sends: Vec<f32>,
}

/// NaN, which [`sanitize_send`] reads as off.  No saved file contains it.
/// The load counts it before sanitizing.
fn unreadable_send() -> f32 {
    f32::NAN
}

fn stored_sends<'de, D>(deserializer: D) -> Result<Vec<f32>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    rigwerk_audio::serde_util::read_or_placeholder(deserializer, unreadable_send, unreadable_send)
}

fn is_input(feed: &PathFeed) -> bool {
    *feed == PathFeed::Input
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

impl Default for PathPref {
    fn default() -> Self {
        Self::from_mix(
            default_path_name(0),
            0,
            &PathMix::default(),
            Vec::new(),
            "",
            Vec::new(),
        )
    }
}

pub(crate) fn default_path_name(position: usize) -> String {
    if position == 0 {
        "Main".to_owned()
    } else {
        format!("Path {}", position + 1)
    }
}

impl PathPref {
    pub(crate) fn from_mix(
        name: String,
        colour: u8,
        mix: &PathMix,
        nam_blocks: Vec<NamBlockSettings>,
        cab_file: &str,
        plugins: Vec<PluginPref>,
    ) -> Self {
        Self {
            name,
            colour,
            routes: mix.routes,
            mono: mix.mono,
            output_channels: mix.output_enabled,
            eq: mix.eqs[0],
            eq_post: mix.eqs[1],
            gate: mix.gate,
            compressor: mix.compressor,
            double: mix.double,
            pitch: mix.pitch,
            nam_blocks,
            amp: LegacyNamSettings::default(),
            shown: StagePresence::default(),
            cab: CabSettings::from_controls(mix.cab, cab_file.trim().to_owned()),
            plugins,
            chain_bypass: mix.chain_bypass,
            level_db: mix.level_db,
            match_db: mix.match_db,
            pan: mix.pan,
            mute: mix.mute,
            solo: mix.solo,
            feed: mix.feed,
            sends: Vec::new(),
        }
    }

    pub(crate) fn sends_in_order(sends: &[f32; MAX_PATHS], order: &[usize]) -> Vec<f32> {
        let saved: Vec<f32> = order
            .iter()
            .map(|&slot| sends.get(slot).copied().unwrap_or(SEND_OFF_DB))
            .collect();
        if saved
            .iter()
            .all(|&level| sanitize_send(level) <= SEND_OFF_DB)
        {
            Vec::new()
        } else {
            saved
        }
    }

    /// The path at saved position `n` lives in `slots[n]`.
    pub(crate) fn sends_by_slot(&self, slots: &[usize]) -> [f32; MAX_PATHS] {
        let mut sends = [SEND_OFF_DB; MAX_PATHS];
        for (&level, &slot) in self.sends.iter().zip(slots) {
            if slot < MAX_PATHS {
                sends[slot] = sanitize_send(level);
            }
        }
        sends
    }

    pub(crate) fn mix(&self) -> PathMix {
        PathMix {
            routes: self.routes,
            mono: self.mono,
            output_enabled: self.output_channels,
            eqs: [self.eq, self.eq_post],
            gate: self.gate,
            compressor: self.compressor,
            double: self.double,
            pitch: self.pitch,
            cab: self.cab.controls(),
            level_db: self.level_db,
            match_db: self.match_db,
            pan: self.pan,
            mute: self.mute,
            solo: self.solo,
            chain_bypass: self.chain_bypass,
            feed: self.feed,
            sends: [SEND_OFF_DB; MAX_PATHS],
        }
        .sanitized()
    }

    /// An older save's single NAM stage becomes the first block, once.
    pub(crate) fn sanitize(&mut self, position: usize) {
        if self.nam_blocks.is_empty() && !self.amp.is_unset() {
            self.nam_blocks
                .push(NamBlockSettings::from_legacy(&self.amp));
        }
        self.amp = LegacyNamSettings::default();
        self.nam_blocks.truncate(MAX_NAM_BLOCKS);
        for block in &mut self.nam_blocks {
            *block = block.sanitized();
        }
        let mut mix = self.mix();
        self.shown.disable_hidden(&mut mix);
        self.eq = mix.eqs[0];
        self.eq_post = mix.eqs[1];
        self.gate = mix.gate;
        self.compressor = mix.compressor;
        self.double = mix.double;
        self.pitch = mix.pitch;
        self.cab = CabSettings::from_controls(mix.cab, self.cab.file.clone()).sanitized();
        self.level_db = mix.level_db;
        self.match_db = mix.match_db;
        self.pan = mix.pan;
        self.solo = mix.solo;
        if self.feed == PathFeed::Sends {
            self.sends.clear();
        }
        self.sends.truncate(MAX_PATHS);
        for level in &mut self.sends {
            *level = sanitize_send(*level);
        }
        if self.sends.iter().all(|&level| level <= SEND_OFF_DB) {
            self.sends.clear();
        }
        if self.name.trim().is_empty() {
            self.name = default_path_name(position);
        }
        self.colour %= MAX_PATHS as u8;
        for plugin in &mut self.plugins {
            plugin.sanitize();
            if plugin.name.trim().is_empty() {
                plugin.name = std::path::Path::new(&plugin.path)
                    .file_stem()
                    .map(|stem| stem.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Plugin".to_owned());
            }
        }
    }
}

/// At least one path always remains.
pub(crate) fn sanitize_paths(paths: &mut Vec<PathPref>) {
    paths.truncate(MAX_PATHS);
    if paths.is_empty() {
        paths.push(PathPref::default());
    }
    for (position, path) in paths.iter_mut().enumerate() {
        path.sanitize(position);
    }
}

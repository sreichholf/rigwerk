//! Feed-forward and stereo-linked, so one loud channel pulls both down.
//! Causal: no added latency, and the first transient passes at the
//! previous reduction.  The path's DenormalGuard flushes the long release,
//! and this allocates nothing.

use serde::{Deserialize, Serialize};

use crate::dynamics::{db_to_amp, finite_or, pole_coeff};
use crate::mixer::ramp::{Ramp, CONTROL_RAMP_SECONDS};
use crate::placement::StagePlacement;

/// Clamps for the UI and [`CompressorSettings::sanitized`].
pub const MIN_THRESHOLD_DB: f32 = -60.0;
pub const MAX_THRESHOLD_DB: f32 = 0.0;
pub const MIN_RATIO: f32 = 1.0;
pub const MAX_RATIO: f32 = 20.0;
pub const MIN_ATTACK_MS: f32 = 0.1;
pub const MAX_ATTACK_MS: f32 = 100.0;
/// The detector is the raw per-sample peak, so a release near one cycle of
/// a low note (41 Hz is 24 ms) ripples the gain within the cycle.
pub const MIN_RELEASE_MS: f32 = 50.0;
pub const MAX_RELEASE_MS: f32 = 2_000.0;
pub const MIN_KNEE_DB: f32 = 0.0;
pub const MAX_KNEE_DB: f32 = 20.0;
pub const MIN_MAKEUP_DB: f32 = 0.0;
pub const MAX_MAKEUP_DB: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompressorSettings {
    pub enabled: bool,
    /// Allowed placements: [`StagePlacement::Input`],
    /// [`StagePlacement::AfterEffects`] and [`StagePlacement::Output`].
    pub slot: StagePlacement,
    pub threshold_db: f32,
    /// Input-to-output slope above the threshold.
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    /// Width of the quadratic transition around the threshold, dB.
    pub knee_db: f32,
    pub makeup_db: f32,
}

impl Default for CompressorSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            slot: StagePlacement::Input,
            threshold_db: -20.0,
            ratio: 4.0,
            attack_ms: 10.0,
            release_ms: 200.0,
            knee_db: 6.0,
            makeup_db: 0.0,
        }
    }
}

impl CompressorSettings {
    pub fn sanitized(self) -> Self {
        let defaults = Self::default();
        Self {
            enabled: self.enabled,
            slot: match self.slot {
                StagePlacement::Input | StagePlacement::AfterEffects | StagePlacement::Output => {
                    self.slot
                }
                StagePlacement::BeforeEffects => StagePlacement::Input,
            },
            threshold_db: finite_or(self.threshold_db, defaults.threshold_db)
                .clamp(MIN_THRESHOLD_DB, MAX_THRESHOLD_DB),
            ratio: finite_or(self.ratio, defaults.ratio).clamp(MIN_RATIO, MAX_RATIO),
            attack_ms: finite_or(self.attack_ms, defaults.attack_ms)
                .clamp(MIN_ATTACK_MS, MAX_ATTACK_MS),
            release_ms: finite_or(self.release_ms, defaults.release_ms)
                .clamp(MIN_RELEASE_MS, MAX_RELEASE_MS),
            knee_db: finite_or(self.knee_db, defaults.knee_db).clamp(MIN_KNEE_DB, MAX_KNEE_DB),
            makeup_db: finite_or(self.makeup_db, defaults.makeup_db)
                .clamp(MIN_MAKEUP_DB, MAX_MAKEUP_DB),
        }
    }

    pub fn is_active(self) -> bool {
        self.enabled
    }

    pub fn is_unset(&self) -> bool {
        *self == Self::default()
    }
}

/// [`CompressorSettings::knee_db`] is the full width.  `slope` is
/// `1 - 1/ratio`, so a ratio of 1 gives 0 at every level.
#[inline]
fn gain_computer_db(over_db: f32, knee_db: f32, slope: f32) -> f32 {
    if knee_db <= 0.0 {
        return (over_db * slope).max(0.0);
    }
    let half = knee_db * 0.5;
    if over_db <= -half {
        0.0
    } else if over_db >= half {
        over_db * slope
    } else {
        let width = over_db + half;
        slope * width * width / (2.0 * knee_db)
    }
}

pub struct Compressor {
    settings: CompressorSettings,
    sample_rate: u32,
    slope: f32,
    attack_coeff: f32,
    release_coeff: f32,
    /// Smoothed gain reduction, dB, never negative.
    reduction_db: f32,
    /// Largest `reduction_db` since the last [`Self::take_reduction_db`].
    peak_reduction_db: f32,
    active: bool,
    /// Linear makeup gain.
    makeup: Ramp,
    /// 0 is dry, 1 is the compressed signal.  Off runs until this reaches 0.
    wet: Ramp,
    /// The first update snaps instead of fading.
    adopted: bool,
}

impl Compressor {
    pub fn new(sample_rate: u32) -> Self {
        let mut compressor = Self {
            settings: CompressorSettings::default(),
            sample_rate: sample_rate.max(1),
            slope: 0.0,
            attack_coeff: 0.0,
            release_coeff: 0.0,
            reduction_db: 0.0,
            peak_reduction_db: 0.0,
            active: false,
            makeup: Ramp::new(1.0),
            wet: Ramp::new(0.0),
            adopted: false,
        };
        compressor.retune();
        compressor
    }

    /// Keeps the reduction, so a live tweak does not click.  A rate change
    /// keeps it too.  Off fades out and then resets it.
    pub fn update(&mut self, settings: CompressorSettings, sample_rate: u32) {
        let settings = settings.sanitized();
        let sample_rate = sample_rate.max(1);
        if self.adopted
            && settings == self.settings
            && sample_rate == self.sample_rate
            && self.active == settings.is_active()
        {
            return;
        }
        self.settings = settings;
        self.sample_rate = sample_rate;
        self.active = settings.is_active();
        self.retune();
        let makeup = db_to_amp(settings.makeup_db);
        let wet = if self.active { 1.0 } else { 0.0 };
        if self.adopted {
            let samples = CONTROL_RAMP_SECONDS * sample_rate as f32;
            self.makeup.set_target(makeup, samples);
            self.wet.set_target(wet, samples);
        } else {
            self.makeup.snap(makeup);
            self.wet.snap(wet);
            self.adopted = true;
        }
        if !self.running() {
            self.reduction_db = 0.0;
            self.peak_reduction_db = 0.0;
        }
    }

    fn retune(&mut self) {
        self.slope = 1.0 - 1.0 / self.settings.ratio;
        self.attack_coeff = pole_coeff(self.settings.attack_ms * 0.001, self.sample_rate);
        self.release_coeff = pole_coeff(self.settings.release_ms * 0.001, self.sample_rate);
    }

    /// The settings say on.  [`Self::running`] also covers the fade out.
    pub fn active(&self) -> bool {
        self.active
    }

    /// [`Self::process`] must be called while this holds.
    pub fn running(&self) -> bool {
        !self.wet.is_settled_at(0.0)
    }

    pub fn settings(&self) -> CompressorSettings {
        self.settings
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn reduction_db(&self) -> f32 {
        self.reduction_db
    }

    /// Once per block.  Largest smoothed reduction since the last call; 0
    /// while off.
    pub fn take_reduction_db(&mut self) -> f32 {
        let peak = std::mem::replace(&mut self.peak_reduction_db, 0.0);
        if self.active {
            peak
        } else {
            0.0
        }
    }

    #[inline]
    pub fn process(&mut self, left: f32, right: f32) -> (f32, f32) {
        if !self.running() {
            return (left, right);
        }
        let peak = left.abs().max(right.abs());
        let target = if peak.is_finite() {
            let level_db = 20.0 * peak.max(1.0e-6).log10();
            gain_computer_db(
                level_db - self.settings.threshold_db,
                self.settings.knee_db,
                self.slope,
            )
        } else {
            // A non-finite level gets no reduction.
            0.0
        };
        let coeff = if target > self.reduction_db {
            self.attack_coeff
        } else {
            self.release_coeff
        };
        self.reduction_db = target + (self.reduction_db - target) * coeff;
        self.peak_reduction_db = self.peak_reduction_db.max(self.reduction_db);
        let makeup = self.makeup.next();
        let wet = self.wet.next();
        if !self.running() {
            // Faded out: the next turn on starts from no reduction.
            self.reduction_db = 0.0;
            self.peak_reduction_db = 0.0;
            return (left, right);
        }
        if self.reduction_db == 0.0 && self.makeup.is_settled_at(1.0) {
            return (left, right);
        }
        let gain = makeup * db_to_amp(-self.reduction_db);
        let gain = 1.0 + wet * (gain - 1.0);
        (left * gain, right * gain)
    }
}

#[cfg(test)]
pub mod tests;

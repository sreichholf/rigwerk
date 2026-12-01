//! A second take from one: the path delayed by a time that steps at each
//! attack.  It is not path latency on purpose: aligning the other paths to
//! it would cancel the double.
//!
//! Between attacks the read stays put, so the copy does not chorus.  An
//! onset draws one offset inside ±drift and the output crossfades to that
//! read over a few milliseconds.  The early side stays at
//! [`DOUBLE_MIN_DELAY_MS`], so the copy never meets the dry path, and
//! drift stops at [`DOUBLE_MAX_DRIFT_MS`].  The read pointer does not move:
//! a moving read is a pitch bend.  Reads are 4-point Hermite.  On and off
//! crossfade
//! over [`TAP_FADE_SECONDS`]; off and settled, the line is still fed, so
//! switching on has history.
//!
//! [`Doubler::new`] sizes the line for [`LINE_RATE`]; nothing after it
//! allocates.

use serde::{Deserialize, Serialize};

use super::delay::TAP_FADE_SECONDS;
use super::mixer::ramp::Ramp;

pub const DOUBLE_MIN_DELAY_MS: f32 = 5.0;
pub const DOUBLE_MAX_DELAY_MS: f32 = 60.0;
pub const DOUBLE_MAX_DRIFT_MS: f32 = 25.0;

const DEFAULT_DELAY_MS: f32 = 20.0;
const DEFAULT_DRIFT_MS: f32 = 2.0;

/// The line holds the longest delay plus drift at this rate.  A faster
/// rate reads no further back than the line holds.
const LINE_RATE: u32 = 192_000;

/// Fast power envelope, slow one, the jump that counts, about −80 dBFS,
/// and the hold-off.  A strum from nothing and a pick on a ring both
/// clear them; a steady tone does not.
const FAST_SECONDS: f32 = 0.001;
const SLOW_SECONDS: f32 = 0.020;
const ONSET_RATIO: f32 = 4.0;
const ONSET_FLOOR: f32 = 1e-8;
const HOLDOFF_SECONDS: f32 = 0.030;
/// Also this far over the loudest of the last [`PEAK_WINDOW`] 1 ms blocks,
/// skipping the newest [`PEAK_SKIP`].  A low note's own peaks, once a
/// period (down to about 22 Hz), never count.
const PEAK_RATIO: f32 = 2.0;
const PEAK_WINDOW: usize = 45;
const PEAK_SKIP: usize = 2;
const PEAK_BLOCKS: usize = 64;
/// Above a low note's fundamental, so the high band hears a pick the full
/// band's ratio misses.
const HIGHPASS_HZ: f32 = 2_000.0;
/// Onto the new read.  Short enough not to smear the attack, long enough
/// not to click.
const CROSSFADE_SECONDS: f32 = 0.004;

const _: () = assert!(PEAK_BLOCKS >= PEAK_WINDOW);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DoubleSettings {
    pub enabled: bool,
    pub delay_ms: f32,
    /// How far an attack may land early or late around `delay_ms`.
    pub drift_ms: f32,
}

impl Default for DoubleSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            delay_ms: DEFAULT_DELAY_MS,
            drift_ms: DEFAULT_DRIFT_MS,
        }
    }
}

impl DoubleSettings {
    pub(crate) fn sanitized(self) -> Self {
        let finite_or = |value: f32, fallback: f32| {
            if value.is_finite() {
                value
            } else {
                fallback
            }
        };
        let delay_ms = finite_or(self.delay_ms, DEFAULT_DELAY_MS)
            .clamp(DOUBLE_MIN_DELAY_MS, DOUBLE_MAX_DELAY_MS);
        // The early side stays at the shortest delay, so the stored drift
        // is that value.
        let drift_ms =
            finite_or(self.drift_ms, DEFAULT_DRIFT_MS).clamp(0.0, allowed_drift(delay_ms));
        Self {
            enabled: self.enabled,
            delay_ms,
            drift_ms,
        }
    }

    /// For `skip_serializing_if`.
    pub fn is_unset(&self) -> bool {
        *self == Self::default()
    }
}

/// How far an attack may land either side of `delay_ms`.  The early side
/// stays at [`DOUBLE_MIN_DELAY_MS`].
fn allowed_drift(delay_ms: f32) -> f32 {
    (delay_ms - DOUBLE_MIN_DELAY_MS).clamp(0.0, DOUBLE_MAX_DRIFT_MS)
}

/// SplitMix64.  Each onset draws one offset from it.
fn split_mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// In `0..1`.
fn unit(state: &mut u64) -> f32 {
    (split_mix(state) >> 40) as f32 / (1u64 << 24) as f32
}

pub(crate) struct Doubler {
    line: Box<[[f32; 2]]>,
    write: usize,
    /// Frames written since the last reset; older ones read as silence.
    filled: usize,
    settings: DoubleSettings,
    rate: u32,
    /// Where the read settles, samples back.  [`Self::delay_samples`]
    /// reports this, already the new delay while a crossfade still mixes.
    target: f32,
    /// The read fading in.  A newer [`Self::target`] waits until this
    /// fade finishes, so the blend stays two reads.
    delay: f32,
    /// The read fading out.
    from: f32,
    fade: u32,
    fade_len: u32,
    /// 0 is the dry input, 1 the delayed one.
    mix: Ramp,
    /// The onset draws.  `slot` in [`Self::new`] is the seed.
    seed: u64,
    /// The current attack's offset, milliseconds.  A Delay or Drift change
    /// keeps it, clamped to the new drift; the next attack draws again.
    offset_ms: f32,
    broad: Envelope,
    high: Envelope,
    /// One-pole lowpass, one state per channel.  The high band is the
    /// input minus this.
    lp: [f32; 2],
    lp_coeff: f32,
    fast_coeff: f32,
    slow_coeff: f32,
    peak_len: usize,
    holdoff: u32,
    holdoff_len: u32,
    /// The first update adopts its settings without a fade.
    configured: bool,
}

impl Doubler {
    /// Allocates.  `slot` seeds the draws, so two paths do not pick the
    /// same times.
    pub(crate) fn new(rate: u32, slot: usize) -> Self {
        let seconds = (DOUBLE_MAX_DELAY_MS + DOUBLE_MAX_DRIFT_MS) / 1000.0;
        let frames = (seconds * LINE_RATE as f32).ceil() as usize + 4;
        let mut doubler = Self {
            line: vec![[0.0; 2]; frames].into_boxed_slice(),
            write: 0,
            filled: 0,
            settings: DoubleSettings::default(),
            rate: 0,
            target: 1.0,
            delay: 1.0,
            from: 1.0,
            fade: 1,
            fade_len: 1,
            mix: Ramp::new(0.0),
            seed: 0x5eed_d0b1_e000_0000 ^ slot as u64,
            offset_ms: 0.0,
            broad: Envelope::default(),
            high: Envelope::default(),
            lp: [0.0; 2],
            lp_coeff: 1.0,
            fast_coeff: 1.0,
            slow_coeff: 1.0,
            peak_len: 1,
            holdoff: 0,
            holdoff_len: 0,
            configured: false,
        };
        doubler.set_rate(rate);
        doubler.fade = doubler.fade_len;
        doubler
    }

    /// Off, with no history.  No allocation.
    pub(crate) fn restart(&mut self) {
        self.filled = 0;
        self.settings = DoubleSettings::default();
        self.mix.snap(0.0);
        self.configured = false;
        self.offset_ms = 0.0;
        self.snap_delay(1.0);
        self.reset_detector();
    }

    fn set_rate(&mut self, rate: u32) {
        self.rate = rate.max(1);
        let samples = self.rate as f32;
        self.fast_coeff = (1.0 / (FAST_SECONDS * samples)).min(1.0);
        self.slow_coeff = (1.0 / (SLOW_SECONDS * samples)).min(1.0);
        self.peak_len = (self.rate as usize / 1000).max(1);
        self.holdoff_len = (HOLDOFF_SECONDS * samples) as u32;
        self.fade_len = (CROSSFADE_SECONDS * samples).max(1.0) as u32;
        self.lp_coeff = 1.0 - (-std::f32::consts::TAU * HIGHPASS_HZ / samples).exp();
    }

    fn reset_detector(&mut self) {
        self.broad = Envelope::default();
        self.high = Envelope::default();
        self.lp = [0.0; 2];
        self.holdoff = 0;
    }

    /// Settings already sanitized.
    pub(crate) fn update(&mut self, settings: DoubleSettings, rate: u32) {
        let idle = self.is_idle();
        let rate_changed = rate.max(1) != self.rate;
        if rate_changed {
            self.set_rate(rate);
        }
        self.settings = settings;
        let mix_target = if settings.enabled { 1.0 } else { 0.0 };
        if self.configured {
            self.mix
                .set_target(mix_target, TAP_FADE_SECONDS * self.rate as f32);
        } else {
            self.mix.snap(mix_target);
            self.configured = true;
        }
        let delay = self.clamped_target();
        // Nothing was reading, or the old position means another time.
        // Turning off leaves the read: the mix fade is what leaves, and
        // the next enable snaps.
        if idle || rate_changed {
            self.snap_delay(delay);
        } else if settings.enabled {
            self.aim(delay);
        }
    }

    fn is_idle(&self) -> bool {
        !self.settings.enabled && self.mix.is_settled_at(0.0)
    }

    /// The early side stays at the shortest delay, so the copy never lands
    /// on the dry sample.
    fn drift(&self) -> f32 {
        self.settings
            .drift_ms
            .clamp(0.0, allowed_drift(self.settings.delay_ms))
    }

    fn clamped_target(&mut self) -> f32 {
        let drift = self.drift();
        self.offset_ms = self.offset_ms.clamp(-drift, drift);
        self.target_samples()
    }

    fn target_samples(&self) -> f32 {
        let samples = (self.settings.delay_ms + self.offset_ms) * (self.rate as f32 / 1000.0);
        samples.clamp(1.0, (self.line.len() - 3) as f32)
    }

    fn snap_delay(&mut self, target: f32) {
        self.target = target;
        self.delay = target;
        self.from = target;
        self.fade = self.fade_len;
    }

    /// A fade already running is left to finish.  Replacing its incoming
    /// read would jump, and the new target is taken next, so a later onset
    /// is the one that stays.
    fn aim(&mut self, target: f32) {
        self.target = target;
        if self.fade < self.fade_len {
            return;
        }
        if target == self.delay {
            return;
        }
        self.from = self.delay;
        self.delay = target;
        self.fade = 0;
    }

    fn draw_offset(&mut self) {
        let drift = self.drift();
        let unit = unit(&mut self.seed);
        self.offset_ms = (unit * 2.0 - 1.0) * drift;
    }

    #[inline]
    fn push(&mut self, frame: [f32; 2]) {
        self.write += 1;
        if self.write == self.line.len() {
            self.write = 0;
        }
        self.line[self.write] = frame;
        if self.filled < self.line.len() {
            self.filled += 1;
        }
    }

    #[inline]
    fn read(&self, back: usize) -> [f32; 2] {
        if back >= self.filled {
            return [0.0; 2];
        }
        let index = if back <= self.write {
            self.write - back
        } else {
            self.write + self.line.len() - back
        };
        self.line[index]
    }

    fn read_fractional(&self, delay: f32) -> [f32; 2] {
        let whole = delay.floor();
        let t = delay - whole;
        let back = whole as usize;
        let newer = self.read(back - 1);
        let x0 = self.read(back);
        let x1 = self.read(back + 1);
        let older = self.read(back + 2);
        std::array::from_fn(|side| {
            let (m, a, b, p) = (newer[side], x0[side], x1[side], older[side]);
            a + 0.5
                * t
                * (b - m + t * (2.0 * m - 5.0 * a + 4.0 * b - p + t * (3.0 * (a - b) + p - m)))
        })
    }

    /// Linear, not equal-power: the two reads are one take, and an
    /// equal-power fade would swell where they still match.
    fn read_wet(&mut self) -> [f32; 2] {
        if self.fade >= self.fade_len {
            if self.target != self.delay {
                self.from = self.delay;
                self.delay = self.target;
                self.fade = 0;
            } else {
                return self.read_fractional(self.delay);
            }
        }
        let t = self.fade as f32 / self.fade_len as f32;
        self.fade += 1;
        let old = self.read_fractional(self.from);
        let new = self.read_fractional(self.delay);
        [
            old[0] + (new[0] - old[0]) * t,
            old[1] + (new[1] - old[1]) * t,
        ]
    }

    /// Whole signal and a one-pole highpass, per channel.  Hold-off so
    /// one note does not retrigger.
    #[inline]
    fn detect(&mut self, frame: [f32; 2]) -> bool {
        let (fast, slow, len) = (self.fast_coeff, self.slow_coeff, self.peak_len);
        let mut broad = 0.0;
        let mut high = 0.0;
        let coeff = self.lp_coeff;
        for (side, x) in frame.into_iter().enumerate() {
            broad += x * x;
            self.lp[side] += (x - self.lp[side]) * coeff;
            let y = x - self.lp[side];
            high += y * y;
        }
        self.broad.feed(broad, fast, slow, len);
        self.high.feed(high, fast, slow, len);
        if self.holdoff > 0 {
            self.holdoff -= 1;
            return false;
        }
        if self.broad.onset() || self.high.onset() {
            self.holdoff = self.holdoff_len;
            return true;
        }
        false
    }

    /// Off and settled, the frame comes back untouched.
    #[inline]
    pub(crate) fn process(&mut self, frame: [f32; 2]) -> [f32; 2] {
        self.push(frame);
        let onset = self.detect(frame);
        if self.is_idle() {
            return frame;
        }
        if onset {
            self.draw_offset();
            self.aim(self.target_samples());
        }
        let wet = self.read_wet();
        let mix = self.mix.next();
        if mix == 1.0 {
            wet
        } else {
            [
                frame[0] + (wet[0] - frame[0]) * mix,
                frame[1] + (wet[1] - frame[1]) * mix,
            ]
        }
    }

    /// The settled read, samples back.  During a crossfade this is already
    /// the target, not the mix of the two reads.
    #[cfg(test)]
    pub(crate) fn delay_samples(&self) -> f32 {
        self.target
    }
}

/// One band of the onset detector: the fast and the slow power envelope,
/// each 1 ms block's loudest fast envelope (a ring), the running block's
/// and its position, and the loudest of the window.
#[derive(Clone, Copy)]
struct Envelope {
    fast: f32,
    slow: f32,
    peaks: [f32; PEAK_BLOCKS],
    block: f32,
    pos: usize,
    count: usize,
    held: f32,
}

impl Default for Envelope {
    fn default() -> Self {
        Self {
            fast: 0.0,
            slow: 0.0,
            peaks: [0.0; PEAK_BLOCKS],
            block: 0.0,
            pos: 0,
            count: 0,
            held: 0.0,
        }
    }
}

impl Envelope {
    /// One sample's power `p`; `len` samples make a block.
    #[inline]
    fn feed(&mut self, p: f32, fast: f32, slow: f32, len: usize) {
        self.fast += (p - self.fast) * fast;
        self.slow += (p - self.slow) * slow;
        self.block = self.block.max(self.fast);
        self.pos += 1;
        if self.pos >= len {
            self.push();
        }
    }

    /// Closes a block and takes the window's loudest, the newest
    /// [`PEAK_SKIP`] blocks left out.
    fn push(&mut self) {
        self.peaks[self.count % PEAK_BLOCKS] = self.block;
        self.count += 1;
        self.block = 0.0;
        self.pos = 0;
        let from = self.count.saturating_sub(PEAK_WINDOW);
        let to = self.count.saturating_sub(PEAK_SKIP);
        self.held = (from..to)
            .map(|i| self.peaks[i % PEAK_BLOCKS])
            .fold(0.0, f32::max);
    }

    #[inline]
    fn onset(&self) -> bool {
        self.fast > ONSET_RATIO * self.slow + ONSET_FLOOR && self.fast > PEAK_RATIO * self.held
    }
}

#[cfg(test)]
mod tests;

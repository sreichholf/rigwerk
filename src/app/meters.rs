//! Nothing here is saved.  [`Meters::tick`] is the only clock.

use std::time::Instant;

use rigwerk_audio::{MAX_EXTRA_OUTPUTS, MAX_OUTPUT_CHANNELS, MAX_PATHS, SCOPE_LEN};

/// The strip scope's zoom, in dB.  A guitar DI peaks well below full
/// scale, so the input trace is magnified up to this much.
pub(crate) const SCOPE_ZOOM_MAX_DB: f32 = 30.0;
/// The zoomed peak's height, as a fraction of full scale: headroom so the
/// next louder note does not clip before the zoom drops.
const SCOPE_ZOOM_FILL: f32 = 0.8;
/// During the hold, a peak this close to the fill re-arms it, so a steady
/// strum keeps the zoom.
const SCOPE_ZOOM_MARGIN_DB: f32 = 3.0;
/// Longer than the gap between strummed or picked notes, so the zoom does
/// not climb into every pause.
const SCOPE_ZOOM_HOLD_S: f32 = 1.0;
/// Linear in dB: the full range takes five seconds, so a decaying
/// note still shrinks on screen.
const SCOPE_ZOOM_RELEASE_DB_PER_S: f32 = 6.0;

/// [`Self::tick`] is the only source of the smoothing interval.
pub(crate) struct Meters {
    pub(crate) in_l: f32,
    pub(crate) in_r: f32,
    pub(crate) out_l: f32,
    pub(crate) out_r: f32,
    pub(crate) peak_in_l: f32,
    pub(crate) peak_in_r: f32,
    pub(crate) peak_out_l: f32,
    pub(crate) peak_out_r: f32,
    pub(crate) out_channels: [f32; MAX_OUTPUT_CHANNELS],
    pub(crate) peak_out_channels: [f32; MAX_OUTPUT_CHANNELS],
    pub(crate) extra_output_channels: [[f32; MAX_OUTPUT_CHANNELS]; MAX_EXTRA_OUTPUTS],
    pub(crate) peak_extra_output_channels: [[f32; MAX_OUTPUT_CHANNELS]; MAX_EXTRA_OUTPUTS],
    /// After the chain, level, mute and solo, before the master.
    /// Distinct from the path gain.
    pub(crate) path_levels: [[f32; 2]; MAX_PATHS],
    pub(crate) peak_path_levels: [[f32; 2]; MAX_PATHS],
    pub(crate) scope_in: Vec<f32>,
    pub(crate) scope_out: Vec<f32>,
    /// Display only: the strip scope multiplies the input by this; the
    /// sheet keeps the real scale so input and output compare.
    pub(crate) scope_zoom_db: f32,
    scope_zoom_hold: f32,
    last_tick: Instant,
}

impl Meters {
    pub(crate) fn new() -> Self {
        Self {
            in_l: 0.0,
            in_r: 0.0,
            out_l: 0.0,
            out_r: 0.0,
            peak_in_l: 0.0,
            peak_in_r: 0.0,
            peak_out_l: 0.0,
            peak_out_r: 0.0,
            out_channels: [0.0; MAX_OUTPUT_CHANNELS],
            peak_out_channels: [0.0; MAX_OUTPUT_CHANNELS],
            extra_output_channels: [[0.0; MAX_OUTPUT_CHANNELS]; MAX_EXTRA_OUTPUTS],
            peak_extra_output_channels: [[0.0; MAX_OUTPUT_CHANNELS]; MAX_EXTRA_OUTPUTS],
            path_levels: [[0.0; 2]; MAX_PATHS],
            peak_path_levels: [[0.0; 2]; MAX_PATHS],
            scope_in: vec![0.0; SCOPE_LEN],
            scope_out: vec![0.0; SCOPE_LEN],
            scope_zoom_db: 0.0,
            scope_zoom_hold: 0.0,
            last_tick: Instant::now(),
        }
    }

    /// Clamped so a stalled frame does not jump the meters or a fast
    /// one freeze them.
    pub(crate) fn tick(&mut self) -> f32 {
        let dt = self.last_tick.elapsed().as_secs_f32().clamp(0.001, 0.1);
        self.last_tick = Instant::now();
        dt
    }

    /// Down at once so the trace never clips; up only after the hold,
    /// at the release rate.
    pub(crate) fn update_scope_zoom(&mut self, dt: f32) {
        let peak = self
            .scope_in
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        let target =
            (20.0 * (SCOPE_ZOOM_FILL / peak.max(1e-6)).log10()).clamp(0.0, SCOPE_ZOOM_MAX_DB);
        if target < self.scope_zoom_db {
            self.scope_zoom_db = target;
            self.scope_zoom_hold = SCOPE_ZOOM_HOLD_S;
        } else if self.scope_zoom_hold > 0.0 {
            self.scope_zoom_hold = if target < self.scope_zoom_db + SCOPE_ZOOM_MARGIN_DB {
                SCOPE_ZOOM_HOLD_S
            } else {
                self.scope_zoom_hold - dt
            };
        } else {
            self.scope_zoom_db =
                (self.scope_zoom_db + SCOPE_ZOOM_RELEASE_DB_PER_S * dt).min(target);
            if self.scope_zoom_db >= target {
                self.scope_zoom_hold = SCOPE_ZOOM_HOLD_S;
            }
        }
    }

    pub(crate) fn reset_scope_zoom(&mut self) {
        self.scope_zoom_db = 0.0;
        self.scope_zoom_hold = 0.0;
    }

    pub(crate) fn scope_zoom(&self) -> f32 {
        10f32.powf(self.scope_zoom_db / 20.0)
    }

    /// The nearest power of two, so the label does not flicker while the
    /// zoom moves.  `None` at ×1.
    pub(crate) fn scope_zoom_label(&self) -> Option<u32> {
        let step = 2u32.pow((self.scope_zoom_db / 6.0206).round().max(0.0) as u32);
        (step > 1).then_some(step)
    }
}

#[cfg(test)]
mod tests;

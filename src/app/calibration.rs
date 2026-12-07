//! Decides when a measurement may run.  The click, capture and correlator
//! live in `rigwerk_audio::calibration`.  A preview opens no hardware, and a
//! stopped bridge has no callback to duck or hear the click.
//!
//! Nothing here changes a setting.  `poll_calibration` clears measurement
//! state the app is not tracking, so a cancel racing a callback cannot
//! leave the clock output ducked.

use crate::app::LogTone;
use std::time::{Duration, Instant};

use crate::app::latency::{LatencyConditions, LoopbackKind, MeasuredLatency};
use crate::app::RigWerkApp;
use rigwerk_audio::{analyze_channels, CalibrationFailure, CalibrationState, EngineState};
/// Longer than the capture window: the input starting, and a callback stall.
pub(crate) const CALIBRATION_TIMEOUT: Duration = Duration::from_secs(4);

/// Why a measurement cannot start or did not finish.  `word` is the English
/// the activity log keeps, `text` what the window shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CalibrationBlocker {
    Preview,
    BridgeStopped,
    NotReported,
    AlreadyRunning,
    Clipped,
    TooQuiet {
        level_db: f32,
    },
    NoPeak {
        score: f32,
    },
    TooShort,
    OutOfWindow,
    Timing,
    /// The session the click was armed in ended.
    Stopped,
    /// The audio side ended the measurement before the window filled.
    WindowEnded,
    /// Four seconds passed without the click.
    TimedOut,
    /// The rig changed while the window filled.
    RigChanged,
    /// The audio crate's own words, passed through.
    Audio(String),
}

impl CalibrationBlocker {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Preview => t!("app.calibration.blocker_preview").into_owned(),
            Self::BridgeStopped => t!("app.calibration.blocker_bridge").into_owned(),
            Self::NotReported => t!("app.calibration.blocker_readings").into_owned(),
            Self::AlreadyRunning => t!("app.calibration.blocker_running").into_owned(),
            Self::Clipped => t!("app.calibration.fail_clipped").into_owned(),
            Self::TooQuiet { level_db } => t!(
                "app.calibration.fail_too_quiet",
                level_db = format!("{level_db:.0}")
            )
            .into_owned(),
            Self::NoPeak { score } => t!(
                "app.calibration.fail_no_peak",
                score = format!("{:.0}", score * 100.0)
            )
            .into_owned(),
            Self::TooShort => t!("app.calibration.fail_too_short").into_owned(),
            Self::OutOfWindow => t!("app.calibration.fail_out_of_window").into_owned(),
            Self::Timing => t!("app.calibration.fail_timing").into_owned(),
            Self::Stopped => t!("app.calibration.fail_stopped").into_owned(),
            Self::WindowEnded => t!("app.calibration.fail_window_ended").into_owned(),
            Self::TimedOut => t!("app.calibration.fail_timeout").into_owned(),
            Self::RigChanged => t!("app.calibration.fail_rig_changed").into_owned(),
            Self::Audio(text) => text.clone(),
        }
    }

    /// The activity log's English.
    pub(crate) fn word(&self) -> String {
        match self {
            Self::Preview => {
                "A demo device opens no audio hardware, so there is no loop to measure.".to_owned()
            }
            Self::BridgeStopped => {
                "Start the bridge first: the loopback needs the input and output open.".to_owned()
            }
            Self::Audio(text) => text.clone(),
            Self::NotReported => "The bridge has not reported its live rates and block sizes yet. Wait until it is live and try again.".to_owned(),
            Self::AlreadyRunning => "A measurement is already running.".to_owned(),
            Self::Clipped => "The click came back clipped at full scale. Lower the level at the interface's output (or the microphone preamp) and try again; RigWerk's own faders do not change the click.".to_owned(),
            Self::TooQuiet { level_db } => format!(
                "The capture never rose above {level_db:.0} dBFS. The loopback may not reach the chosen input: check the cable or microphone and its gain."
            ),
            Self::NoPeak { score } => format!(
                "The click did not come back as itself (correlation {:.0}%). Check that the cable or microphone reaches the chosen input, not another device.",
                score * 100.0
            ),
            Self::TooShort => "The capture window was too short for the click. Try again.".to_owned(),
            Self::OutOfWindow => "The click came back outside the 1.2 second window, or the timing did not make sense. A longer loop needs a direct path.".to_owned(),
            Self::Timing => "The capture lost input blocks (its elapsed time does not match the frames it holds), so the delay would be understated. Try again with a lighter load or a larger input buffer.".to_owned(),
            Self::Stopped => "The bridge stopped before the click came back.".to_owned(),
            Self::WindowEnded => "The measurement ended before the capture window filled (the bridge or a device may have stopped).".to_owned(),
            Self::TimedOut => "No click came back within four seconds. Check that the loopback reaches the chosen input, then try again.".to_owned(),
            Self::RigChanged => "The bridge settings changed during the measurement, so the result was discarded. Try again.".to_owned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CalibrationPhase {
    /// The panel is closed, or showing the last result.
    Idle,
    Measuring {
        started: Instant,
        conditions: LatencyConditions,
        /// Changing the tab mid-capture must not relabel the result.
        loopback: LoopbackKind,
    },
    Done,
    Failed {
        reason: CalibrationBlocker,
    },
}

/// Not persisted.
pub(crate) struct CalibrationUi {
    pub(crate) open: bool,
    pub(crate) phase: CalibrationPhase,
    pub(crate) loopback: LoopbackKind,
    /// Reused so the UI thread does not allocate on every measurement.
    pub(crate) capture_l: Vec<f32>,
    pub(crate) capture_r: Vec<f32>,
}

impl Default for CalibrationUi {
    fn default() -> Self {
        Self {
            open: false,
            phase: CalibrationPhase::Idle,
            loopback: LoopbackKind::Cable,
            capture_l: Vec::new(),
            capture_r: Vec::new(),
        }
    }
}

impl CalibrationUi {
    pub(crate) fn is_measuring(&self) -> bool {
        matches!(self.phase, CalibrationPhase::Measuring { .. })
    }
}

impl RigWerkApp {
    /// A rate or step a native PipeWire path only asked for is not enough.
    /// The click and the stored conditions use what the graph reported.
    pub(crate) fn calibration_blocker(&self) -> Option<CalibrationBlocker> {
        if self.is_preview() {
            return Some(CalibrationBlocker::Preview);
        }
        if self.engine.state != EngineState::Running {
            return Some(CalibrationBlocker::BridgeStopped);
        }
        if self.snapshot.input_rate == 0
            || self.snapshot.output_rate == 0
            || !self.snapshot.input_rate_reported
            || !self.snapshot.output_rate_reported
            || !self.snapshot.output_step_reported
            || self.snapshot.input_block_frames == 0
        {
            return Some(CalibrationBlocker::NotReported);
        }
        if self.calibration.is_measuring() {
            return Some(CalibrationBlocker::AlreadyRunning);
        }
        None
    }

    pub(crate) fn start_calibration(&mut self) {
        // The app is not measuring, so any state the audio side still holds
        // is a stray from a cancelled or timed-out attempt.  Clear it before
        // "already running" could block every retry.
        if !self.calibration.is_measuring()
            && self.engine.calibration_state() != CalibrationState::Idle
        {
            self.engine.cancel_calibration();
        }
        if self.calibration.is_measuring() {
            return;
        }
        if let Some(reason) = self.calibration_blocker() {
            self.calibration.phase = CalibrationPhase::Failed { reason };
            return;
        }
        let conditions = self.latency_conditions();
        let loopback = self.calibration.loopback;
        let click = rigwerk_audio::click_waveform(conditions.output_rate);
        match self.engine.arm_calibration(
            &click,
            conditions.input_rate,
            conditions.input_buffer,
            conditions.output_step,
        ) {
            Ok(()) => {
                self.calibration.capture_l.clear();
                self.calibration.capture_r.clear();
                self.calibration.phase = CalibrationPhase::Measuring {
                    started: Instant::now(),
                    conditions,
                    loopback,
                };
                self.push_log(
                    "Measuring the loopback: the mix is muted and a short click plays. Keep the loopback connected.",
                    LogTone::Amber);
            }
            Err(reason) => {
                self.calibration.phase = CalibrationPhase::Failed {
                    reason: CalibrationBlocker::Audio(reason),
                };
            }
        }
    }

    /// The last stored result is kept.
    pub(crate) fn cancel_calibration(&mut self) {
        self.engine.cancel_calibration();
        if self.calibration.is_measuring() {
            self.push_log("Latency measurement cancelled.", LogTone::Muted);
        }
        self.calibration.phase = CalibrationPhase::Idle;
    }

    pub(crate) fn poll_calibration(&mut self) {
        let CalibrationPhase::Measuring { started, .. } = self.calibration.phase.clone() else {
            // Nothing of ours is running.  A state left by a race is cleared
            // here too, so it cannot keep the clock output ducked.
            if self.engine.calibration_state() != CalibrationState::Idle {
                self.cancel_calibration();
            }
            return;
        };
        if self.engine.state != EngineState::Running {
            // The session this measurement was armed in is gone; nothing was
            // forced, but the click can never come back.
            self.abort_calibration(CalibrationBlocker::Stopped);
            return;
        }
        match self.engine.calibration_state() {
            CalibrationState::Ready => self.finish_calibration(),
            CalibrationState::Idle => {
                self.abort_calibration(CalibrationBlocker::WindowEnded);
            }
            _ if started.elapsed() >= CALIBRATION_TIMEOUT => {
                self.abort_calibration(CalibrationBlocker::TimedOut);
            }
            _ => {}
        }
    }

    fn finish_calibration(&mut self) {
        let CalibrationPhase::Measuring {
            conditions,
            loopback,
            ..
        } = self.calibration.phase.clone()
        else {
            return;
        };
        // A setting change restarts the bridge (and would have tripped the
        // state check), but compare the rig anyway so a result is never
        // stored for hardware it was not measured on.  A device rename is not
        // a different rig.
        if !conditions.same_rig(&self.latency_conditions()) {
            self.abort_calibration(CalibrationBlocker::RigChanged);
            return;
        }
        let captured = self.engine.calibration_capture(
            &mut self.calibration.capture_l,
            &mut self.calibration.capture_r,
        );
        let capture_start_ns = self.engine.calibration_capture_start_ns();
        let capture_end_ns = self.engine.calibration_capture_end_ns();
        // A dropped input block leaves fewer frames than the wall time says,
        // and the delay would silently come out short.
        let expected_ns = captured as f64 / conditions.input_rate as f64 * 1e9;
        let elapsed_ns = capture_end_ns.saturating_sub(capture_start_ns) as f64;
        let tolerance_ns =
            2.0 * conditions.input_buffer as f64 / conditions.input_rate as f64 * 1e9;
        if capture_start_ns == 0
            || capture_end_ns == 0
            || (elapsed_ns - expected_ns).abs() > tolerance_ns
        {
            self.fail_calibration(CalibrationFailure::Timing);
            return;
        }
        let template = rigwerk_audio::click_waveform(conditions.input_rate);
        let analysis = analyze_channels(
            &self.calibration.capture_l[..captured],
            &self.calibration.capture_r[..captured],
            &template,
            conditions.input_rate,
        );
        let emitted_ns = self.engine.calibration_emitted_ns();
        self.engine.cancel_calibration();
        match analysis {
            Ok(analysis) => {
                let Some((latency_ms, samples)) = rigwerk_audio::round_trip_ms(
                    analysis.peak,
                    capture_start_ns,
                    emitted_ns,
                    conditions.input_rate,
                ) else {
                    self.fail_calibration(CalibrationFailure::OutOfWindow);
                    return;
                };
                let measured = MeasuredLatency {
                    latency_ms,
                    samples,
                    input_id: conditions.input_id.clone(),
                    input_name: conditions.input_name.clone(),
                    output_id: conditions.output_id.clone(),
                    output_name: conditions.output_name.clone(),
                    input_rate: conditions.input_rate,
                    output_rate: conditions.output_rate,
                    input_buffer: conditions.input_buffer,
                    output_step: conditions.output_step,
                    output_mode: conditions.output_mode.clone(),
                    measured_at: unix_seconds(),
                    confidence: analysis.score,
                    loopback,
                };
                self.push_log(
                    format!(
                        "Measured {:.1} ms loopback ({} samples at {:.1} kHz, {} loopback, {:.0}% confidence).",
                        measured.latency_ms,
                        measured.samples,
                        measured.input_rate as f32 / 1000.0,
                        measured.loopback.word(),
                        measured.confidence * 100.0
                    ),
                    LogTone::Teal);
                self.measured_latency = Some(measured);
                self.calibration.phase = CalibrationPhase::Done;
            }
            Err(failure) => self.fail_calibration(failure),
        }
    }

    fn fail_calibration(&mut self, failure: CalibrationFailure) {
        // Never leave the audio side holding the measurement (and the duck)
        // after a failure it caused.
        self.engine.cancel_calibration();
        let reason = match failure {
            CalibrationFailure::Clipped => CalibrationBlocker::Clipped,
            CalibrationFailure::TooQuiet { level_db } => CalibrationBlocker::TooQuiet { level_db },
            CalibrationFailure::NoPeak { score } => CalibrationBlocker::NoPeak { score },
            CalibrationFailure::TooShort => CalibrationBlocker::TooShort,
            CalibrationFailure::OutOfWindow => CalibrationBlocker::OutOfWindow,
            CalibrationFailure::Timing => CalibrationBlocker::Timing,
        };
        self.push_log(
            format!("Latency measurement failed: {}", reason.word()),
            LogTone::Amber,
        );
        self.calibration.phase = CalibrationPhase::Failed { reason };
    }

    fn abort_calibration(&mut self, reason: CalibrationBlocker) {
        self.engine.cancel_calibration();
        self.push_log(
            format!("Latency measurement stopped: {}", reason.word()),
            LogTone::Amber,
        );
        self.calibration.phase = CalibrationPhase::Failed { reason };
    }

    pub(crate) fn calibration_progress(&self) -> f32 {
        let (captured, limit) = self.engine.calibration_progress();
        if limit == 0 {
            0.0
        } else {
            (captured as f32 / limit as f32).clamp(0.0, 1.0)
        }
    }
}

fn unix_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;

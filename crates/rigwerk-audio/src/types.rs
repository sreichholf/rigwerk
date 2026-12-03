//! An opened output mode is what runs, never the request that was refused.

use super::loudness::LoudnessReading;
use super::output_map::{MAX_EXTRA_OUTPUTS, MAX_OUTPUT_CHANNELS};
use super::path::MAX_PATHS;
use super::shared::CallbackFailure;

pub const DEMO_ASIO_ID: &str = "demo:asio";
pub const DEMO_INPUT_ID: &str = "demo:input";
pub const DEMO_OUTPUT_ID: &str = "demo:output";

/// The quantum RigWerk asks PipeWire for while the low-latency bridge runs.
#[cfg(target_os = "linux")]
pub const PIPEWIRE_LOW_QUANTUM: u32 = 64;
/// Above this at 48 kHz, a PipeWire route is the desktop's shared size, not
/// low latency.  The limit scales with the graph rate.
#[cfg(target_os = "linux")]
pub const PIPEWIRE_LOW_QUANTUM_MAX: u32 = 256;

/// A period at or below the quantum that divides it evenly is a fit.
#[cfg(target_os = "linux")]
#[derive(Clone, Debug, Default)]
pub struct QuantumInfo {
    pub available: bool,
    pub quantum: u32,
    pub rate: u32,
    pub alsa_period: u32,
    pub low_latency: bool,
    /// The ALSA period divides the quantum, so the clocks line up.
    pub fits: bool,
    pub note: String,
}

#[cfg(target_os = "linux")]
impl QuantumInfo {
    pub fn assess(available: bool, quantum: u32, rate: u32, alsa_period: u32) -> Self {
        let rate = if rate == 0 { 48_000 } else { rate };
        let ms = |frames: u32| frames as f32 / rate as f32 * 1000.0;
        if !available || quantum == 0 {
            return Self {
                available,
                quantum,
                rate,
                alsa_period,
                low_latency: false,
                fits: false,
                note: "The PipeWire graph buffer could not be read (the desktop settings are missing or the server is not running). RigWerk still uses the ALSA buffer; start PipeWire for the low-latency path.".to_owned(),
            };
        }
        let low_latency_max = (PIPEWIRE_LOW_QUANTUM_MAX as u64 * rate as u64 / 48_000) as u32;
        let low_latency = quantum <= low_latency_max.max(PIPEWIRE_LOW_QUANTUM_MAX);
        let fits = alsa_period > 0 && alsa_period <= quantum && quantum.is_multiple_of(alsa_period);
        let note = if !low_latency {
            format!(
                "The PipeWire graph buffer is still {quantum} samples ({:.1} ms at {:.1} kHz). That is the shared desktop size, not the clock output. Low latency asks the graph for a smaller buffer.",
                ms(quantum),
                rate as f32 / 1000.0,
            )
        } else if alsa_period == 0 {
            format!(
                "PipeWire is running at a {quantum}-sample buffer ({:.1} ms). The ALSA buffer size is not known yet; the bridge compares them as soon as the output opens.",
                ms(quantum)
            )
        } else if fits {
            if alsa_period == quantum {
                format!(
                    "The ALSA buffer of {alsa_period} samples matches the PipeWire graph buffer ({quantum} samples, {:.1} ms).",
                    ms(quantum)
                )
            } else {
                format!(
                    "The ALSA buffer of {alsa_period} samples fits {}× into the PipeWire graph buffer ({quantum} samples, {:.1} ms).",
                    quantum / alsa_period,
                    ms(quantum)
                )
            }
        } else if alsa_period > quantum {
            format!(
                "The ALSA buffer ({alsa_period} samples) is larger than the PipeWire graph buffer ({quantum} samples), so the coarser ALSA buffer sets the latency. Set the output buffer to {quantum} samples or lower."
            )
        } else {
            format!(
                "The ALSA buffer ({alsa_period} samples) does not divide the PipeWire graph buffer ({quantum} samples), so the two clocks do not line up and can cause a dropout. Pick a buffer size that divides {quantum} (for example 32 or 64 samples)."
            )
        };
        Self {
            available,
            quantum,
            rate,
            alsa_period,
            low_latency,
            fits,
            note,
        }
    }

    pub fn with_period(&self, alsa_period: u32) -> Self {
        if alsa_period == self.alsa_period {
            return self.clone();
        }
        Self::assess(self.available, self.quantum, self.rate, alsa_period)
    }

    /// Replaces the settings-store quantum with the graph step a native node
    /// actually ran, so the card does not keep showing the request.  `rate`
    /// is the rate that node opened at; `0` keeps the store's rate.
    pub fn with_quantum(&self, quantum: u32, rate: u32) -> Self {
        if quantum == 0 || (quantum == self.quantum && rate == self.rate) {
            return self.clone();
        }
        let rate = if rate == 0 { self.rate } else { rate };
        Self::assess(self.available, quantum, rate, self.alsa_period)
    }
}

#[cfg(all(test, target_os = "linux"))]
pub mod tests;

#[derive(Clone, Debug)]
pub struct DeviceItem {
    pub id: String,
    pub name: String,
    pub backend: String,
    pub channels: usize,
    pub demo: bool,
    pub preferred: bool,
    pub asio_clsid: Option<u128>,
}

#[derive(Clone, Debug, Default)]
pub struct Inventory {
    pub asio: Vec<DeviceItem>,
    pub inputs: Vec<DeviceItem>,
    pub outputs: Vec<DeviceItem>,
    /// Also written to the activity log, so a later scan cannot erase it.
    pub notes: Vec<String>,
    pub os: String,
    /// The label does not make every ALSA PCM low latency.
    pub low_latency_label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineState {
    Idle,
    Preview,
    Starting,
    Running,
    /// The device is released once `poll` sees the thread finish.
    Stopping,
    Error,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub in_l: f32,
    pub in_r: f32,
    pub out_l: f32,
    pub out_r: f32,
    /// 0 while the gate is open or off, and for a slot no mixer runs.
    pub gate_reduction_db: [f32; MAX_PATHS],
    /// 0 while the compressor is off, and for a slot no mixer runs.
    pub compressor_reduction_db: [f32; MAX_PATHS],
    pub out_channels: [f32; MAX_OUTPUT_CHANNELS],
    pub out_reduction_db: f32,
    /// No reading is silence at [`super::SILENCE_LUFS`].
    pub out_loudness: LoudnessReading,
    pub output_channels: u32,
    #[cfg(any(test, feature = "test-support"))]
    pub extra_output_count: usize,
    pub extra_output_channels: [[f32; MAX_OUTPUT_CHANNELS]; MAX_EXTRA_OUTPUTS],
    pub extra_output_reduction_db: [f32; MAX_EXTRA_OUTPUTS],
    pub extra_output_loudness: [LoudnessReading; MAX_EXTRA_OUTPUTS],
    pub extra_output_channel_counts: [u32; MAX_EXTRA_OUTPUTS],
    /// Failed or lost, and being retried.  An in-graph extra output reads false.
    pub extra_output_missing: [bool; MAX_EXTRA_OUTPUTS],
    /// A reopen starts again from 0.
    pub extra_output_dropouts: [u64; MAX_EXTRA_OUTPUTS],
    pub extra_output_drift_at_limit: [bool; MAX_EXTRA_OUTPUTS],
    /// 0 while it has no stream, including one played in the PipeWire graph.
    pub extra_output_rates: [u32; MAX_EXTRA_OUTPUTS],
    pub extra_output_buffer_frames: [u32; MAX_EXTRA_OUTPUTS],
    pub extra_output_ring_fill: [f32; MAX_EXTRA_OUTPUTS],
    /// At the clock output's rate.  0 while it has no stream.
    pub extra_output_target_frames: [usize; MAX_EXTRA_OUTPUTS],
    pub dropouts: u64,
    #[cfg(any(test, feature = "test-support"))]
    pub input_frames: u64,
    pub frames: u64,
    pub ring_fill: f32,
    pub target_frames: usize,
    pub drift_ppm: f32,
    pub error: Option<String>,
    pub device_lost: bool,
    /// `device_lost` is set too, but no device went away.
    pub callback_failure: Option<CallbackFailure>,
    #[cfg(any(test, feature = "test-support"))]
    pub status: String,
    pub input_rate: u32,
    /// False while this is only the rate asked for.
    pub input_rate_reported: bool,
    pub input_block_frames: u32,
    pub output_rate: u32,
    /// False until the stream or the duplex node's first cycle reports it.
    pub output_rate_reported: bool,
    pub output_step_frames: u32,
    /// False until the first block, including the duplex node's first cycle.
    pub output_step_reported: bool,
    /// Display only.  Compare [`Self::opened_output_mode`].
    pub output_mode: String,
    /// `None` until the output has opened.
    pub opened_output_mode: Option<OutputMode>,
    /// `None` on a non-PipeWire output, and before the first sample.
    pub path_delay_ms: Option<f32>,
    /// Duplex: no ring, bridge buffer, or drift.
    pub direct: bool,
    /// 0 when stopped, and after the bridge stops or the device is lost.
    pub metronome_beat: u8,
}

/// The growth policy is not in the variant name.  It can change while the
/// bridge runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BufferMode {
    /// Twice the input buffer, at least two output blocks; grows 256 samples
    /// per dropout and shrinks 64 after 4 calm seconds.
    Auto = 0,
    /// One input block plus one output block; grows and shrinks in smaller,
    /// quicker steps.
    Minimum = 1,
    /// A fixed size in milliseconds that never grows on its own.
    Fixed = 2,
}

impl BufferMode {
    pub fn from_u32(value: u32) -> Self {
        match value {
            1 => Self::Minimum,
            2 => Self::Fixed,
            _ => Self::Auto,
        }
    }
}

/// How the Windows WASAPI clock output opens.  Extra outputs stay shared.
///
/// Older preferences only stored a `low_latency_output` bool; `true` maps to
/// [`Self::RealStyle`], `false` to [`Self::Shared`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WasapiOutputMode {
    /// Normal shared cpal stream with the chosen `output_buffer`.
    Shared,
    /// Shared IAudioClient3 at the driver's smallest engine step (REAL-style).
    RealStyle,
    /// Exclusive mode on the clock output only; other apps cannot play there.
    Exclusive,
}

impl WasapiOutputMode {
    pub fn from_low_latency(low_latency: bool) -> Self {
        if low_latency {
            Self::RealStyle
        } else {
            Self::Shared
        }
    }

    /// Short UI label for the OUTPUT card control.
    pub fn label(self) -> &'static str {
        match self {
            Self::Shared => "Shared",
            Self::RealStyle => "Shared, smallest buffer",
            Self::Exclusive => "Exclusive",
        }
    }

    /// Whether this mode asks for a low-latency attempt (not plain Shared).
    pub fn wants_low_latency(self) -> bool {
        !matches!(self, Self::Shared)
    }
}

/// What the clock output opened as.  A refused request publishes the mode
/// that runs, never the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputMode {
    /// Linux: a stream at the chosen output buffer, or a PipeWire node at
    /// the graph's own size.
    Standard,
    /// Linux Low latency: ALSA's smallest period, or a PipeWire node at the
    /// low quantum.
    LowLatency,
    /// Windows (and any other non-Linux host): a shared stream at the
    /// chosen output buffer.
    Shared,
    /// WASAPI shared at the driver's smallest engine step (REAL-style).
    RealStyle,
    /// WASAPI exclusive, this device only.
    Exclusive,
    /// An ASIO driver, alone or as the input's driver too.
    Asio,
}

impl OutputMode {
    /// The value [`super::shared::Shared`] stores; 0 is "nothing opened".
    pub fn to_u8(self) -> u8 {
        match self {
            Self::Standard => 1,
            Self::LowLatency => 2,
            Self::Shared => 3,
            Self::RealStyle => 4,
            Self::Exclusive => 5,
            Self::Asio => 6,
        }
    }

    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            1 => Self::Standard,
            2 => Self::LowLatency,
            3 => Self::Shared,
            4 => Self::RealStyle,
            5 => Self::Exclusive,
            6 => Self::Asio,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug)]
pub struct StartConfig {
    /// Set when the input is an ASIO driver (Windows only).
    pub asio_clsid: Option<u128>,
    pub input_id: Option<String>,
    pub output_id: String,
    /// Set when the selected output is an ASIO driver.  The bridge then opens
    /// that driver for playback instead of handing the device to a system host.
    pub output_asio_clsid: Option<u128>,
    /// Input side: the rate and buffer asked of the capture device.
    pub sample_rate: u32,
    pub buffer_size: usize,
    /// Output side rate; `None` follows whatever rate the input really runs at.
    pub output_rate: Option<u32>,
    /// Output side buffer in frames for a normal shared stream: what a stream
    /// asks for when no low-latency request is made, and on Windows what the
    /// fallback after a refused request asks for.  A refused fixed buffer is
    /// retried at the driver's default instead; see
    /// [`Self::low_latency_request`].
    pub output_buffer: usize,
    /// A wrapper driver (ASIO4ALL and friends) does not name its hardware, so
    /// playback errors get an extra hint about sharing one sound card.
    #[cfg(target_os = "windows")]
    pub asio_wrapper: bool,
    /// A refusal falls back to shared cpal: `output_buffer` on Windows, the
    /// requested period on Linux, then once at the driver's default.  Ignored
    /// when [`Self::exclusive_output`] is set.  ASIO ignores both.
    pub low_latency_request: bool,
    /// WASAPI exclusive mode for the clock output only.  On refuse, falls back
    /// to shared cpal with `output_buffer` (not REAL-style).
    pub exclusive_output: bool,
    /// Linux: ask PipeWire for its low quantum while the bridge runs.  The
    /// quantum is released as soon as the bridge stops.
    #[cfg(target_os = "linux")]
    pub pipewire_low_latency: bool,
    /// Linux: whether the chain needs the DSP-safe floor.  The engine samples
    /// it once so the graph force and every node request agree.
    #[cfg(target_os = "linux")]
    pub dsp_active: bool,
}

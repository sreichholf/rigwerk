//! A driver may ignore a requested rate or buffer.  The screens show
//! what it opened.

#[cfg(any(target_os = "windows", target_os = "linux"))]
use std::sync::mpsc;
use std::sync::mpsc::TryRecvError;
#[cfg(any(target_os = "windows", target_os = "linux"))]
use std::thread;
#[cfg(target_os = "linux")]
use std::time::Instant;

use crate::app::settings::rate_label;
use crate::app::{LogTone, RigWerkApp};
#[cfg(target_os = "linux")]
use rigwerk_audio::QuantumInfo;
use rigwerk_audio::{EngineState, OutputMode};

/// Whether a driver result is good news or a limitation worth attention.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DriverTone {
    /// The driver runs as chosen, or allows the smaller REAL-style step.
    Good,
    /// The driver differs from the chosen settings in a way worth reading.
    Notice,
}

/// What one side of the running bridge really got.
#[derive(Clone)]
pub(crate) struct DriverActual {
    pub(crate) rate: u32,
    pub(crate) frames: u32,
    /// One plain explanation per difference from the chosen settings; empty
    /// when the driver runs exactly as asked.
    pub(crate) notes: Vec<DriverNote>,
    pub(crate) tone: DriverTone,
}

/// A driver-line note.  A stand-alone check builds these on its worker, so
/// the text is chosen when it is shown, not when it is made.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DriverNote {
    InputRate {
        rate: u32,
        wanted: u32,
        asio: bool,
    },
    InputAsioBlock {
        wanted: usize,
        frames: u32,
        ms: f32,
    },
    InputBlocks {
        frames: u32,
        ms: f32,
    },
    OutputRate {
        rate: u32,
        wanted: u32,
        asio: bool,
    },
    OutputFollowsInput {
        rate: u32,
        input_rate: u32,
    },
    RealStyleHeld {
        frames: u32,
        ms: f32,
    },
    RealStyleMinimum {
        ms: f32,
    },
    AsioOutputBlock {
        wanted: usize,
        frames: u32,
        ms: f32,
        refused: Option<ModeRefusal>,
    },
    OutputSteps {
        frames: u32,
        ms: f32,
        wanted: usize,
        refused: Option<ModeRefusal>,
    },
    LastReading,
    #[cfg(target_os = "linux")]
    PipeWireSink {
        node: String,
        frames: u32,
        ms: f32,
        rate: u32,
    },
    #[cfg(target_os = "linux")]
    AlsaRange {
        min: u32,
        max: u32,
        frames: u32,
        ms: f32,
        rate: u32,
    },
    #[cfg(target_os = "linux")]
    AlsaOpenPeriod {
        frames: u32,
        ms: f32,
        rate: u32,
    },
    #[cfg(target_os = "linux")]
    DirectPcm,
    #[cfg(target_os = "linux")]
    VirtualAlsa,
    #[cfg(target_os = "windows")]
    WindowsMinStep {
        ms: f32,
    },
    #[cfg(target_os = "windows")]
    WindowsPassed {
        ms: f32,
        frames: u32,
        default_ms: f32,
    },
    /// A note the audio crate wrote; it stays English.
    #[cfg(any(target_os = "linux", test))]
    Audio(String),
}

/// The mode a refused low-latency request fell back from.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ModeRefusal {
    Exclusive(String),
    SmallestBuffer(String),
}

impl ModeRefusal {
    fn text(&self) -> String {
        match self {
            Self::Exclusive(reason) => {
                t!("app.driver.refused_exclusive", reason = reason).into_owned()
            }
            Self::SmallestBuffer(reason) => {
                t!("app.driver.refused_smallest", reason = reason).into_owned()
            }
        }
    }
}

impl DriverNote {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::InputRate { rate, wanted, asio } => {
                let place = if *asio {
                    t!("app.driver.place_asio")
                } else if cfg!(windows) {
                    t!("app.driver.place_system_windows")
                } else {
                    t!("app.driver.place_system_other")
                };
                t!(
                    "app.driver.input_rate",
                    rate = rate_label(*rate),
                    wanted = rate_label(*wanted),
                    place = place
                )
                .into_owned()
            }
            Self::InputAsioBlock { wanted, frames, ms } => t!(
                "app.driver.input_asio_block",
                wanted = wanted,
                frames = frames,
                ms = format!("{ms:.1}")
            )
            .into_owned(),
            Self::InputBlocks { frames, ms } => {
                let hint = if cfg!(target_os = "windows") {
                    t!("app.driver.hint_asio")
                } else if cfg!(target_os = "linux") {
                    t!("app.driver.hint_alsa")
                } else {
                    t!("app.driver.hint_jack")
                };
                t!(
                    "app.driver.input_blocks",
                    frames = frames,
                    ms = format!("{ms:.1}"),
                    hint = hint
                )
                .into_owned()
            }
            Self::OutputRate { rate, wanted, asio } => {
                let who = if *asio {
                    t!("app.driver.who_asio")
                } else {
                    t!("app.driver.who_shared")
                };
                t!(
                    "app.driver.output_rate",
                    rate = rate_label(*rate),
                    wanted = rate_label(*wanted),
                    who = who
                )
                .into_owned()
            }
            Self::OutputFollowsInput { rate, input_rate } => t!(
                "app.driver.output_follows_input",
                rate = rate_label(*rate),
                input = rate_label(*input_rate),
                place = if cfg!(windows) {
                    t!("app.driver.place_system_windows")
                } else {
                    t!("app.driver.place_system_other")
                }
            )
            .into_owned(),
            Self::RealStyleHeld { frames, ms } => t!(
                "app.driver.real_style_held",
                frames = frames,
                ms = format!("{ms:.1}")
            )
            .into_owned(),
            Self::RealStyleMinimum { ms } => {
                t!("app.driver.real_style_minimum", ms = format!("{ms:.1}")).into_owned()
            }
            Self::AsioOutputBlock {
                wanted,
                frames,
                ms,
                refused,
            } => {
                let mut note = t!(
                    "app.driver.asio_output_block",
                    wanted = wanted,
                    frames = frames,
                    ms = format!("{ms:.1}")
                )
                .into_owned();
                if let Some(refused) = refused {
                    note.push_str(&refused.text());
                }
                note
            }
            Self::OutputSteps {
                frames,
                ms,
                wanted,
                refused,
            } => {
                let mut note = t!(
                    "app.driver.output_steps",
                    frames = frames,
                    ms = format!("{ms:.1}"),
                    wanted = wanted
                )
                .into_owned();
                if let Some(refused) = refused {
                    note.push_str(&refused.text());
                }
                note
            }
            Self::LastReading => t!("app.driver.last_reading").into_owned(),
            #[cfg(target_os = "linux")]
            Self::PipeWireSink {
                node,
                frames,
                ms,
                rate,
            } => t!(
                "app.driver.pipewire_sink",
                node = node,
                frames = frames,
                ms = format!("{ms:.1}"),
                rate = rate_label(*rate)
            )
            .into_owned(),
            #[cfg(target_os = "linux")]
            Self::AlsaRange {
                min,
                max,
                frames,
                ms,
                rate,
            } => t!(
                "app.driver.alsa_range",
                min = min,
                max = max,
                frames = frames,
                ms = format!("{ms:.1}"),
                rate = rate_label(*rate)
            )
            .into_owned(),
            #[cfg(target_os = "linux")]
            Self::AlsaOpenPeriod { frames, ms, rate } => t!(
                "app.driver.alsa_open_period",
                frames = frames,
                ms = format!("{ms:.1}"),
                rate = rate_label(*rate)
            )
            .into_owned(),
            #[cfg(target_os = "linux")]
            Self::DirectPcm => t!("app.driver.direct_pcm").into_owned(),
            #[cfg(target_os = "linux")]
            Self::VirtualAlsa => t!("app.driver.virtual_alsa").into_owned(),
            #[cfg(target_os = "windows")]
            Self::WindowsMinStep { ms } => {
                t!("app.driver.windows_min_step", ms = format!("{ms:.1}")).into_owned()
            }
            #[cfg(target_os = "windows")]
            Self::WindowsPassed {
                ms,
                frames,
                default_ms,
            } => t!(
                "app.driver.windows_passed",
                ms = format!("{ms:.1}"),
                frames = frames,
                default = format!("{default_ms:.1}")
            )
            .into_owned(),
            #[cfg(any(target_os = "linux", test))]
            Self::Audio(text) => text.clone(),
        }
    }
}

fn block_ms(frames: u32, rate: u32) -> f32 {
    frames as f32 / rate.max(1) as f32 * 1000.0
}

/// The result of a stand-alone output check.  No stream is opened, so this
/// can run before the bridge starts and is repeated whenever the device
/// list changes - the answer to "Check driver" after a driver swap.
pub(crate) struct DriverCheck {
    pub(crate) device_id: String,
    pub(crate) name: String,
    pub(crate) result: Result<DriverActual, String>,
    pub(crate) manual: bool,
}

/// What a stand-alone output check will probe: the selected output, and the
/// settings that target's `probe_output` needs.  It is the only part that
/// differs before the thread starts; the thread and its logging are shared.
#[cfg(any(target_os = "windows", target_os = "linux"))]
struct ProbePlan {
    id: String,
    name: String,
    /// Linux: the rate the notes read the step against.
    #[cfg(target_os = "linux")]
    asked_rate: u32,
    /// Linux: what the low-latency switch asks of the graph.
    #[cfg(target_os = "linux")]
    low_latency: bool,
    /// Linux: the normal output buffer, in frames.
    #[cfg(target_os = "linux")]
    buffer_frames: usize,
    /// Linux: whether the chain needs the DSP-safe floor.
    #[cfg(target_os = "linux")]
    dsp_active: bool,
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
impl ProbePlan {
    /// Runs the check this target can do without opening a stream.
    fn probe(&self) -> Result<DriverActual, String> {
        #[cfg(target_os = "windows")]
        {
            probe_output(&self.id)
        }
        #[cfg(target_os = "linux")]
        {
            probe_output(
                &self.id,
                self.asked_rate,
                self.low_latency,
                self.buffer_frames,
                self.dsp_active,
            )
        }
    }
}

/// Where a person changes a device's rate outside RigWerk; the tests build
/// the catalogue's English with it.
#[cfg(test)]
fn system_rate_settings() -> &'static str {
    if cfg!(target_os = "windows") {
        "Windows sound settings (device properties › Advanced)"
    } else {
        "the system's sound settings"
    }
}

impl RigWerkApp {
    /// Re-reads PipeWire's quantum and compares it with the period this output
    /// will ask ALSA for.  Runs at startup, when the device changes and when
    /// the bridge starts, so a collision is visible before any audio flows.
    #[cfg(target_os = "linux")]
    pub(crate) fn refresh_quantum_check(&mut self, log: bool) {
        if matches!(
            self.engine.state,
            EngineState::Starting | EngineState::Running | EngineState::Stopping
        ) {
            return;
        }
        let output = self.selected_output().clone();
        if output.demo || !rigwerk_audio::is_pipewire_device(&output) {
            self.quantum = None;
            self.quantum_checked_key = None;
            return;
        }
        let period = self.cached_output_period(&output.id);
        let next = rigwerk_audio::pipewire_check_output(&output, period);
        let changed = match (&self.quantum, &next) {
            (Some(previous), Some(next)) => {
                previous.quantum != next.quantum
                    || previous.alsa_period != next.alsa_period
                    || previous.fits != next.fits
            }
            (None, None) => false,
            _ => true,
        };
        self.quantum = next;
        self.quantum_checked_key = Some((
            output.id.clone(),
            self.low_latency_output,
            self.output_buffer,
        ));
        if log && changed {
            if let Some(info) = &self.quantum {
                let tone = if info.fits && info.low_latency {
                    LogTone::Green
                } else {
                    LogTone::Amber
                };
                if !self.log.iter().any(|entry| entry.text == info.note) {
                    self.push_log(info.note.clone(), tone);
                }
            }
        }
    }

    /// Once the output runs, keep the graph quantum and the delivered block in
    /// sync. The idle check freezes while Running, so without this the
    /// quantum issue can stick on a pre-start 1024/48 kHz reading after the
    /// bridge has forced a smaller quantum (or the graph rate has moved).
    #[cfg(target_os = "linux")]
    pub(crate) fn refresh_quantum_actual(&mut self) {
        if self.engine.state != EngineState::Running {
            return;
        }
        let output = self.selected_output().clone();
        if output.demo || !rigwerk_audio::is_pipewire_device(&output) {
            return;
        }
        // The delivered block, only once it is the graph's own: a native
        // PipeWire stream publishes the quantum it asked for before its first
        // block, and that is not what the graph runs.
        let frames = if self.snapshot.output_step_reported {
            self.snapshot.output_step_frames
        } else {
            0
        };
        let period = if frames > 0 {
            frames
        } else {
            self.quantum
                .as_ref()
                .map(|info| info.alsa_period)
                .unwrap_or(0)
        };
        let native = rigwerk_audio::is_native_id(&output.id);
        let graph_rate = if self.snapshot.output_rate > 0 {
            self.snapshot.output_rate
        } else {
            self.clock_rate()
        };
        // The step is the graph's own only once it is reported; before that
        // the request is still what the card should show.
        let updated = |info: QuantumInfo| {
            if native && frames > 0 {
                info.with_quantum(frames, graph_rate)
            } else {
                info
            }
        };
        // pw-metadata is a process spawn — at most once a second while live.
        let due = self.quantum_live_at.elapsed() >= std::time::Duration::from_secs(1);
        if due || self.quantum.is_none() {
            self.quantum_live_at = Instant::now();
            self.quantum = rigwerk_audio::pipewire_check_output(&output, period).map(updated);
            return;
        }
        if let Some(info) = self.quantum.clone() {
            let info = updated(info);
            if period > 0 && info.alsa_period != period {
                self.quantum = Some(info.with_period(period));
            } else if native && frames > 0 {
                self.quantum = Some(info);
            }
        }
    }

    /// The rate the clock output runs at: the chosen output rate, or the
    /// sample rate while it follows the input.
    #[cfg(target_os = "linux")]
    pub(crate) fn clock_rate(&self) -> u32 {
        if self.output_rate == 0 {
            self.sample_rate
        } else {
            self.output_rate
        }
    }

    /// The frames the low-latency path asks of the graph, including the
    /// DSP-safe floor.
    #[cfg(target_os = "linux")]
    pub(crate) fn low_latency_frames(&self) -> u32 {
        rigwerk_audio::node_latency_frames(
            true,
            self.output_buffer,
            self.clock_rate(),
            self.engine.shared.dsp_active(),
        )
    }

    /// The period this output will ask for. Cached until the device, the
    /// low-latency switch, or the buffer changes, and never read while the
    /// bridge is opening that same device.
    #[cfg(target_os = "linux")]
    fn cached_output_period(&mut self, device_id: &str) -> u32 {
        if rigwerk_audio::is_native_id(device_id) {
            return rigwerk_audio::node_latency_frames(
                self.low_latency_output,
                self.output_buffer,
                self.clock_rate(),
                self.engine.shared.dsp_active(),
            );
        }
        if let Some((id, low_latency, buffer, period)) = &self.period_cache {
            if id == device_id
                && *low_latency == self.low_latency_output
                && *buffer == self.output_buffer
            {
                return *period;
            }
        }
        let period = rigwerk_audio::planned_output_period(
            device_id,
            self.low_latency_output,
            self.output_buffer,
        );
        self.period_cache = Some((
            device_id.to_owned(),
            self.low_latency_output,
            self.output_buffer,
            period,
        ));
        period
    }

    /// Compares PipeWire once per output setting, and only while the bridge
    /// is not holding the device. A running bridge updates the period from
    /// the snapshot instead of opening the PCM again.
    #[cfg(target_os = "linux")]
    pub(crate) fn refresh_quantum_if_idle(&mut self) {
        if matches!(
            self.engine.state,
            EngineState::Starting | EngineState::Running | EngineState::Stopping
        ) {
            return;
        }
        let output = self.selected_output();
        if output.demo || !rigwerk_audio::is_pipewire_device(output) {
            if self.quantum.is_some() {
                self.quantum = None;
            }
            self.quantum_checked_key = None;
            return;
        }
        let key = (
            output.id.clone(),
            self.low_latency_output,
            self.output_buffer,
        );
        if self.quantum_checked_key.as_ref() == Some(&key) {
            return;
        }
        self.refresh_quantum_check(true);
    }

    /// The PipeWire graph buffer and whether the ALSA buffer fits it.
    /// None off Linux.
    pub(crate) fn graph_buffer_line(&self) -> Option<String> {
        #[cfg(target_os = "linux")]
        {
            let info = self.quantum.as_ref()?;
            if !info.available || info.quantum == 0 {
                return Some(t!("app.driver.graph_unread").into_owned());
            }
            let alsa = if info.alsa_period == 0 {
                t!("app.driver.graph_alsa_unknown").into_owned()
            } else if info.fits {
                t!("app.driver.graph_alsa_fits", samples = info.alsa_period).into_owned()
            } else {
                t!("app.driver.graph_alsa_not_fits", samples = info.alsa_period).into_owned()
            };
            Some(t!("app.driver.graph_line", samples = info.quantum, alsa = alsa).into_owned())
        }
        #[cfg(not(target_os = "linux"))]
        {
            None
        }
    }

    /// The user-facing warning when the ALSA period and quantum collide or the
    /// quantum is too large to call low latency.
    pub(crate) fn quantum_problem(&self) -> Option<String> {
        #[cfg(target_os = "linux")]
        {
            self.quantum
                .as_ref()
                .filter(|info| !info.fits || !info.low_latency)
                .map(|info| info.note.clone())
        }
        #[cfg(not(target_os = "linux"))]
        {
            None
        }
    }

    /// Whether the stand-alone check can read the selected output now: the
    /// bridge is not running and [`Self::driver_probe_plan`] has a check for
    /// it (a real ALSA / PipeWire or WASAPI device; ASIO reads its own driver
    /// while it runs).
    pub(crate) fn output_driver_checkable(&self) -> bool {
        if self.engine.state == EngineState::Running {
            return false;
        }
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            self.driver_probe_plan().is_some()
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            false
        }
    }

    /// Whether the clock output asks for a smaller step than its buffer:
    /// Low latency on Linux, REAL-style or Exclusive on Windows.  An ASIO
    /// output has no such mode.
    pub(crate) fn wants_low_latency_output(&self) -> bool {
        self.selected_output().asio_clsid.is_none()
            && if cfg!(target_os = "windows") {
                self.wasapi_output_mode.wants_low_latency()
            } else {
                self.low_latency_output
            }
    }

    /// The input driver's real rate and block size, once the bridge runs, the
    /// first block has arrived and the graph has reported its rate.  A rate
    /// the native path only asked for is not a reading: the line then says
    /// it is still measuring.
    pub(crate) fn input_actual(&self) -> Option<DriverActual> {
        let rate = self.snapshot.input_rate;
        let frames = self.snapshot.input_block_frames;
        if self.engine.state != EngineState::Running
            || !self.snapshot.input_rate_reported
            || rate == 0
            || frames == 0
        {
            return None;
        }
        let asio = self.active_input().asio_clsid.is_some();
        let mut notes = Vec::new();
        if rate != self.sample_rate {
            notes.push(DriverNote::InputRate {
                rate,
                wanted: self.sample_rate,
                asio,
            });
        }
        if frames as usize != self.buffer_size {
            notes.push(if asio {
                DriverNote::InputAsioBlock {
                    wanted: self.buffer_size,
                    frames,
                    ms: block_ms(frames, rate),
                }
            } else {
                DriverNote::InputBlocks {
                    frames,
                    ms: block_ms(frames, rate),
                }
            });
        }
        let tone = if notes.is_empty() {
            DriverTone::Good
        } else {
            DriverTone::Notice
        };
        Some(DriverActual {
            rate,
            frames,
            notes,
            tone,
        })
    }

    /// The output driver's real rate and step, once the bridge runs and both
    /// have been reported.  A native PipeWire stream publishes the rate and
    /// quantum it asked for first; until the stream and its first block make
    /// them readings, there is no driver reading to show and this falls back
    /// to a stand-alone check or the last reading.
    pub(crate) fn output_actual(&self) -> Option<DriverActual> {
        let rate = self.snapshot.output_rate;
        let frames = self.snapshot.output_step_frames;
        if self.engine.state != EngineState::Running
            || !self.snapshot.output_rate_reported
            || !self.snapshot.output_step_reported
            || rate == 0
            || frames == 0
        {
            // Stopped, or a running stream that has not reported its own
            // rate and step yet: prefer a fresh stand-alone check, then the
            // last real reading from a running bridge.  A failed check is not
            // a driver failure — the bridge itself may play fine — so it
            // falls through instead of replacing the reading with
            // "unavailable".
            let selected = self.selected_output().id.as_str();
            if let Some(check) = self.driver_probe.as_ref() {
                if check.device_id == selected {
                    if let Ok(actual) = &check.result {
                        return Some(actual.clone());
                    }
                }
            }
            if let Some((device_id, actual)) = &self.last_output_driver {
                if device_id == selected {
                    let mut actual = actual.clone();
                    actual.notes.push(DriverNote::LastReading);
                    return Some(actual);
                }
            }
            return None;
        }
        let mode = &self.snapshot.output_mode;
        let opened = self.snapshot.opened_output_mode;
        let asio = self.selected_output().asio_clsid.is_some();
        let mut notes = Vec::new();

        let input_rate = self.snapshot.input_rate;
        if self.output_rate > 0 && rate != self.output_rate {
            notes.push(DriverNote::OutputRate {
                rate,
                wanted: self.output_rate,
                asio,
            });
        } else if self.output_rate == 0 && input_rate > 0 && rate != input_rate {
            notes.push(DriverNote::OutputFollowsInput { rate, input_rate });
        }

        if opened == Some(OutputMode::RealStyle) {
            // REAL-style asks for the driver's smallest step, not the chosen
            // buffer; only a step above it, or a driver with no smaller step
            // at all, is worth a word.
            if mode.contains("another app holds") {
                notes.push(DriverNote::RealStyleHeld {
                    frames,
                    ms: block_ms(frames, rate),
                });
            } else if mode.contains("no smaller step") {
                notes.push(DriverNote::RealStyleMinimum {
                    ms: block_ms(frames, rate),
                });
            }
        } else if opened == Some(OutputMode::Exclusive) {
            // Exclusive uses the driver's exclusive period, not the chosen
            // shared output buffer.  A size mismatch is expected and not a
            // shared-mode mixing note.
        } else if opened == Some(OutputMode::LowLatency) {
            // Low latency deliberately asks for a different size than the
            // manual output buffer, so a difference is not a surprise here.
        } else if frames as usize != self.output_buffer {
            let refused = mode
                .split("Exclusive refused: ")
                .nth(1)
                .map(|reason| ModeRefusal::Exclusive(reason.to_owned()))
                .or_else(|| {
                    mode.split("Shared, smallest buffer refused: ")
                        .nth(1)
                        .map(|reason| ModeRefusal::SmallestBuffer(reason.to_owned()))
                });
            notes.push(if asio {
                DriverNote::AsioOutputBlock {
                    wanted: self.output_buffer,
                    frames,
                    ms: block_ms(frames, rate),
                    refused,
                }
            } else {
                DriverNote::OutputSteps {
                    frames,
                    ms: block_ms(frames, rate),
                    wanted: self.output_buffer,
                    refused,
                }
            });
        }
        let tone = if notes.is_empty() {
            DriverTone::Good
        } else {
            DriverTone::Notice
        };
        Some(DriverActual {
            rate,
            frames,
            notes,
            tone,
        })
    }

    /// Once per bridge start, as soon as both sides are known: a log line
    /// for each side that does not run as chosen.
    pub(crate) fn check_driver_settings(&mut self) {
        if self.driver_checked {
            return;
        }
        let (Some(input), Some(output)) = (self.input_actual(), self.output_actual()) else {
            return;
        };
        self.driver_checked = true;
        for (side, actual) in [("Input", input), ("Output", output)] {
            if !actual.notes.is_empty() {
                self.push_log(
                    format!(
                        "{side} driver runs {} · {} smp, not as chosen — hover its DRIVER line for why.",
                        rate_label(actual.rate),
                        actual.frames
                    ),
                    LogTone::Amber);
            }
        }
        if let Some(text) = self.quantum_problem() {
            if !self.log.iter().any(|entry| entry.text == text) {
                self.push_log(text, LogTone::Amber);
            }
        }
    }

    /// Keeps the true output reading for the stopped DRIVER line, so Stop
    /// does not turn a working REAL-style driver back into a warning.
    pub(crate) fn remember_output_driver(&mut self) {
        if self.engine.state != EngineState::Running {
            return;
        }
        let device_id = self.selected_output().id.clone();
        let Some(actual) = self.output_actual() else {
            return;
        };
        let changed = self
            .last_output_driver
            .as_ref()
            .is_none_or(|(id, previous)| {
                id != &device_id
                    || previous.rate != actual.rate
                    || previous.frames != actual.frames
                    || previous.tone != actual.tone
            });
        if changed {
            self.last_output_driver = Some((device_id, actual));
        }
    }

    /// The stand-alone check this target can run for the selected output, or
    /// None when that output has nothing to probe without opening it: a demo
    /// row, an ASIO driver (it reads itself while it runs), or a Windows
    /// backend that is not WASAPI.
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    fn driver_probe_plan(&self) -> Option<ProbePlan> {
        let output = self.selected_output();
        if output.demo || output.asio_clsid.is_some() {
            return None;
        }
        #[cfg(target_os = "windows")]
        {
            if !output.backend.eq_ignore_ascii_case("WASAPI") {
                return None;
            }
        }
        Some(ProbePlan {
            id: output.id.clone(),
            name: output.name.clone(),
            #[cfg(target_os = "linux")]
            asked_rate: if self.output_rate == 0 {
                self.sample_rate
            } else {
                self.output_rate
            },
            #[cfg(target_os = "linux")]
            low_latency: self.low_latency_output,
            #[cfg(target_os = "linux")]
            buffer_frames: self.output_buffer,
            #[cfg(target_os = "linux")]
            dsp_active: self.engine.shared.dsp_active(),
        })
    }

    /// Checks the selected output's driver on its own thread.  It only asks
    /// the target's driver API which engine steps the output allows; no stream
    /// is opened, so this is safe before the bridge runs and costs no audio.
    pub(crate) fn start_output_driver_check(&mut self, manual: bool) {
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            if matches!(
                self.engine.state,
                EngineState::Running | EngineState::Starting | EngineState::Stopping
            ) {
                if manual {
                    self.push_log(
                        "Stop the bridge before checking its output driver.",
                        LogTone::Amber,
                    );
                }
                return;
            }
            if self.driver_probe_job.is_some() {
                return;
            }
            let Some(plan) = self.driver_probe_plan() else {
                return;
            };
            let (sender, receiver) = mpsc::channel();
            let log_name = plan.name.clone();
            let spawned = thread::Builder::new()
                .name("rigwerk-driver-check".to_owned())
                .spawn(move || {
                    let result = plan.probe();
                    let _ = sender.send(DriverCheck {
                        device_id: plan.id,
                        name: plan.name,
                        result,
                        manual,
                    });
                });
            match spawned {
                Ok(_) => {
                    if manual {
                        self.push_log(
                            format!("Checking {log_name}'s output driver…"),
                            LogTone::Blue,
                        );
                    }
                    self.driver_probe_job = Some(receiver);
                }
                Err(error) => {
                    if manual {
                        self.push_log(
                            format!("Could not start the driver check: {error}"),
                            LogTone::Amber,
                        );
                    }
                }
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            let _ = manual;
        }
    }

    /// Picks up a finished stand-alone check and logs it when the person
    /// asked for it, or when it found a problem they need to know about.
    pub(crate) fn poll_output_driver_check(&mut self) {
        let received = self.driver_probe_job.as_ref().map(|job| job.try_recv());
        match received {
            Some(Ok(check)) => {
                self.driver_probe_job = None;
                let name = check.name.clone();
                // A check at launch or after a device change is news only
                // when it found the smaller REAL-style step; a manual check
                // always reports its result.
                let first_look = self
                    .driver_probe
                    .as_ref()
                    .is_none_or(|previous| previous.device_id != check.device_id);
                match &check.result {
                    Ok(actual)
                        if check.manual || (first_look && actual.tone == DriverTone::Good) =>
                    {
                        self.push_log(
                            format!(
                                "{name}: driver verified — smallest step {} smp ({:.1} ms).",
                                actual.frames,
                                block_ms(actual.frames, actual.rate)
                            ),
                            LogTone::Green,
                        );
                    }
                    Ok(_) => {}
                    Err(reason) => {
                        let message = format!("{name}: {reason}");
                        if !self.log.iter().any(|entry| entry.text == message) {
                            self.push_log(message, LogTone::Amber);
                        }
                    }
                }
                self.driver_probe = Some(check);
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.driver_probe_job = None;
            }
            Some(Err(TryRecvError::Empty)) => {}
            None => {}
        }
    }

    /// Keeps the stand-alone output check pointed at the selected device: it
    /// runs once at launch, again when another output is chosen, and after
    /// the device list changes.
    pub(crate) fn watch_output_driver(&mut self) {
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            if self.driver_probe_job.is_some() {
                return;
            }
            if matches!(
                self.engine.state,
                EngineState::Preview
                    | EngineState::Starting
                    | EngineState::Running
                    | EngineState::Stopping
            ) {
                return;
            }
            let Some(plan) = self.driver_probe_plan() else {
                return;
            };
            if self
                .driver_probe
                .as_ref()
                .is_some_and(|check| check.device_id == plan.id)
            {
                return;
            }
            self.start_output_driver_check(false);
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            return;
        }
    }
}

/// A cpal device id is stored as `WASAPI:{endpoint}` (the host name, then the
/// endpoint).  Windows' device enumerator wants only the endpoint part.
#[cfg(any(target_os = "windows", test))]
fn wasapi_endpoint(device_id: &str) -> &str {
    device_id
        .strip_prefix("WASAPI:")
        .or_else(|| device_id.split_once(':').map(|(_, rest)| rest))
        .unwrap_or(device_id)
}

/// A stand-alone ALSA check: the rate the output defaults to, the period range
/// the driver reports, and what the low-latency switch will ask for.  No stream
/// is opened, so it is safe before the bridge starts.
#[cfg(target_os = "linux")]
fn probe_output(
    id: &str,
    asked_rate: u32,
    low_latency: bool,
    buffer_frames: usize,
    dsp_active: bool,
) -> Result<DriverActual, String> {
    use cpal::traits::{DeviceTrait, HostTrait};

    if rigwerk_audio::is_native_id(id) {
        let frames =
            rigwerk_audio::node_latency_frames(low_latency, buffer_frames, asked_rate, dsp_active);
        let rate = asked_rate.max(1);
        let node = rigwerk_audio::linux_node_name(id).unwrap_or(id);
        let mut notes = vec![DriverNote::PipeWireSink {
            node: node.to_owned(),
            frames,
            ms: block_ms(frames, rate),
            rate,
        }];
        let quantum_device = rigwerk_audio::DeviceItem {
            id: id.to_owned(),
            name: String::new(),
            backend: "PIPEWIRE".to_owned(),
            channels: 2,
            demo: false,
            preferred: false,
            asio_clsid: None,
        };
        let mut tone = DriverTone::Good;
        if let Some(info) = rigwerk_audio::pipewire_check_output(&quantum_device, frames) {
            let low = info.fits && info.low_latency;
            notes.push(DriverNote::Audio(info.note));
            if !low {
                tone = DriverTone::Notice;
            }
        }
        return Ok(DriverActual {
            rate,
            frames,
            notes,
            tone,
        });
    }

    let device_id: cpal::DeviceId = id
        .parse()
        .map_err(|error| format!("Output device id: {error}"))?;
    let host =
        cpal::host_from_id(device_id.host()).map_err(|error| format!("Output host: {error}"))?;
    let device = host
        .device_by_id(&device_id)
        .ok_or_else(|| "The selected output disappeared".to_owned())?;
    let config = device
        .default_output_config()
        .map_err(|error| format!("No usable output configuration: {error}"))?;
    let rate = config.sample_rate();
    let frames = rigwerk_audio::smallest_output_buffer(&config, 32) as u32;
    let direct = rigwerk_audio::alsa_pcm_is_direct(id);
    let mut notes = Vec::new();
    match config.buffer_size() {
        cpal::SupportedBufferSize::Range { min, max } => {
            notes.push(DriverNote::AlsaRange {
                min: *min,
                max: *max,
                frames,
                ms: block_ms(frames, rate),
                rate,
            });
        }
        cpal::SupportedBufferSize::Unknown => {
            notes.push(DriverNote::AlsaOpenPeriod {
                frames,
                ms: block_ms(frames, rate),
                rate,
            });
        }
    }
    if direct {
        notes.push(DriverNote::DirectPcm);
    } else {
        notes.push(DriverNote::VirtualAlsa);
    }
    let quantum_device = rigwerk_audio::DeviceItem {
        id: id.to_owned(),
        name: String::new(),
        backend: "ALSA".to_owned(),
        channels: 0,
        demo: false,
        preferred: false,
        asio_clsid: None,
    };
    let mut tone = if direct {
        DriverTone::Good
    } else {
        DriverTone::Notice
    };
    if let Some(info) = rigwerk_audio::pipewire_check_output(&quantum_device, frames) {
        let low = info.fits && info.low_latency;
        notes.push(DriverNote::Audio(info.note));
        if !low {
            tone = DriverTone::Notice;
        }
    }
    Ok(DriverActual {
        rate,
        frames,
        notes,
        tone,
    })
}

/// A stand-alone check of one output driver: its real rate and the smallest
/// step it allows.  Notes say what that means for REAL-style.
#[cfg(target_os = "windows")]
fn probe_output(id: &str) -> Result<DriverActual, String> {
    let info = rigwerk_audio::probe_output_driver(wasapi_endpoint(id))?;
    let rate = info.rate;
    let min = info.min_frames;
    let default = info.default_frames;
    let mut notes = Vec::new();
    let tone = if min >= default {
        notes.push(DriverNote::WindowsMinStep {
            ms: block_ms(min, rate),
        });
        DriverTone::Notice
    } else {
        notes.push(DriverNote::WindowsPassed {
            ms: block_ms(min, rate),
            frames: min,
            default_ms: block_ms(default, rate),
        });
        DriverTone::Good
    };
    Ok(DriverActual {
        rate,
        frames: min,
        notes,
        tone,
    })
}

#[cfg(test)]
mod tests;

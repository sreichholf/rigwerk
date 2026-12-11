//! Input and output are separate clocks.  The ring absorbs the drift
//! between them.
//!
//! A callback allocates nothing, takes no blocking lock, and must not let
//! a panic unwind into the host.

// The test-support build compiles the test modules into a normal library;
// their `#[test]` functions and modules are `pub`, so this still covers them.
#![cfg_attr(not(test), forbid(dead_code))]

pub use rigwerk_core::{delay, rt_guard};
pub use rigwerk_plugins::{clap, lv2, plugins, vst3};

#[cfg(test)]
mod integration;

pub mod asio_panel;
pub mod bridge;
pub mod cab;
pub mod calibration;
pub mod compressor;
pub mod denormal;
pub mod devices;
pub mod double;
mod dynamics;
pub mod engine;
pub mod eq;
pub mod extra_output;
pub mod file_input;
pub mod nam;
pub mod onset;
#[cfg(target_os = "windows")]
pub use extra_output::is_generic_extra_output;
pub use extra_output::is_vb_cable_render;
pub use extra_output::EXTRA_OUTPUT_DRIFT_LIMIT_PPM;
pub use file_input::{InputFileInfo, InputFileStatus};
pub mod gate;
pub mod input;
pub mod limiter;
pub mod loudness;
pub mod metronome;
pub mod mixer;
pub mod output;
pub mod output_map;
pub mod panic_guard;
pub mod path;
pub mod pitch;
pub mod placement;
pub use plugins::mark_main_thread;
#[cfg(any(test, feature = "test-support"))]
pub use plugins::{set_test_loader, TEST_PATH};
pub mod record;
pub mod resampler;
pub mod ring;
pub mod scope;
pub mod serde_util;
pub mod shared;
pub mod thread_priority;
pub mod tuner;
pub mod types;

#[cfg(target_os = "windows")]
pub mod win;

#[cfg(any(target_os = "linux", test))]
pub mod linux;

#[cfg(target_os = "windows")]
pub use win::wasapi::probe as probe_output_driver;

#[cfg(test)]
pub mod hardware_tests;

pub use asio_panel::AsioPanelSide;
pub use cab::{
    CabControls, CabNote, CabSettings, CAB_MAX_HIGH_CUT_HZ, CAB_MAX_LEVEL_DB, CAB_MAX_LOW_CUT_HZ,
    CAB_MAX_MS, CAB_MAX_TAPS, CAB_MIN_LEVEL_DB,
};
pub use calibration::{
    analyze_channels, click_waveform, round_trip_ms, CalibrationFailure, CalibrationState,
    MAX_ROUND_TRIP_MS,
};
pub use compressor::{
    CompressorSettings, MAX_ATTACK_MS as COMP_MAX_ATTACK_MS, MAX_KNEE_DB as COMP_MAX_KNEE_DB,
    MAX_MAKEUP_DB as COMP_MAX_MAKEUP_DB, MAX_RATIO as COMP_MAX_RATIO,
    MAX_RELEASE_MS as COMP_MAX_RELEASE_MS, MAX_THRESHOLD_DB as COMP_MAX_THRESHOLD_DB,
    MIN_ATTACK_MS as COMP_MIN_ATTACK_MS, MIN_KNEE_DB as COMP_MIN_KNEE_DB,
    MIN_MAKEUP_DB as COMP_MIN_MAKEUP_DB, MIN_RATIO as COMP_MIN_RATIO,
    MIN_RELEASE_MS as COMP_MIN_RELEASE_MS, MIN_THRESHOLD_DB as COMP_MIN_THRESHOLD_DB,
};
pub use devices::device_choice_label;
pub use devices::is_low_latency_device;
pub use devices::placeholder_inventory;
pub use devices::scan_devices;
pub use devices::scan_devices_from;
pub use double::{DoubleSettings, DOUBLE_MAX_DELAY_MS, DOUBLE_MAX_DRIFT_MS, DOUBLE_MIN_DELAY_MS};
pub use engine::AudioEngine;
pub use eq::{
    BandKind, EqBand, EqSettings, EqSlot, BANDS as EQ_BANDS, MAX_GAIN_DB as EQ_MAX_GAIN_DB,
    MAX_Q as EQ_MAX_Q, MIN_Q as EQ_MIN_Q,
};
pub use gate::{
    GateKey, GateSettings, MAX_ATTACK_MS as GATE_MAX_ATTACK_MS, MAX_HOLD_MS as GATE_MAX_HOLD_MS,
    MAX_HYSTERESIS_DB as GATE_MAX_HYSTERESIS_DB, MAX_RANGE_DB as GATE_MAX_RANGE_DB,
    MAX_RELEASE_MS as GATE_MAX_RELEASE_MS, MAX_THRESHOLD_DB as GATE_MAX_THRESHOLD_DB,
    MIN_ATTACK_MS as GATE_MIN_ATTACK_MS, MIN_HOLD_MS as GATE_MIN_HOLD_MS,
    MIN_HYSTERESIS_DB as GATE_MIN_HYSTERESIS_DB, MIN_RANGE_DB as GATE_MIN_RANGE_DB,
    MIN_RELEASE_MS as GATE_MIN_RELEASE_MS, MIN_THRESHOLD_DB as GATE_MIN_THRESHOLD_DB,
};
#[cfg(any(test, feature = "test-support"))]
pub use limiter::safety_ceiling_linear;
pub use limiter::{SAFETY_CEILING_DB, SAFETY_GR_DB};
#[cfg(target_os = "linux")]
pub use linux::alsa::alsa_pcm_is_direct;
#[cfg(target_os = "linux")]
pub use linux::alsa::{planned_output_period, smallest_output_buffer};
#[cfg(target_os = "linux")]
pub use linux::hotplug;
#[cfg(target_os = "linux")]
pub use linux::native::registry as pipewire_registry;
#[cfg(target_os = "linux")]
pub use linux::native::{
    dsp_safe_frames, is_native_id, node_latency_frames, node_name as linux_node_name,
};
#[cfg(target_os = "linux")]
pub use linux::pipewire::{
    check_output as pipewire_check_output, is_pipewire_device, recover_stale_quantum,
};
pub use loudness::LoudnessReading;
pub use loudness::SILENCE_LUFS;
pub use metronome::{clamp_click_level_db, clamp_metronome_bpm, click_level_gain};
pub use metronome::{
    ClickRhythm, CLICK_LEVEL_DEFAULT_DB, CLICK_LEVEL_MAX_DB, CLICK_LEVEL_MIN_DB, CLICK_RHYTHMS,
    METRONOME_BPM_DEFAULT, METRONOME_BPM_MAX, METRONOME_BPM_MIN,
};
#[cfg(any(test, feature = "test-support"))]
pub use mixer::OutputMixer;
pub use nam::{
    LegacyNamSettings, NamBlockControls, NamBlockSettings, NamPosition, NamStack, MAX_NAM_BLOCKS,
    NAM_MAX_TRIM_DB, NAM_MIN_TRIM_DB, NAM_SOFT_LIMIT,
};
pub use output_map::low_bits;
pub use output_map::PATH_TRIM_MAX_MS;
pub use output_map::{
    AlignmentReport, ChannelMap, MapPreset, MixSide, OutputDeviceSettings, PathMapSettings,
    UnusedChannels, DEVICE_LEVEL_MAX_DB, DEVICE_LEVEL_MIN_DB, LOUDNESS_TARGET_DEFAULT_LUFS,
    LOUDNESS_TARGET_MAX_LUFS, LOUDNESS_TARGET_MIN_LUFS, LOUDNESS_TRIM_MAX_DB, MAX_EXTRA_OUTPUTS,
    MAX_OUTPUT_CHANNELS, VIRTUAL_OUTPUT_ID, VIRTUAL_OUTPUT_NAME,
};
pub use path::sanitize_path_pan;
pub use path::PathState;
pub use path::{pan_gains, path_level_gain};
pub use path::{
    sanitize_path_level, sanitize_path_match, sanitize_send, DspTime, LockStats, PathFeed, PathMix,
    PluginLockReport, MAX_PATHS, PATH_LEVEL_MAX_DB, PATH_LEVEL_MIN_DB, PATH_MATCH_MAX_DB,
    SEND_OFF_DB,
};
pub use pitch::pitch_latency_samples;
pub use pitch::{
    PitchEngine, PitchMode, PitchSettings, PITCH_MAX_CENTS, PITCH_MAX_DELAY_MS,
    PITCH_MAX_SEMITONES, PITCH_MIN_CENTS, PITCH_MIN_DELAY_MS, PITCH_MIN_SEMITONES,
};
pub use placement::StagePlacement;
#[cfg(any(test, feature = "test-support"))]
pub use plugins::vst3_fixture;
pub use plugins::PluginHandle;
pub use plugins::MAX_ALIGN;
pub use plugins::MAX_EFFECTS;
pub use plugins::{
    PluginFormat, PluginLog, PluginLogSeverity, PluginParamView, PluginPref, PluginView,
};
pub use record::{
    dry_take_path, DryInput, DryTake, RecordEvent, RecordPhase, RecordSource, RecordStatus,
    TakeStart,
};
#[cfg(any(test, feature = "test-support"))]
pub use shared::claim_main_thread;
pub use shared::CallbackFailure;
pub use shared::{ExtraOutputLink, ExtraOutputPlan, SCOPE_LEN};
pub use tuner::{
    cents_to_ratio, note_name, octave, tuning_index, TuneState, TunerAnalysis, TunerChannel,
    TunerFrame, TunerTolerance, Tuning, TuningGroup, DEFAULT_PRESET_ID, TAP_COPY_FRAMES, TUNINGS,
};
#[cfg(any(test, feature = "test-support"))]
pub use tuner::{tuning_by_id, TunerReading};
#[cfg(target_os = "linux")]
pub use types::QuantumInfo;
pub use types::{
    BufferMode, DeviceItem, EngineState, Inventory, OutputMode, Snapshot, StartConfig,
    WasapiOutputMode,
};

// The audio tests check the callbacks' allocation counters in this crate's
// test binary.  The bin installs its own for the production binary.
#[cfg(all(test, debug_assertions))]
#[global_allocator]
static ALLOCATOR: rigwerk_core::rt_guard::GuardAllocator = rigwerk_core::rt_guard::GuardAllocator;

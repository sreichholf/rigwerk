//! One effect chain per signal path (VST3, CLAP, LV2).
//!
//! The UI holds descriptors and [`PluginHandle`]s, never a processor.  No
//! lock is shared with the audio thread, which never loads or destroys a
//! plugin.  A slot it may still be inside (`process` never returned) is
//! leaked, not destroyed.

pub mod audio_thread;
pub mod chain;
#[cfg(any(test, feature = "test-support"))]
pub mod fixtures;
pub mod handle;
pub mod host;
pub mod link;
pub mod load;
pub mod lock;
pub mod log;
pub mod model;
pub mod pause;
pub mod pref;
pub mod queue;
pub mod slot;
pub mod state;
pub mod thread;
pub mod transfer;

use std::sync::atomic::{AtomicBool, Ordering};

pub use audio_thread::{on_audio_thread, AudioThreadScope};
pub use lock::LockStats;

/// The most audio ports one effect may declare, shared by the CLAP host and
/// the LV2 scan.  More than this is a scan error for LV2 and a load error for
/// CLAP.
pub const MAX_AUDIO_PORTS: usize = 32;

/// The largest latency, in frames, one effect may report: the size the
/// alignment delay lines are built for (about 170 ms at 192 kHz).  A larger
/// report is clamped, so a broken value cannot blow up the alignment.
pub const MAX_ALIGN: u32 = 1 << 15;

/// Clamps a latency a plugin reported to [`MAX_ALIGN`].  Call it where the
/// value is read, on the main thread: the first clamp is logged.
pub fn clamp_latency(latency: u32) -> u32 {
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if latency > MAX_ALIGN {
        if !LOGGED.swap(true, Ordering::Relaxed) {
            eprintln!("[plugins] a plugin reports {latency} samples of latency; using {MAX_ALIGN}");
        }
        MAX_ALIGN
    } else {
        latency
    }
}

#[cfg(any(test, feature = "test-support"))]
pub use pref::PluginState;
pub use pref::{PluginFormat, PluginParamPref, PluginParamView, PluginPref, PluginView};

#[cfg(any(test, feature = "test-support"))]
pub use chain::ChainRuntime;
pub use chain::{release_slot, ChainHome, ChainLease, MAX_EFFECTS};
pub use handle::PluginHandle;
#[cfg(any(test, feature = "test-support"))]
pub use handle::{LoadedPlugin, Outcome, Saved};
pub use link::{
    ClapFailure, Lv2Failure, ParamIds, ParamOut, PluginShared, ProcessFailure, RESTART_ACTIVATION,
};
pub use load::{
    apply_parameter_changes, merge_synced_params, Capture, ParamChange, Restore, MAX_BLOCK,
    MAX_STATE_BLOB,
};
#[cfg(any(test, feature = "test-support"))]
pub use load::{set_test_loader, TestLoaderGuard, TEST_PATH};
pub use log::{PluginLog, PluginLogSeverity};
pub use model::{ChainModel, ReloadPlan};
pub use pause::PauseStep;
#[cfg(any(test, feature = "test-support"))]
pub use pause::PAUSE_STALL;
#[cfg(any(test, feature = "test-support"))]
pub use slot::SlotControls;
pub use slot::{Slot, SlotLink, SlotPark};
#[cfg(any(test, feature = "test-support"))]
pub use slot::{RELOAD_LIMIT, RELOAD_WINDOW_MS};
pub use state::StateSave;
#[cfg(any(test, feature = "test-support"))]
pub use thread::{claim_main_thread_for_test, MainThreadClaim};
pub use thread::{
    is_main_thread, mark_main_thread, may_destroy_plugins_here, recorded_main_thread,
};
pub use transfer::{param_transfer, ParamReceiver, ParamSender, Retry};

#[cfg(any(test, feature = "test-support"))]
pub use fixtures::{lv2_fixture, vst3_fixture};
#[cfg(any(test, feature = "test-support"))]
pub use slot::tracked_slots_alive;

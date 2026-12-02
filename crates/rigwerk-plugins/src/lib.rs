//! CLAP, LV2 and VST3 hosting and the plugin chain.
//!
//! The chain is built on the UI thread and hands a slot to the audio thread.
//! Load, scan and destroy stay on the UI thread; the callback only runs a
//! slot whose processor was already activated.

#![cfg_attr(not(test), forbid(dead_code))]

pub mod clap;
pub mod lv2;
pub mod plugins;
pub mod vst3;

pub use plugins::{PluginFormat, PluginView};

#[cfg(any(test, feature = "test-support"))]
pub use plugins::{lv2_fixture, set_test_loader, vst3_fixture, TEST_PATH};

/// The CLAP main thread is process-wide.  Test cases claim it for the calling
/// thread and must not overlap.  The thread id is restored before the serial
/// lock is released.
#[cfg(any(test, feature = "test-support"))]
pub fn claim_main_thread() -> MainClaim {
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let serial = SERIAL.lock().unwrap_or_else(|poison| poison.into_inner());
    MainClaim {
        _thread: plugins::claim_main_thread_for_test(),
        _serial: serial,
    }
}

#[cfg(any(test, feature = "test-support"))]
pub struct MainClaim {
    // Dropped first, while `serial` is still held.
    _thread: plugins::MainThreadClaim,
    _serial: std::sync::MutexGuard<'static, ()>,
}

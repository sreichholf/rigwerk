//! CLAP effect host.  `instance` is the UI-thread half, through
//! `PluginHandle`; `processor` is the audio-thread half the slot owns.
//! They share no lock: values cross in the transfer queues, and a restart
//! waits until the pause handshake has stopped the processor.

pub mod gui;
pub mod host;
pub mod instance;
pub mod module;
pub mod ports;
pub mod processor;
pub mod scan;
pub mod state;

#[cfg(any(test, feature = "test-support"))]
pub mod tests;

pub use gui::{ParentWindow, ResizeHints, WindowApi};
pub use host::{GuiVisibility, HostState};
pub use instance::{ClapInstance, ClapLoaded};
pub use processor::ClapProcessor;
pub use scan::{
    scan_bundle, scan_library, scan_library_isolated, scan_roots, write_scan_file, ClapCandidate,
    CHILD_EXIT_ABANDONED, CHILD_EXIT_UNWRITABLE,
};

use std::ffi::{c_char, CStr};

fn cstring(pointer: *const c_char) -> String {
    if pointer.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(pointer) }
            .to_string_lossy()
            .into_owned()
    }
}

//! LV2 effect host on `lv2-sys` and its own Turtle parser.  No lilv.
//!
//! The scan lists a bundle without loading its binary.  The URID map is one
//! process-wide table and answers from the audio thread without a lock.
//! `work` runs on one process-wide thread once an instance is registered; a
//! restore's requests run on the UI thread before that, and what is left at
//! teardown after it.

pub mod host;
pub mod instance;
pub mod module;
pub mod ports;
pub mod processor;
pub mod scan;
pub mod state;
pub mod ttl;
pub mod urid;
pub mod worker;

#[cfg(test)]
pub mod tests;

pub use instance::{Lv2Instance, Lv2Loaded};
pub use processor::Lv2Processor;
pub use scan::{scan_bundle, scan_library, scan_roots, Lv2Candidate};

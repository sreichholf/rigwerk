//! Types both the audio engine and the plugin chain run on the sample path.

pub mod delay;
pub mod rt_guard;

// The guard's tests count allocations in this crate's test binary.  A normal
// build never installs this; only `main.rs` does, for the bin.
#[cfg(all(test, debug_assertions))]
#[global_allocator]
static ALLOCATOR: rt_guard::GuardAllocator = rt_guard::GuardAllocator;

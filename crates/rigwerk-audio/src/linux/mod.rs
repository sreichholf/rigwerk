//! PipeWire is the client path.  `hw:` and `plughw:` are exclusive ALSA.
//! JACK runs only when cpal provides a host.

pub mod alsa;
#[cfg(target_os = "linux")]
pub mod duplex;
#[cfg(target_os = "linux")]
pub mod hotplug;
#[cfg(target_os = "linux")]
pub mod native;
pub mod pipewire;
#[cfg(target_os = "linux")]
pub mod sink_monitor;

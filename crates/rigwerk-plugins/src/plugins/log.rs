//! A plugin log line, format-neutral.  A plugin may write one from its
//! process thread, so the UI compares the sequence to skip a line it
//! already read.

/// The severities a plugin log line can carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginLogSeverity {
    Warning,
    Error,
    Fatal,
    HostMisbehaving,
    PluginMisbehaving,
}

/// One line a plugin logged, as the UI reads it.  Only the latest is kept,
/// so a slot may replace one the UI has not read yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginLog {
    pub severity: PluginLogSeverity,
    pub message: String,
    /// The stored line was cut to the slot's length.
    pub truncated: bool,
    /// Advances with every message a host stored, so the UI can tell a new
    /// line from the one it already read.
    pub sequence: u64,
}

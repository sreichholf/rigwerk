//! Desktop-wide `clock.force-quantum` through `pw-metadata`.  It pins every
//! app on the graph, so it stays behind the low-latency control.  Node
//! latency for our own streams is set separately.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use crate::audio::types::DeviceItem;
#[cfg(target_os = "linux")]
use crate::audio::types::QuantumInfo;

use super::alsa::{alsa_pcm_is_default, alsa_pcm_name};

#[cfg(target_os = "linux")]
pub(crate) const LOW_QUANTUM: u32 = crate::audio::types::PIPEWIRE_LOW_QUANTUM;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct State {
    pub(crate) quantum: u32,
    pub(crate) rate: u32,
}

pub(crate) fn is_pipewire_pcm(device_id: &str) -> bool {
    alsa_pcm_name(device_id)
        .to_ascii_lowercase()
        .contains("pipewire")
}

/// `default` is PipeWire only when ALSA's default plugin says so.  A
/// running socket is not enough: Pulse often leaves one while
/// `pcm.!default` is still `type pulse`.  Forcing the graph there pins
/// the wrong server.
pub(crate) fn is_pipewire_endpoint(device_id: &str, name: &str) -> bool {
    if is_pipewire_pcm(device_id) || name.to_ascii_lowercase().contains("pipewire") {
        return true;
    }
    alsa_pcm_is_default(device_id) && default_plugin_is_pipewire()
}

/// Later blocks win: `/etc/asound.conf` and `~/.asoundrc` override
/// `alsa.conf.d`.
pub(crate) fn default_pcm_is_pipewire(config: &str) -> bool {
    let mut last = false;
    let mut search_from = 0;
    let lower = config.to_ascii_lowercase();
    while let Some(rel) = lower[search_from..].find("pcm.!default") {
        let start = search_from + rel;
        let after = &config[start + "pcm.!default".len()..];
        let Some(brace) = after.find('{') else {
            break;
        };
        if after[..brace].chars().any(|c| !c.is_whitespace()) {
            search_from = start + "pcm.!default".len();
            continue;
        }
        let body_start = start + "pcm.!default".len() + brace + 1;
        let Some(end) = config[body_start..].find('}') else {
            break;
        };
        last = block_type_is_pipewire(&lower[body_start..body_start + end]);
        search_from = body_start + end;
    }
    last
}

fn block_type_is_pipewire(body_lower: &str) -> bool {
    for line in body_lower.lines() {
        let line = line.split('#').next().unwrap_or(line);
        let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.contains("typepipewire") {
            return true;
        }
    }
    false
}

fn default_plugin_is_pipewire() -> bool {
    static CACHE: OnceLock<bool> = OnceLock::new();
    *CACHE.get_or_init(|| {
        let mut combined = String::new();
        for dir in ["/usr/share/alsa/alsa.conf.d", "/etc/alsa/conf.d"] {
            append_conf_dir(&mut combined, Path::new(dir));
        }
        append_file(&mut combined, Path::new("/etc/asound.conf"));
        if let Some(home) = env::var_os("HOME") {
            append_file(&mut combined, Path::new(&home).join(".asoundrc").as_path());
        }
        default_pcm_is_pipewire(&combined)
    })
}

fn append_conf_dir(combined: &mut String, dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "conf"))
        .collect();
    paths.sort();
    for path in paths {
        append_file(combined, &path);
    }
}

fn append_file(combined: &mut String, path: &Path) {
    if let Ok(text) = fs::read_to_string(path) {
        combined.push('\n');
        combined.push_str(&text);
    }
}

pub(crate) fn is_pipewire_device(device: &DeviceItem) -> bool {
    device.backend.eq_ignore_ascii_case("PIPEWIRE")
        || is_pipewire_endpoint(&device.id, &device.name)
}

/// One `pw-metadata -n settings` value, e.g.
/// `update: id:0 key:'clock.quantum' value:'1024' type:''`.
fn metadata_value(text: &str, key: &str) -> Option<u32> {
    let needle = format!("key:'{key}'");
    for line in text.lines() {
        let Some(rest) = line.split_once(needle.as_str()).map(|(_, rest)| rest) else {
            continue;
        };
        let Some((_, after)) = rest.split_once("value:'") else {
            continue;
        };
        let value = after.split('\'').next()?.trim();
        if let Ok(value) = value.parse::<u32>() {
            return Some(value);
        }
    }
    None
}

fn parse_state(text: &str) -> State {
    let forced_quantum = metadata_value(text, "clock.force-quantum").unwrap_or(0);
    let quantum = if forced_quantum > 0 {
        forced_quantum
    } else {
        metadata_value(text, "clock.quantum").unwrap_or(0)
    };
    let forced_rate = metadata_value(text, "clock.force-rate").unwrap_or(0);
    let rate = if forced_rate > 0 {
        forced_rate
    } else {
        metadata_value(text, "clock.rate").unwrap_or(0)
    };
    State { quantum, rate }
}

#[cfg(target_os = "linux")]
fn read_metadata() -> Option<String> {
    let output = Command::new("pw-metadata")
        .args(["-n", "settings"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `None` when `pw-metadata` is missing or PipeWire is not running.
#[cfg(target_os = "linux")]
pub(crate) fn state() -> Option<State> {
    read_metadata().map(|text| parse_state(&text))
}

/// `Ok(0)` was read and nothing is forced.  `Err` was not read: a later
/// restore must not invent a 0 and clear a setting it never saw.
#[cfg(target_os = "linux")]
pub(crate) fn read_forced_quantum() -> Result<u32, String> {
    let text = read_metadata().ok_or_else(|| {
        "pw-metadata not available, so the current quantum was not read".to_owned()
    })?;
    Ok(metadata_value(&text, "clock.force-quantum").unwrap_or(0))
}

/// The value to restore and the value this process forced, written before
/// the quantum so a crash between the two still has a value to use.
#[cfg(target_os = "linux")]
const MARKER_PREVIOUS: &str = "rigwerk.previous-quantum";
#[cfg(target_os = "linux")]
const MARKER_FORCED: &str = "rigwerk.forced-quantum";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ForceMarker {
    pub(crate) previous: u32,
    pub(crate) forced: u32,
}

/// Only the value this marker wrote is ours to undo.  A store that moved
/// since then belongs to another app, so its force is left alone.
pub(crate) fn marker_restore(marker: ForceMarker, current: u32) -> Option<u32> {
    (marker.forced > 0 && current == marker.forced).then_some(marker.previous)
}

#[cfg(target_os = "linux")]
fn read_marker() -> Option<ForceMarker> {
    let text = read_metadata()?;
    Some(ForceMarker {
        previous: metadata_value(&text, MARKER_PREVIOUS)?,
        forced: metadata_value(&text, MARKER_FORCED)?,
    })
}

#[cfg(target_os = "linux")]
fn clear_markers() {
    let _ = write_metadata(MARKER_PREVIOUS, "none");
    let _ = write_metadata(MARKER_FORCED, "none");
}

/// Restores a force a previous process left behind.  Two instances share
/// one store: only the value this marker forced is undone, and a live
/// second instance loses its force.
#[cfg(target_os = "linux")]
pub(crate) fn recover_stale_quantum() {
    let Some(marker) = read_marker() else {
        return;
    };
    let Ok(current) = read_forced_quantum() else {
        // Unread now: a later start can still decide.
        return;
    };
    match marker_restore(marker, current) {
        Some(previous) => {
            let _ = restore_quantum(previous);
        }
        // The force is gone; the marker would restore it again on the next
        // start.
        None => clear_markers(),
    }
}

/// `previous` is `None` when the store could not be read, and then nothing
/// is written.  A write is owned even when the read-back fails, so stop can
/// still restore it.  `previous == 0` means nothing was forced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuantumForce {
    Untouched,
    Owned { previous: u32 },
    RolledBack,
}

pub(crate) fn decide_quantum_force(
    previous: Option<u32>,
    wrote: bool,
    confirmed: bool,
    restored_after_unconfirmed: bool,
) -> QuantumForce {
    let Some(previous) = previous else {
        return QuantumForce::Untouched;
    };
    if !wrote {
        return QuantumForce::Untouched;
    }
    if confirmed {
        return QuantumForce::Owned { previous };
    }
    if restored_after_unconfirmed {
        QuantumForce::RolledBack
    } else {
        QuantumForce::Owned { previous }
    }
}

fn write_metadata(key: &str, value: &str) -> Result<(), String> {
    let output = Command::new("pw-metadata")
        .args(["-n", "settings", "0", key, value])
        .output()
        .map_err(|error| format!("pw-metadata not available: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!(
            "pw-metadata rejected {key}={value}: {}",
            stderr.trim()
        ))
    }
}

/// `Ok(None)`: the write was accepted and the read-back failed.  The caller
/// owns the force and must restore the previous value.
#[cfg(target_os = "linux")]
pub(crate) fn force_low_quantum(frames: u32, previous: u32) -> Result<Option<State>, String> {
    write_metadata(MARKER_PREVIOUS, &previous.to_string())?;
    if let Err(error) = write_metadata(MARKER_FORCED, &frames.to_string()) {
        clear_markers();
        return Err(error);
    }
    if let Err(error) = write_metadata("clock.force-quantum", &frames.to_string()) {
        // No force was written, so there is nothing to recover.
        clear_markers();
        return Err(error);
    }
    Ok(state())
}

/// The error is returned so a failed restore is shown, not discarded.
pub(crate) fn restore_quantum(previous: u32) -> Result<(), String> {
    write_metadata("clock.force-quantum", &previous.to_string())?;
    // A marker left behind would restore the same value on the next start.
    #[cfg(target_os = "linux")]
    clear_markers();
    Ok(())
}

#[cfg(target_os = "linux")]
pub(crate) fn check_output(device: &DeviceItem, alsa_period: u32) -> Option<QuantumInfo> {
    if !is_pipewire_device(device) {
        return None;
    }
    let state = state();
    Some(match state {
        Some(state) => QuantumInfo::assess(true, state.quantum, state.rate, alsa_period),
        None => QuantumInfo::assess(false, 0, 0, alsa_period),
    })
}

#[cfg(test)]
mod tests;

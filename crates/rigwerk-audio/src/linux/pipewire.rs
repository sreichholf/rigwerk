//! Desktop-wide `clock.force-quantum` through `pw-metadata`.  It pins every
//! app on the graph, so it stays behind the low-latency control.  Node
//! latency for our own streams is set separately.
//!
//! Two instances share the one value.  Each writer records its own PID and
//! process start time beside the force, so recovery undoes a dead writer's
//! force and leaves a live one alone.  The older global `rigwerk.*-quantum`
//! keys carry no owner and are never restored: acting on one could undo a
//! live older instance's force.

use std::env;
use std::fs;
#[cfg(target_os = "linux")]
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

use crate::types::DeviceItem;
#[cfg(target_os = "linux")]
use crate::types::QuantumInfo;

use super::alsa::{alsa_pcm_is_default, alsa_pcm_name};

#[cfg(target_os = "linux")]
pub const LOW_QUANTUM: u32 = crate::types::PIPEWIRE_LOW_QUANTUM;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub quantum: u32,
    pub rate: u32,
}

pub fn is_pipewire_pcm(device_id: &str) -> bool {
    alsa_pcm_name(device_id)
        .to_ascii_lowercase()
        .contains("pipewire")
}

/// `default` is PipeWire only when ALSA's default plugin says so.  A
/// running socket is not enough: Pulse often leaves one while
/// `pcm.!default` is still `type pulse`.  Forcing the graph there pins
/// the wrong server.
pub fn is_pipewire_endpoint(device_id: &str, name: &str) -> bool {
    if is_pipewire_pcm(device_id) || name.to_ascii_lowercase().contains("pipewire") {
        return true;
    }
    alsa_pcm_is_default(device_id) && default_plugin_is_pipewire()
}

/// Later blocks win: `/etc/asound.conf` and `~/.asoundrc` override
/// `alsa.conf.d`.
pub fn default_pcm_is_pipewire(config: &str) -> bool {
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

pub fn is_pipewire_device(device: &DeviceItem) -> bool {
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
pub fn state() -> Option<State> {
    read_metadata().map(|text| parse_state(&text))
}

/// Another instance holds it only for a few `pw-metadata` calls.
#[cfg(target_os = "linux")]
const QUANTUM_LOCK_WAIT: Duration = Duration::from_secs(2);

/// Per user, so a 0600 file in a shared temp directory cannot lock out
/// another user.
#[cfg(target_os = "linux")]
fn open_quantum_lock(dir: &Path) -> std::io::Result<fs::File> {
    use std::os::unix::fs::MetadataExt;

    let uid = fs::metadata("/proc/self")?.uid();
    fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(dir.join(format!("rigwerk-pipewire-quantum-{uid}.lock")))
}

/// Keep the same inode across releases so competing instances can't lock
/// different files.  The runtime directory is shared by clients of the
/// graph; the temp directory stands in without one.
#[cfg(target_os = "linux")]
fn lock_quantum() -> Result<fs::File, String> {
    let dir = ["PIPEWIRE_RUNTIME_DIR", "XDG_RUNTIME_DIR"]
        .into_iter()
        .filter_map(env::var_os)
        .find(|dir| !dir.is_empty())
        .map_or_else(env::temp_dir, PathBuf::from);
    let lock = open_quantum_lock(&dir)
        .map_err(|error| format!("could not open the PipeWire quantum lock: {error}"))?;
    let deadline = Instant::now() + QUANTUM_LOCK_WAIT;
    loop {
        match lock.try_lock() {
            Ok(()) => return Ok(lock),
            Err(fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(
                    "another RigWerk is still changing the PipeWire graph buffer".to_owned(),
                );
            }
            Err(fs::TryLockError::Error(error)) => {
                return Err(format!("could not lock PipeWire quantum settings: {error}"));
            }
        }
    }
}

/// Who wrote a force marker.  The start time in clock ticks keeps a reused
/// PID from passing for the same writer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ForceOwner {
    pub(crate) pid: u32,
    pub(crate) start: u64,
}

/// The value to restore and the value its owner forced, written before the
/// quantum so a crash between the two still has a value to use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ForceMarker {
    pub(crate) owner: ForceOwner,
    pub(crate) previous: u32,
    pub(crate) forced: u32,
}

const MARKER_PREFIX: &str = "rigwerk.force.";

fn metadata_entries(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|line| {
        let (_, rest) = line.split_once("key:'")?;
        let (key, rest) = rest.split_once('\'')?;
        let (_, rest) = rest.split_once("value:'")?;
        let (value, _) = rest.split_once('\'')?;
        Some((key, value))
    })
}

/// Markers with both halves and a numeric value.  A legacy global key or a
/// half-written pair is not a marker.
pub(crate) fn parse_force_markers(text: &str) -> Vec<ForceMarker> {
    let mut entries: Vec<(ForceOwner, Option<u32>, Option<u32>)> = Vec::new();
    for (key, value) in metadata_entries(text) {
        let Some(rest) = key.strip_prefix(MARKER_PREFIX) else {
            continue;
        };
        let mut parts = rest.split('.');
        let (Some(pid), Some(start), Some(field), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (Ok(pid), Ok(start), Ok(value)) = (
            pid.parse::<u32>(),
            start.parse::<u64>(),
            value.parse::<u32>(),
        ) else {
            continue;
        };
        let owner = ForceOwner { pid, start };
        let index = match entries.iter().position(|(other, ..)| *other == owner) {
            Some(index) => index,
            None => {
                entries.push((owner, None, None));
                entries.len() - 1
            }
        };
        match field {
            "previous" => entries[index].1 = Some(value),
            "forced" => entries[index].2 = Some(value),
            _ => {}
        }
    }
    entries
        .into_iter()
        .filter_map(|(owner, previous, forced)| {
            Some(ForceMarker {
                owner,
                previous: previous?,
                forced: forced?,
            })
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn process_start(pid: u32) -> Result<u64, std::io::ErrorKind> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).map_err(|error| error.kind())?;
    let after_comm = stat.rfind(')').ok_or(std::io::ErrorKind::InvalidData)? + 1;
    stat[after_comm..]
        .split_whitespace()
        .nth(19)
        .ok_or(std::io::ErrorKind::InvalidData)?
        .parse()
        .map_err(|_| std::io::ErrorKind::InvalidData)
}

/// Only a missing process or a reused PID proves an owner dead.  Any other
/// read error cannot, so the owner stays live; start time 0 was written
/// without `/proc` and stays live for the same reason.
pub(crate) fn owner_is_live(start: u64, observed: Result<u64, std::io::ErrorKind>) -> bool {
    if start == 0 {
        return true;
    }
    match observed {
        Ok(actual) => actual == start,
        Err(std::io::ErrorKind::NotFound) => false,
        Err(_) => true,
    }
}

#[cfg(target_os = "linux")]
fn process_is_live(pid: u32, start: u64) -> bool {
    owner_is_live(start, process_start(pid))
}

#[cfg(target_os = "linux")]
fn own_owner() -> ForceOwner {
    static OWNER: OnceLock<ForceOwner> = OnceLock::new();
    *OWNER.get_or_init(|| {
        let pid = std::process::id();
        ForceOwner {
            pid,
            start: process_start(pid).unwrap_or(0),
        }
    })
}

#[cfg(target_os = "linux")]
fn marker_keys(owner: ForceOwner) -> [String; 2] {
    let base = format!("{MARKER_PREFIX}{}.{}.", owner.pid, owner.start);
    [format!("{base}previous"), format!("{base}forced")]
}

/// The value under a chain of RigWerk forces is the first writer's
/// previous, so a later instance records that instead of a value another
/// instance still owns.  Disagreeing writers keep the current value.
pub(crate) fn chain_root(markers: &[ForceMarker], current: u32) -> u32 {
    if current == 0 {
        return 0;
    }
    let mut matching = markers.iter().filter(|marker| marker.forced == current);
    let Some(first) = matching.next() else {
        return current;
    };
    if matching.all(|marker| marker.previous == first.previous) {
        first.previous
    } else {
        current
    }
}

/// The previous value a dead instance's force puts back.  A live writer
/// that owns the same value blocks it, and so do dead writers whose
/// recorded previous values disagree.
pub(crate) fn stale_restore(
    markers: &[ForceMarker],
    current: u32,
    own: ForceOwner,
    alive: impl Fn(u32, u64) -> bool,
) -> Option<u32> {
    let matching: Vec<ForceMarker> = markers
        .iter()
        .copied()
        .filter(|marker| marker.forced > 0 && marker.forced == current)
        .collect();
    let first = *matching.first()?;
    if matching
        .iter()
        .any(|marker| marker.owner == own || alive(marker.owner.pid, marker.owner.start))
    {
        return None;
    }
    matching
        .iter()
        .all(|marker| marker.previous == first.previous)
        .then_some(first.previous)
}

/// What this instance may undo on a clean stop: its own force, and only
/// while no other live instance owns the same value and no other record of
/// that value names a different previous.
pub(crate) fn owned_restore(
    markers: &[ForceMarker],
    own: ForceOwner,
    current: u32,
    alive: impl Fn(u32, u64) -> bool,
) -> Option<u32> {
    let mine = markers.iter().find(|marker| marker.owner == own)?;
    if mine.forced == 0 || mine.forced != current {
        return None;
    }
    let shared = markers.iter().any(|marker| {
        marker.owner != own
            && marker.forced == current
            && (marker.previous != mine.previous || alive(marker.owner.pid, marker.owner.start))
    });
    (!shared).then_some(mine.previous)
}

/// Dead markers that can no longer describe the current force.
pub(crate) fn clearable_stale(
    markers: &[ForceMarker],
    current: u32,
    own: ForceOwner,
    alive: impl Fn(u32, u64) -> bool,
) -> Vec<ForceOwner> {
    markers
        .iter()
        .filter(|marker| marker.owner != own)
        .filter(|marker| !alive(marker.owner.pid, marker.owner.start))
        .filter(|marker| marker.forced != current)
        .map(|marker| marker.owner)
        .collect()
}

pub(crate) fn dead_owners(
    markers: &[ForceMarker],
    own: ForceOwner,
    alive: impl Fn(u32, u64) -> bool,
) -> Vec<ForceOwner> {
    markers
        .iter()
        .filter(|marker| marker.owner != own)
        .filter(|marker| !alive(marker.owner.pid, marker.owner.start))
        .map(|marker| marker.owner)
        .collect()
}

#[cfg(target_os = "linux")]
fn clear_owner(owner: ForceOwner) {
    for key in marker_keys(owner) {
        let _ = write_metadata(&key, "none");
    }
}

/// Restores a force a dead instance left behind.  A live instance's marker
/// belongs to its running force and is never undone.
#[cfg(target_os = "linux")]
pub fn recover_stale_quantum() {
    let Ok(_lock) = lock_quantum() else {
        return;
    };
    let Some(text) = read_metadata() else {
        // Unread now: a later start can still decide.
        return;
    };
    let current = metadata_value(&text, "clock.force-quantum").unwrap_or(0);
    let own = own_owner();
    let markers = parse_force_markers(&text);
    if let Some(previous) = stale_restore(&markers, current, own, process_is_live) {
        if restore_quantum(previous).is_ok() {
            for owner in dead_owners(&markers, own, process_is_live) {
                clear_owner(owner);
            }
        }
    } else {
        for owner in clearable_stale(&markers, current, own, process_is_live) {
            clear_owner(owner);
        }
    }
}

/// On a clean stop, undoes only this instance's own force and only while no
/// other live instance owns the same value.
#[cfg(target_os = "linux")]
pub fn release_quantum() -> Result<(), String> {
    let _lock = lock_quantum()?;
    let text = read_metadata().ok_or_else(|| {
        "pw-metadata not available, so the graph buffer was not restored".to_owned()
    })?;
    let current = metadata_value(&text, "clock.force-quantum").unwrap_or(0);
    let own = own_owner();
    let markers = parse_force_markers(&text);
    if let Some(previous) = owned_restore(&markers, own, current, process_is_live) {
        restore_quantum(previous)?;
    }
    clear_owner(own);
    Ok(())
}

/// `previous` is `None` when the store could not be read, and then nothing
/// is written.  A write is owned even when the read-back fails, so stop can
/// still restore it.  `previous == 0` means nothing was forced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuantumForce {
    Untouched,
    Owned { previous: u32 },
    RolledBack,
}

pub fn decide_quantum_force(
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

/// An accepted write without a read-back still transfers ownership.
#[cfg(target_os = "linux")]
pub fn force_low_quantum(frames: u32) -> Result<(u32, Option<State>), String> {
    let _lock = lock_quantum()?;
    let text = read_metadata().ok_or_else(|| {
        "pw-metadata not available, so the current quantum was not read".to_owned()
    })?;
    let current = metadata_value(&text, "clock.force-quantum").unwrap_or(0);
    let previous = chain_root(&parse_force_markers(&text), current);
    let own = own_owner();
    let [previous_key, forced_key] = marker_keys(own);
    write_metadata(&previous_key, &previous.to_string())?;
    if let Err(error) = write_metadata(&forced_key, &frames.to_string()) {
        clear_owner(own);
        return Err(error);
    }
    if let Err(error) = write_metadata("clock.force-quantum", &frames.to_string()) {
        // No force was written, so there is nothing to recover.
        clear_owner(own);
        return Err(error);
    }
    Ok((previous, state()))
}

/// Writes the value without touching any marker.  The error is returned so
/// a failed restore is shown, not discarded.
pub fn restore_quantum(previous: u32) -> Result<(), String> {
    write_metadata("clock.force-quantum", &previous.to_string())
}

#[cfg(target_os = "linux")]
pub fn check_output(device: &DeviceItem, alsa_period: u32) -> Option<QuantumInfo> {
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
pub mod tests;

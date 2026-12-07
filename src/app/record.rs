//! The UI thread never opens, writes, or joins the wav.
//! `start_recording` returns immediately.  "Record the click" is set
//! straight through and never re-armed.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::app::file_input::InputSource;
use crate::app::settings::ExtraOutputPref;
use crate::app::{LogTone, RigWerkApp};
use rigwerk_audio::{
    is_vb_cable_render, DryInput, DryTake, EngineState, RecordPhase, RecordSource, RecordStatus,
    TakeStart,
};

pub(crate) fn default_record_folder() -> String {
    folder_from_env(
        std::env::var_os("HOME").as_deref(),
        std::env::var_os("USERPROFILE").as_deref(),
    )
}

fn folder_from_env(home: Option<&OsStr>, userprofile: Option<&OsStr>) -> String {
    for dir in [home, userprofile].into_iter().flatten() {
        if !dir.is_empty() {
            return Path::new(dir)
                .join("Recordings")
                .to_string_lossy()
                .into_owned();
        }
    }
    "recordings".to_owned()
}

impl RigWerkApp {
    /// An empty folder becomes the default when a take is armed and when
    /// preferences are saved.
    pub(crate) fn set_record_folder(&mut self, folder: String) {
        self.record_folder = folder;
    }
}

/// The directory is not created here.
pub(crate) fn resolved_record_folder(folder: &str) -> String {
    let trimmed = folder.trim();
    if trimmed.is_empty() {
        default_record_folder()
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn sanitize_take_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "take".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// This only stats.  It does not create the file or the folder.  A name
/// whose dry take is still on disk is skipped too, so neither file is
/// overwritten.
pub(crate) fn recording_path(folder: &Path, session_name: &str, stamp: &str) -> PathBuf {
    let stem = format!("{} {stamp}", sanitize_take_name(session_name));
    let mut path = folder.join(format!("{stem}.wav"));
    let mut suffix = 2u32;
    while path.exists() || dry_take_path(&path).exists() {
        path = folder.join(format!("{stem}-{suffix}.wav"));
        if suffix == u32::MAX {
            break;
        }
        suffix += 1;
    }
    path
}

/// `<take name> dry.wav`, beside the take.
pub(crate) fn dry_take_path(take: &Path) -> PathBuf {
    let stem = take
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "take".to_owned());
    take.with_file_name(format!("{stem} dry.wav"))
}

pub(crate) fn dry_input_label(input: Option<DryInput>) -> String {
    match input {
        Some(DryInput::In1) => t!("app.record.dry_in1").into_owned(),
        Some(DryInput::In2) => t!("app.record.dry_in2").into_owned(),
        Some(DryInput::Both) => t!("app.record.dry_both").into_owned(),
        None => t!("app.record.dry_none").into_owned(),
    }
}

pub(crate) fn format_elapsed(frames: u64, rate: u32) -> String {
    if rate == 0 {
        return "0:00".to_owned();
    }
    let secs = frames / u64::from(rate);
    format!("{}:{:02}", secs / 60, secs % 60)
}

pub(crate) fn lost_samples_label(count: u64) -> String {
    match count {
        1 => t!("app.record.lost_one").into_owned(),
        n => t!("app.record.lost_other", count = n).into_owned(),
    }
}

/// The REC button's label while `status` is the take.
pub(crate) fn take_label(status: &RecordStatus) -> String {
    if matches!(
        status.phase,
        RecordPhase::Recording | RecordPhase::Arming | RecordPhase::Finishing
    ) {
        t!(
            "menus.record.label_running",
            time = format_elapsed(status.frames, status.rate)
        )
        .into_owned()
    } else {
        t!("menus.record.label").into_owned()
    }
}

/// On Windows the virtual output's saved name is "RigWerk Out", not
/// "CABLE Input", so a cable added as an ordinary extra output is still
/// matched by name.
pub(crate) fn record_source(extra_outputs: &[ExtraOutputPref]) -> RecordSource {
    record_source_for(cfg!(target_os = "windows"), extra_outputs)
}

fn record_source_for(windows: bool, extra_outputs: &[ExtraOutputPref]) -> RecordSource {
    if !windows {
        return RecordSource::Clock;
    }
    if let Some(index) = extra_outputs
        .iter()
        .position(|extra_output| extra_output.virtual_output)
    {
        return RecordSource::ExtraOutput(index);
    }
    match extra_outputs
        .iter()
        .position(|extra_output| is_vb_cable_render(&extra_output.name))
    {
        Some(index) => RecordSource::ExtraOutput(index),
        None => RecordSource::Clock,
    }
}

fn take_stamp() -> String {
    local_stamp().unwrap_or_else(|| stamp_from_unix(unix_now()))
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

fn stamp_from_unix(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let seconds = unix_secs % 86_400;
    let (year, month, day) = civil_from_days(days);
    format_stamp(
        year,
        month,
        day,
        (seconds / 3_600) as u32,
        ((seconds % 3_600) / 60) as u32,
        (seconds % 60) as u32,
    )
}

fn format_stamp(year: i64, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> String {
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}

/// Howard Hinnant's `civil_from_days`, the same conversion `app::latency` uses.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (year + i64::from(month <= 2), month, day)
}

#[cfg(target_os = "linux")]
// musl 1.2 deprecates the `time_t` alias; `localtime_r` still takes it.
#[allow(deprecated)]
fn local_stamp() -> Option<String> {
    let Ok(secs) = libc::time_t::try_from(unix_now()) else {
        return None;
    };
    let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
    // SAFETY: `localtime_r` writes a complete `tm` on success and does not
    // retain the pointer.  A null return leaves `tm` uninitialized.
    let ok = unsafe { !libc::localtime_r(&secs, tm.as_mut_ptr()).is_null() };
    if !ok {
        return None;
    }
    // SAFETY: `localtime_r` returned non-null, so `tm` is initialized.
    let tm = unsafe { tm.assume_init() };
    Some(format_stamp(
        i64::from(tm.tm_year) + 1900,
        u32::try_from(tm.tm_mon).ok()? + 1,
        u32::try_from(tm.tm_mday).ok()?,
        u32::try_from(tm.tm_hour).ok()?,
        u32::try_from(tm.tm_min).ok()?,
        u32::try_from(tm.tm_sec).ok()?,
    ))
}

#[cfg(windows)]
fn local_stamp() -> Option<String> {
    #[repr(C)]
    struct SystemTime {
        year: u16,
        month: u16,
        _day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        _milliseconds: u16,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(out: *mut SystemTime);
    }

    let mut time = SystemTime {
        year: 0,
        month: 0,
        _day_of_week: 0,
        day: 0,
        hour: 0,
        minute: 0,
        second: 0,
        _milliseconds: 0,
    };
    // SAFETY: `GetLocalTime` writes the local civil time into `time` and
    // does not retain the pointer.
    unsafe { GetLocalTime(&mut time) };
    if time.month == 0 || time.day == 0 {
        return None;
    }
    Some(format_stamp(
        i64::from(time.year),
        u32::from(time.month),
        u32::from(time.day),
        u32::from(time.hour),
        u32::from(time.minute),
        u32::from(time.second),
    ))
}

#[cfg(not(any(target_os = "linux", windows)))]
fn local_stamp() -> Option<String> {
    None
}

impl RigWerkApp {
    /// The REC button's label: *Rec*, or the running take's elapsed time.
    pub(crate) fn record_label(&self) -> String {
        take_label(&self.engine.recording_status())
    }

    /// Also notes a finished take's dry file for *Reamp this take*.
    pub(crate) fn engine_recording_status(&mut self) -> RecordStatus {
        let status = self.engine.recording_status();
        // A finished take replaces the remembered dry file, including
        // with none.  An idle recorder with no take, as after a bridge
        // restart, leaves it alone.
        if status.phase == RecordPhase::Idle && status.path.is_some() {
            self.last_dry_take = status.dry_path.as_deref().map(PathBuf::from);
        }
        status
    }

    /// The last finished take's dry file, while it is on disk.
    pub(crate) fn reamp_take_path(&self) -> Option<&Path> {
        self.last_dry_take.as_deref().filter(|path| path.is_file())
    }

    /// The input on File, the dry file loaded and parked at 0:00.
    pub(crate) fn reamp_take(&mut self) {
        let Some(path) = self.reamp_take_path().map(Path::to_path_buf) else {
            return;
        };
        if self.load_input_file(&path) {
            self.set_input_source(InputSource::File);
        }
    }

    /// A stopped file input starts with the take, from where it stands.
    pub(crate) fn take_start(&mut self) -> TakeStart {
        self.refresh_input_file();
        let file = &self.file_input;
        if !file.is_file() || file.file().is_none() || file.status.playing {
            return TakeStart::Now;
        }
        if file.status.ended {
            self.engine.seek_input_file(0);
        }
        TakeStart::WithFile
    }

    pub(crate) fn start_recording(&mut self) {
        if self.engine.state != EngineState::Running {
            return;
        }
        let status = self.engine.recording_status();
        if matches!(
            status.phase,
            RecordPhase::Arming | RecordPhase::Recording | RecordPhase::Finishing
        ) {
            return;
        }
        let folder = resolved_record_folder(&self.record_folder);
        let path = recording_path(Path::new(&folder), &self.session_name, &take_stamp());
        let source = record_source(&self.extra_outputs);
        let dry = self.dry_take(&path);
        let start = self.take_start();
        // A virtual output that has not opened (no cable, or switched off)
        // has no rate yet.  The main output is then what is actually playing.
        let armed = self
            .engine
            .arm_recording(path.clone(), source, dry.clone(), start)
            || (!matches!(source, RecordSource::Clock)
                && self.engine.arm_recording(
                    path.clone(),
                    RecordSource::Clock,
                    dry.clone(),
                    start,
                ));
        if armed {
            let message = match &dry {
                Some(dry) => format!(
                    "Recording to {} and {}.",
                    path.display(),
                    dry.path.display()
                ),
                None => format!("Recording to {}.", path.display()),
            };
            self.push_log(message, LogTone::Green);
        } else {
            let message = self
                .engine
                .recording_status()
                .error
                .unwrap_or_else(|| "Could not start recording.".to_owned());
            self.push_log(message, LogTone::Red);
        }
    }

    /// The engine applies it from the next frame, including during a take.
    pub(crate) fn set_record_click(&mut self, with_click: bool) {
        self.record_click = with_click;
        self.engine.set_record_click(with_click);
    }

    pub(crate) fn stop_recording(&mut self) {
        self.engine.disarm_recording();
        self.push_log("Recording stopped.", LogTone::Muted);
    }

    /// Applies from the next take.
    pub(crate) fn set_record_dry(&mut self, dry: bool) {
        self.record_dry = dry;
    }

    /// The input sides a dry take would write now.  The take latches them
    /// when it is armed.  A mono file has no In 2, whatever its enable says.
    pub(crate) fn dry_input(&self) -> Option<DryInput> {
        let heard = |index: usize| self.input_channels[index] && self.file_input.carries(index);
        DryInput::from_enabled(heard(0), heard(1))
    }

    fn dry_take(&self, take: &Path) -> Option<DryTake> {
        if !self.record_dry {
            return None;
        }
        Some(DryTake {
            path: dry_take_path(take),
            input: self.dry_input()?,
        })
    }
}

#[cfg(test)]
mod tests;

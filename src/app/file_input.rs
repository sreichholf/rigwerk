//! File input: a WAV the paths hear in place of the input device.  The
//! device stays open as the clock and the tuner keeps listening to it.
//!
//! The mode is not part of a session: loading one returns to Device.  The
//! last file is a preference.  The engine owns the loaded file across runs;
//! this keeps what the strip shows and pushes the mode every frame.

use std::path::{Path, PathBuf};

use crate::app::record::resolved_record_folder;
use crate::app::{LogTone, RigWerkApp};
use rigwerk_audio::{InputFileInfo, InputFileStatus};

/// How many dry takes the file menu lists.
pub(crate) const RECENT_DRY_TAKES: usize = 5;
const DRY_TAKE_SUFFIX: &str = " dry.wav";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum InputSource {
    #[default]
    Device,
    File,
}

#[derive(Debug, Default)]
pub(crate) struct FileInput {
    pub(crate) source: InputSource,
    /// The last file opened, a preference.  It loads the first time File
    /// is chosen.
    pub(crate) path: String,
    pub(crate) looping: bool,
    /// Why the last open failed.
    pub(crate) error: Option<String>,
    pub(crate) status: InputFileStatus,
}

impl FileInput {
    pub(crate) fn is_file(&self) -> bool {
        self.source == InputSource::File
    }

    pub(crate) fn file(&self) -> Option<&InputFileInfo> {
        self.status.file.as_ref()
    }

    /// The run rate, when the file is resampled to it.
    pub(crate) fn resampled_to(&self) -> Option<u32> {
        let file = self.file()?;
        let run_rate = self.status.run_rate;
        (run_rate != 0 && file.rate != run_rate).then_some(run_rate)
    }

    /// A mono file has no In 2.
    pub(crate) fn has_channel(&self, index: usize) -> bool {
        index == 0 || self.file().is_none_or(|file| file.channels > 1)
    }

    /// Whether input `index` reaches the paths from this source.  A mono
    /// file has no In 2; the saved In 2 enable stays as it was.
    pub(crate) fn carries(&self, index: usize) -> bool {
        !self.is_file() || self.has_channel(index)
    }

    /// `elapsed / length`.
    pub(crate) fn time_line(&self) -> String {
        match self.file() {
            Some(file) => format!(
                "{} / {}",
                clock(self.status.position, file.rate),
                clock(file.frames, file.rate)
            ),
            None => "0:00 / 0:00".to_owned(),
        }
    }

    /// 0 to 1 along the file.
    pub(crate) fn progress(&self) -> f32 {
        match self.file() {
            Some(file) if file.frames > 0 => {
                (self.status.position as f64 / file.frames as f64).clamp(0.0, 1.0) as f32
            }
            _ => 0.0,
        }
    }
}

/// `m:ss`, rounded down.
pub(crate) fn clock(frames: u64, rate: u32) -> String {
    crate::app::record::format_elapsed(frames, rate)
}

pub(crate) fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The newest `limit` `* dry.wav` files in `folder`, newest first.
pub(crate) fn recent_dry_takes(folder: &Path, limit: usize) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut takes: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .ends_with(DRY_TAKE_SUFFIX)
        })
        .filter_map(|entry| {
            let meta = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
            Some((meta.modified().ok()?, entry.path()))
        })
        .collect();
    takes.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    takes.truncate(limit);
    takes.into_iter().map(|(_, path)| path).collect()
}

impl RigWerkApp {
    /// File loads the last file the first time; Device pauses the file.
    pub(crate) fn set_input_source(&mut self, source: InputSource) {
        if self.file_input.source == source {
            return;
        }
        self.file_input.source = source;
        match source {
            InputSource::Device => self.engine.set_input_file_playing(false),
            InputSource::File => {
                if self.file_input.status.file.is_none() && !self.file_input.path.is_empty() {
                    let path = PathBuf::from(&self.file_input.path);
                    self.load_input_file(&path);
                }
            }
        }
        self.engine.set_file_input(self.file_input.is_file());
        self.refresh_input_file();
    }

    /// Parks at 0:00, paused.  The input stays on whichever source it is.
    pub(crate) fn load_input_file(&mut self, path: &Path) -> bool {
        match self.engine.load_input_file(path) {
            Ok(info) => {
                self.file_input.path = info.path.to_string_lossy().into_owned();
                self.file_input.error = None;
                self.refresh_input_file();
                true
            }
            Err(error) => {
                self.push_log(error.clone(), LogTone::Red);
                self.file_input.error = Some(error);
                false
            }
        }
    }

    /// Parented to this viewport, like the folder windows.
    pub(crate) fn browse_input_file(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .set_title("File input")
            .add_filter("WAV", &["wav", "WAV"]);
        if let Some(folder) = self.input_file_folder() {
            dialog = dialog.set_directory(folder);
        }
        if let Some(parent) = self.native_window.as_ref() {
            dialog = dialog.set_parent(parent);
        }
        if let Some(path) = dialog.pick_file() {
            self.load_input_file(&path);
        }
    }

    /// The loaded file's folder, else the recordings folder.
    pub(crate) fn input_file_folder(&self) -> Option<PathBuf> {
        let from_file = self
            .file_input
            .file()
            .map(|file| file.path.clone())
            .or_else(|| {
                (!self.file_input.path.is_empty()).then(|| self.file_input.path.clone().into())
            })
            .and_then(|path| path.parent().map(Path::to_path_buf))
            .filter(|folder| folder.is_dir());
        from_file.or_else(|| {
            let folder = PathBuf::from(resolved_record_folder(&self.record_folder));
            folder.is_dir().then_some(folder)
        })
    }

    pub(crate) fn recent_dry_takes(&self) -> Vec<PathBuf> {
        recent_dry_takes(
            Path::new(&resolved_record_folder(&self.record_folder)),
            RECENT_DRY_TAKES,
        )
    }

    /// Opens the file's folder in the system file manager.
    pub(crate) fn show_input_file_in_folder(&mut self) {
        let Some(folder) = self.input_file_folder() else {
            self.push_log("The folder is not there.", LogTone::Amber);
            return;
        };
        let file = self.file_input.file().map(|file| file.path.clone());
        if let Err(error) = open_folder(&folder, file.as_deref()) {
            self.push_log(
                format!("Could not open {}: {error}", folder.display()),
                LogTone::Red,
            );
        }
    }

    /// Plays from where the file stands, from the next input block.  At
    /// the end it starts again from 0:00.
    pub(crate) fn play_input_file(&mut self) {
        if self.file_input.status.ended {
            self.engine.seek_input_file(0);
        }
        self.engine.set_input_file_playing(true);
        self.refresh_input_file();
    }

    pub(crate) fn pause_input_file(&mut self) {
        self.engine.set_input_file_playing(false);
        self.refresh_input_file();
    }

    pub(crate) fn toggle_input_file_playing(&mut self) {
        if self.file_input.status.playing {
            self.pause_input_file();
        } else {
            self.play_input_file();
        }
    }

    pub(crate) fn set_input_file_loop(&mut self, looping: bool) {
        self.file_input.looping = looping;
        self.engine.set_input_file_loop(looping);
    }

    /// `fraction` of the file's length.
    pub(crate) fn seek_input_file(&mut self, fraction: f32) {
        let Some(frames) = self.file_input.file().map(|file| file.frames) else {
            return;
        };
        let fraction = if fraction.is_nan() {
            0.0
        } else {
            f64::from(fraction.clamp(0.0, 1.0))
        };
        self.engine
            .seek_input_file((frames as f64 * fraction).round() as u64);
        self.refresh_input_file();
    }

    pub(crate) fn refresh_input_file(&mut self) {
        self.file_input.status = self.engine.input_file_status();
    }

    /// Every frame, so a new run gets the mode.
    pub(crate) fn publish_input_file(&mut self) {
        self.engine.set_file_input(self.file_input.is_file());
        self.engine.set_input_file_loop(self.file_input.looping);
        if let Some(error) = self.engine.take_input_file_error() {
            self.push_log(error.clone(), LogTone::Red);
            self.file_input.error = Some(error);
        }
        self.refresh_input_file();
    }
}

#[cfg(target_os = "windows")]
fn open_folder(folder: &Path, file: Option<&Path>) -> std::io::Result<()> {
    let mut command = std::process::Command::new("explorer");
    match file {
        Some(file) => command.arg(format!("/select,{}", file.display())),
        None => command.arg(folder),
    };
    // Explorer's exit code says nothing about the window.
    command.spawn().map(drop)
}

#[cfg(not(target_os = "windows"))]
fn open_folder(folder: &Path, _file: Option<&Path>) -> std::io::Result<()> {
    let mut child = std::process::Command::new("xdg-open").arg(folder).spawn()?;
    // Reaped off the UI thread.
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests;

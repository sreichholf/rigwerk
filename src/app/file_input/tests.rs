use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::{clock, recent_dry_takes, FileInput, InputSource};
use crate::app::record::dry_input_label;
use crate::app::RigWerkApp;
use rigwerk_audio::{
    DryInput, EngineState, InputFileInfo, InputFileStatus, RecordPhase, RecordSource,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "rigwerk-app-file-input-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp folder");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn wav(dir: &Path, name: &str, channels: u16, rate: u32) -> PathBuf {
    let path = dir.join(name);
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&path, spec).expect("wav");
    for _ in 0..u32::from(channels) * rate / 10 {
        writer.write_sample(0i16).expect("sample");
    }
    writer.finalize().expect("close");
    path
}

fn touch(path: &Path, age_secs: u64) {
    std::fs::write(path, b"").expect("write");
    let file = std::fs::File::options()
        .write(true)
        .open(path)
        .expect("open");
    file.set_modified(SystemTime::now() - Duration::from_secs(age_secs))
        .expect("mtime");
}

fn with_file(frames: u64, position: u64, channels: u16) -> FileInput {
    FileInput {
        status: InputFileStatus {
            file: Some(InputFileInfo {
                path: PathBuf::from("take dry.wav"),
                rate: 48_000,
                channels,
                frames,
            }),
            position,
            run_rate: 48_000,
            ..InputFileStatus::default()
        },
        ..FileInput::default()
    }
}

#[test]
fn only_a_file_at_another_rate_is_marked_resampled() {
    let mut input = with_file(48_000, 0, 2);
    assert_eq!(input.resampled_to(), None);

    if let Some(file) = input.status.file.as_mut() {
        file.rate = 44_100;
    }
    assert_eq!(input.resampled_to(), Some(48_000));

    input.status.run_rate = 0;
    assert_eq!(input.resampled_to(), None, "no run rate yet");
}

#[test]
fn the_time_line_reads_elapsed_over_length() {
    let input = with_file(48_000 * 225, 48_000 * 12, 2);
    assert_eq!(input.time_line(), "0:12 / 3:45");
    assert!((input.progress() - 12.0 / 225.0).abs() < 1.0e-6);
    assert_eq!(FileInput::default().time_line(), "0:00 / 0:00");
    assert_eq!(clock(0, 0), "0:00");
}

#[test]
fn a_mono_file_has_only_in_1() {
    let mono = with_file(10, 0, 1);
    assert!(mono.has_channel(0));
    assert!(!mono.has_channel(1));
    assert!(with_file(10, 0, 2).has_channel(1));
}

#[test]
fn recent_dry_takes_are_newest_first_and_capped() {
    let dir = TempDir::new("recent");
    for (index, age) in [50u64, 10, 30, 20, 40, 60].into_iter().enumerate() {
        touch(&dir.0.join(format!("take {index} dry.wav")), age);
    }
    touch(&dir.0.join("take 9.wav"), 1);
    touch(&dir.0.join("take dry.wav.txt"), 1);
    std::fs::create_dir_all(dir.0.join("folder dry.wav")).expect("folder");

    let names: Vec<String> = recent_dry_takes(&dir.0, 5)
        .iter()
        .map(|path| super::file_name(path))
        .collect();

    assert_eq!(
        names,
        [
            "take 1 dry.wav",
            "take 3 dry.wav",
            "take 2 dry.wav",
            "take 4 dry.wav",
            "take 0 dry.wav"
        ]
    );
    assert!(recent_dry_takes(&dir.0.join("missing"), 5).is_empty());
}

fn app() -> RigWerkApp {
    crate::app::blank_app()
}

#[test]
fn choosing_file_loads_the_last_file_parked_at_the_start() {
    let dir = TempDir::new("last");
    let path = wav(&dir.0, "take dry.wav", 1, 48_000);
    let mut app = app();
    app.file_input.path = path.to_string_lossy().into_owned();

    app.set_input_source(InputSource::File);

    let file = app.file_input.file().expect("loaded");
    assert_eq!(file.path, path);
    assert_eq!(app.file_input.status.position, 0);
    assert!(!app.file_input.status.playing);
    assert!(app.engine.shared.file_feed.is_active());
}

#[test]
fn a_file_that_does_not_open_keeps_the_reason() {
    let dir = TempDir::new("bad");
    let path = dir.0.join("notes.wav");
    std::fs::write(&path, b"text").expect("write");
    let mut app = app();

    assert!(!app.load_input_file(&path));

    assert!(app.file_input.error.is_some());
    assert!(app.file_input.file().is_none());
}

#[test]
fn a_file_at_another_rate_loads_resampled_without_a_warning() {
    let dir = TempDir::new("rate");
    let path = wav(&dir.0, "cd.wav", 2, 44_100);
    let mut app = app();
    app.set_input_source(InputSource::File);

    assert!(app.load_input_file(&path));

    assert_eq!(app.file_input.resampled_to(), Some(48_000));
    assert!(app.file_input.error.is_none());
}

#[test]
fn device_pauses_the_file_and_leaves_file_mode() {
    let dir = TempDir::new("device");
    let path = wav(&dir.0, "take.wav", 2, 48_000);
    let mut app = app();
    app.engine.state = EngineState::Running;
    app.set_input_source(InputSource::File);
    app.load_input_file(&path);
    app.play_input_file();
    assert!(app.file_input.status.playing);

    app.set_input_source(InputSource::Device);

    assert!(!app.file_input.status.playing);
    assert!(!app.engine.shared.file_feed.is_active());
}

#[test]
fn a_stopped_bridge_does_not_show_the_file_playing() {
    let dir = TempDir::new("stopped");
    let path = wav(&dir.0, "take.wav", 2, 48_000);
    let mut app = app();
    app.set_input_source(InputSource::File);
    app.load_input_file(&path);

    app.toggle_input_file_playing();
    assert!(!app.file_input.status.playing, "no callback to play it");

    app.engine.state = EngineState::Running;
    app.toggle_input_file_playing();
    assert!(app.file_input.status.playing);

    app.engine.state = EngineState::Idle;
    app.refresh_input_file();
    assert!(!app.file_input.status.playing, "the bridge stopped");
}

#[test]
fn a_seek_shows_its_target_at_once() {
    let dir = TempDir::new("seek");
    let path = wav(&dir.0, "take.wav", 2, 48_000);
    let mut app = app();
    app.load_input_file(&path);

    app.seek_input_file(0.5);

    assert_eq!(app.file_input.status.position, 2_400);
}

#[test]
fn loading_a_session_returns_to_the_device() {
    let mut app = app();
    app.sessions.push(crate::app::settings::Session {
        name: "Live".to_owned(),
        ..crate::app::settings::Session::default()
    });
    app.set_input_source(InputSource::File);

    app.apply_session(0);

    assert_eq!(app.file_input.source, InputSource::Device);
    assert!(!app.engine.shared.file_feed.is_active());
}

#[derive(Default)]
struct MemoryStorage(std::collections::HashMap<String, String>);

impl eframe::Storage for MemoryStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_owned(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }
    fn flush(&mut self) {}
}

#[test]
fn the_last_file_is_a_preference_and_file_mode_is_not() {
    use crate::app::settings::{load_preferences, PREFERENCES_BACKUP_KEY, PREFERENCES_KEY};
    let mut app = app();
    app.file_input.path = "/takes/a dry.wav".to_owned();
    app.file_input.source = InputSource::File;
    let mut storage = MemoryStorage::default();

    app.save_to(&mut storage);

    let text = eframe::Storage::get_string(&storage, PREFERENCES_KEY).expect("saved");
    let loaded = load_preferences(Some(&text), PREFERENCES_BACKUP_KEY);
    let preferences = loaded.preferences.expect("readable");
    assert_eq!(preferences.input_file, "/takes/a dry.wav");
    let mut restored = crate::app::blank_app();
    restored.apply_preferences(&preferences, loaded.stored_schema_version);
    assert_eq!(restored.file_input.path, "/takes/a dry.wav");
    assert_eq!(restored.file_input.source, InputSource::Device);
}

#[test]
fn reamp_this_take_parks_the_last_dry_take_on_file() {
    let dir = TempDir::new("reamp");
    let path = wav(&dir.0, "take dry.wav", 1, 48_000);
    let mut app = app();
    assert!(app.reamp_take_path().is_none());
    app.last_dry_take = Some(dir.0.join("gone dry.wav"));
    assert!(app.reamp_take_path().is_none(), "only while on disk");
    app.last_dry_take = Some(path.clone());

    app.reamp_take();

    assert!(app.file_input.is_file());
    assert_eq!(app.file_input.file().map(|file| &file.path), Some(&path));
    assert_eq!(app.file_input.status.position, 0);
    assert!(!app.file_input.status.playing);
}

#[test]
fn rec_starts_a_stopped_file_with_the_take() {
    use rigwerk_audio::TakeStart;

    let dir = TempDir::new("take-start");
    let path = wav(&dir.0, "take dry.wav", 2, 48_000);
    let mut app = app();
    app.engine.state = EngineState::Running;
    assert_eq!(app.take_start(), TakeStart::Now, "on the device");
    assert!(app.load_input_file(&path));
    app.set_input_source(InputSource::File);
    assert_eq!(app.take_start(), TakeStart::WithFile);
    app.play_input_file();
    assert_eq!(
        app.take_start(),
        TakeStart::Now,
        "a playing file just records"
    );
    app.pause_input_file();
    let resampled = wav(&dir.0, "cd.wav", 2, 44_100);
    assert!(app.load_input_file(&resampled));
    assert_eq!(
        app.take_start(),
        TakeStart::WithFile,
        "a resampled file starts with the take"
    );
}

/// Input blocks of `frames` until `done`, as a running bridge would.
fn run_blocks_until(
    app: &mut RigWerkApp,
    frames: usize,
    take_recording: bool,
    done: impl Fn(&InputFileStatus) -> bool,
) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let feed = &app.engine.shared.file_feed;
        if let Some(mut block) = feed.begin_block(48_000, take_recording, 0) {
            for _ in 0..frames {
                block.next(feed);
            }
            feed.end_block(block);
        }
        app.refresh_input_file();
        if done(&app.file_input.status) {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the feed never settled"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn parked_at_the_end(dir: &TempDir) -> RigWerkApp {
    let path = wav(&dir.0, "take.wav", 2, 48_000);
    let mut app = app();
    app.engine.state = EngineState::Running;
    app.set_input_source(InputSource::File);
    assert!(app.load_input_file(&path));
    app.seek_input_file(1.0);
    run_blocks_until(&mut app, 0, false, |status| status.ended);
    app
}

#[test]
fn play_on_a_file_parked_at_its_end_starts_from_the_top() {
    let dir = TempDir::new("play-end");
    let mut app = parked_at_the_end(&dir);

    app.play_input_file();
    run_blocks_until(&mut app, 0, false, |status| {
        status.ready && status.position == 0
    });
    run_blocks_until(&mut app, 64, false, |_| true);

    assert!(app.file_input.status.playing);
    assert_eq!(app.file_input.status.position, 64);
}

#[test]
fn rec_with_a_file_parked_at_its_end_starts_it_from_the_top() {
    use rigwerk_audio::TakeStart;

    let dir = TempDir::new("take-end");
    let mut app = parked_at_the_end(&dir);

    assert_eq!(app.take_start(), TakeStart::WithFile);
    app.engine.shared.file_feed.set_start_with_take(true);
    run_blocks_until(&mut app, 64, true, |status| status.playing);

    assert_eq!(app.engine.shared.file_feed.take_start_mark(), Some(0));
    assert_eq!(app.file_input.status.position, 64);
}

fn clock_running(app: &mut RigWerkApp) {
    app.engine.state = EngineState::Running;
    app.engine
        .shared
        .set_output(48_000, 64, rigwerk_audio::OutputMode::Standard, "test");
    app.engine.shared.clock_output.set_channels(2);
}

fn wait_phase(app: &mut RigWerkApp, phase: RecordPhase) {
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while app.engine_recording_status().phase != phase {
        assert!(std::time::Instant::now() < deadline, "never {phase:?}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// One clock frame, as the mixer pushes it.  Returns the take's frames.
fn push_clock_frame(app: &mut RigWerkApp) -> u64 {
    app.engine
        .shared
        .recorder
        .push(RecordSource::Clock, &[0.5, 0.5], [0.0; 2]);
    app.engine_recording_status().frames
}

#[test]
fn a_take_waiting_for_the_file_starts_when_the_strip_goes_to_device() {
    use rigwerk_audio::TakeStart;

    let dir = TempDir::new("held-device");
    let path = wav(&dir.0, "take dry.wav", 2, 48_000);
    let mut app = app();
    app.set_record_folder(dir.0.to_string_lossy().into_owned());
    clock_running(&mut app);
    assert!(app.load_input_file(&path));
    app.set_input_source(InputSource::File);
    assert_eq!(app.take_start(), TakeStart::WithFile);
    app.start_recording();
    wait_phase(&mut app, RecordPhase::Recording);
    assert_eq!(push_clock_frame(&mut app), 0, "held for the file");

    app.set_input_source(InputSource::Device);
    assert_eq!(push_clock_frame(&mut app), 1, "the device starts the take");
    assert_eq!(app.engine_recording_status().phase, RecordPhase::Recording);
    app.stop_recording();
    wait_phase(&mut app, RecordPhase::Idle);
}

#[test]
fn a_file_that_fails_to_reopen_does_not_hold_the_next_take() {
    let dir = TempDir::new("held-reopen");
    let path = wav(&dir.0, "take dry.wav", 2, 48_000);
    let mut app = app();
    app.set_record_folder(dir.0.to_string_lossy().into_owned());
    clock_running(&mut app);
    assert!(app.load_input_file(&path));
    app.set_input_source(InputSource::File);
    app.start_recording();
    wait_phase(&mut app, RecordPhase::Recording);
    assert_eq!(push_clock_frame(&mut app), 0, "held for the file");

    std::fs::remove_file(&path).expect("remove");
    app.engine.start_preview();
    clock_running(&mut app);
    app.publish_input_file();
    assert!(app.file_input.error.is_some(), "the reopen failed");
    assert!(app.file_input.is_file());
    assert_ne!(
        app.engine_recording_status().phase,
        RecordPhase::Recording,
        "a new run does not carry the held take"
    );

    app.start_recording();
    wait_phase(&mut app, RecordPhase::Recording);
    assert_eq!(
        push_clock_frame(&mut app),
        1,
        "the next take starts at once"
    );
    app.stop_recording();
    wait_phase(&mut app, RecordPhase::Idle);
}

#[test]
fn a_loaded_mono_file_drops_in_2_from_the_dry_take_until_device_or_stereo() {
    let dir = TempDir::new("mono-dry");
    let mono = wav(&dir.0, "mono.wav", 1, 48_000);
    let stereo = wav(&dir.0, "stereo.wav", 2, 48_000);
    let mut app = app();
    app.input_channels = [true, true];

    assert!(app.load_input_file(&mono));
    app.set_input_source(InputSource::File);
    assert_eq!(app.dry_input(), Some(DryInput::In1));
    assert_eq!(dry_input_label(app.dry_input()), "Dry input: In 1 (mono)");
    assert_eq!(app.input_channels, [true, true]);

    app.set_input_source(InputSource::Device);
    assert_eq!(app.dry_input(), Some(DryInput::Both));

    app.set_input_source(InputSource::File);
    assert!(app.load_input_file(&stereo));
    assert_eq!(app.dry_input(), Some(DryInput::Both));
    assert_eq!(app.input_channels, [true, true]);
}

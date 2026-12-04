use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use super::{
    default_record_folder, dry_input_label, dry_take_path, folder_from_env, format_elapsed,
    lost_samples_label, record_source, record_source_for, recording_path, resolved_record_folder,
    sanitize_take_name, stamp_from_unix,
};
use crate::app::settings::ExtraOutputPref;
use rigwerk_audio::{DryInput, DryTake, RecordSource};

fn extra_output(name: &str) -> ExtraOutputPref {
    ExtraOutputPref {
        name: name.to_owned(),
        ..ExtraOutputPref::default()
    }
}

#[test]
fn record_source_uses_the_clock_without_a_cable() {
    let extra_outputs = [
        extra_output("Speakers (Realtek)"),
        extra_output("CABLE Output (VB-Audio Virtual Cable)"),
    ];
    assert!(matches!(
        record_source_for(true, &extra_outputs),
        RecordSource::Clock
    ));
    assert!(matches!(
        record_source_for(false, &extra_outputs),
        RecordSource::Clock
    ));
    assert!(matches!(record_source_for(true, &[]), RecordSource::Clock));
}

#[test]
fn record_source_uses_the_first_vb_cable_on_windows() {
    let extra_outputs = [
        extra_output("Speakers (Realtek)"),
        extra_output("CABLE Input (VB-Audio Virtual Cable)"),
        extra_output("cable input (vb-audio)"),
    ];
    assert!(matches!(
        record_source_for(true, &extra_outputs),
        RecordSource::ExtraOutput(1)
    ));
    assert!(matches!(
        record_source_for(false, &extra_outputs),
        RecordSource::Clock
    ));
    let only = [extra_output("CABLE Input (VB-Audio Virtual Cable)")];
    assert!(matches!(
        record_source_for(true, &only),
        RecordSource::ExtraOutput(0)
    ));

    // The virtual output keeps the name "RigWerk Out" after it is bound to the
    // cable.  The display name is not "CABLE Input".
    let published = [
        extra_output("Speakers (Realtek)"),
        ExtraOutputPref {
            name: "RigWerk Out".into(),
            virtual_output: true,
            ..ExtraOutputPref::default()
        },
        extra_output("CABLE Input (VB-Audio Virtual Cable)"),
    ];
    assert!(matches!(
        record_source_for(true, &published),
        RecordSource::ExtraOutput(1)
    ));
    assert!(matches!(
        record_source_for(false, &published),
        RecordSource::Clock
    ));

    let chosen = record_source(&extra_outputs);
    if cfg!(target_os = "windows") {
        assert!(matches!(chosen, RecordSource::ExtraOutput(1)));
    } else {
        assert!(matches!(chosen, RecordSource::Clock));
    }
}

#[test]
fn record_take_name_keeps_letters_numbers_space_and_hyphen() {
    assert_eq!(sanitize_take_name("My guitar rig"), "My guitar rig");
    assert_eq!(sanitize_take_name("Take-02"), "Take-02");
    assert_eq!(sanitize_take_name("  Gig #1 / live! "), "Gig 1  live");
    assert_eq!(sanitize_take_name("!!!"), "take");
    assert_eq!(sanitize_take_name("   "), "take");
    assert_eq!(sanitize_take_name(""), "take");
}

#[test]
fn record_folder_uses_home_then_userprofile_then_recordings() {
    assert_eq!(
        folder_from_env(
            Some(OsStr::new("/home/ada")),
            Some(OsStr::new("C:/Users/Ada"))
        ),
        Path::new("/home/ada").join("Recordings").to_string_lossy()
    );
    assert_eq!(
        folder_from_env(Some(OsStr::new("")), Some(OsStr::new("C:/Users/Ada"))),
        Path::new("C:/Users/Ada")
            .join("Recordings")
            .to_string_lossy()
    );
    assert_eq!(folder_from_env(None, Some(OsStr::new(""))), "recordings");
    assert_eq!(folder_from_env(None, None), "recordings");
}

#[test]
fn record_folder_blank_uses_the_default_and_a_set_folder_is_kept() {
    assert_eq!(resolved_record_folder(""), default_record_folder());
    assert_eq!(resolved_record_folder("   "), default_record_folder());
    assert_eq!(resolved_record_folder("  /takes  "), "/takes");
}

#[test]
fn record_stamp_from_unix_is_compact() {
    assert_eq!(stamp_from_unix(0), "19700101-000000");
    assert_eq!(stamp_from_unix(1_700_000_000), "20231114-221320");
}

#[test]
fn record_elapsed_and_overruns_are_short() {
    assert_eq!(format_elapsed(0, 0), "0:00");
    assert_eq!(format_elapsed(100, 0), "0:00");
    assert_eq!(format_elapsed(48_000, 48_000), "0:01");
    assert_eq!(format_elapsed(48_000 * 90, 48_000), "1:30");
    assert_eq!(format_elapsed(48_000 * (125 * 60 + 3), 48_000), "125:03");
    assert_eq!(lost_samples_label(1), "1 lost sample");
    assert_eq!(lost_samples_label(3), "3 lost samples");
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "rigwerk-take-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("scratch dir");
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn record_path_sanitises_the_session_and_does_not_create_the_file() {
    let dir = Scratch::new();
    let path = recording_path(&dir.0, "Gig #1!", "20261113-094700");
    assert_eq!(
        path.file_name().and_then(|name| name.to_str()),
        Some("Gig 1 20261113-094700.wav")
    );
    assert!(!path.exists());
    let empty = recording_path(&dir.0, "!!!", "20261113-094700");
    assert_eq!(
        empty.file_name().and_then(|name| name.to_str()),
        Some("take 20261113-094700.wav")
    );
    assert!(!empty.exists());
}

#[test]
fn record_path_appends_a_suffix_when_the_take_exists() {
    let dir = Scratch::new();
    let stamp = "20261113-094700";
    let first = recording_path(&dir.0, "take", stamp);
    assert_eq!(
        first.file_name().and_then(|name| name.to_str()),
        Some("take 20261113-094700.wav")
    );
    std::fs::write(&first, b"").expect("first take");
    let second = recording_path(&dir.0, "take", stamp);
    assert_eq!(
        second.file_name().and_then(|name| name.to_str()),
        Some("take 20261113-094700-2.wav")
    );
    assert!(!second.exists());
    std::fs::write(&second, b"").expect("second take");
    let third = recording_path(&dir.0, "take", stamp);
    assert_eq!(
        third.file_name().and_then(|name| name.to_str()),
        Some("take 20261113-094700-3.wav")
    );
    assert!(!third.exists());
}

/// The writer path itself needs a running bridge and a real WAV, so headless
/// this only proves the idle read reaches the engine's recorder.
#[test]
fn the_recording_status_reads_the_idle_writer() {
    let app = crate::app::blank_app();
    let status = app.engine_recording_status();
    assert!(matches!(status.phase, rigwerk_audio::RecordPhase::Idle));
    assert_eq!(status.frames, 0);
    assert!(status.error.is_none());
    assert!(status.dry_path.is_none());
}

#[test]
fn a_dry_take_sits_beside_its_take() {
    let take = Path::new("takes").join("Gig 20261113-094700-2.wav");
    assert_eq!(
        dry_take_path(&take),
        Path::new("takes").join("Gig 20261113-094700-2 dry.wav")
    );
}

#[test]
fn a_left_over_dry_take_moves_the_next_take_on() {
    let dir = Scratch::new();
    let stamp = "20261113-094700";
    let first = recording_path(&dir.0, "take", stamp);
    std::fs::write(dry_take_path(&first), b"").expect("dry take");
    let next = recording_path(&dir.0, "take", stamp);
    assert_eq!(
        next.file_name().and_then(|name| name.to_str()),
        Some("take 20261113-094700-2.wav")
    );
}

#[test]
fn the_dry_input_follows_in_1_and_in_2() {
    let mut app = crate::app::blank_app();
    app.input_channels = [true, true];
    assert_eq!(app.dry_input(), Some(DryInput::Both));
    assert_eq!(dry_input_label(app.dry_input()), "Dry input: In 1 + In 2");
    app.input_channels = [true, false];
    assert_eq!(dry_input_label(app.dry_input()), "Dry input: In 1 (mono)");
    app.input_channels = [false, true];
    assert_eq!(dry_input_label(app.dry_input()), "Dry input: In 2 (mono)");
    app.input_channels = [false, false];
    assert_eq!(app.dry_input(), None);
}

#[test]
fn a_dry_take_is_armed_only_when_asked_and_an_input_is_on() {
    let mut app = crate::app::blank_app();
    let take = Path::new("takes").join("take.wav");
    assert_eq!(app.dry_take(&take), None);
    app.set_record_dry(true);
    app.input_channels = [false, true];
    assert_eq!(
        app.dry_take(&take),
        Some(DryTake {
            path: Path::new("takes").join("take dry.wav"),
            input: DryInput::In2,
        })
    );
    app.input_channels = [false, false];
    assert_eq!(app.dry_take(&take), None);
}

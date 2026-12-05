use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{FileFeed, FileReader, WavSource, FILE_RING_FRAMES};
use crate::input::InputStage;
use crate::rt_guard::RtGuard;
use crate::shared::Shared;

const RATE: u32 = 48_000;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("rigwerk-file-input-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp folder");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Frame `n` is `n` on the left and `-n` on the right, in 16-bit steps.
fn ramp_wav(dir: &Path, name: &str, channels: u16, rate: u32, frames: u32) -> PathBuf {
    let path = dir.join(name);
    let spec = hound::WavSpec {
        channels,
        sample_rate: rate,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&path, spec).expect("wav");
    for frame in 0..frames {
        let value = i16::try_from(frame).expect("short ramp");
        writer.write_sample(value).expect("left");
        if channels > 1 {
            writer.write_sample(-value).expect("right");
        }
    }
    writer.finalize().expect("close");
    path
}

fn step(n: u32) -> f32 {
    n as f32 / 32_768.0
}

fn park(feed: &FileFeed, path: &Path, start: u64) {
    let source = WavSource::open(path).expect("open");
    *feed.pending.lock().expect("pending") = Some(source);
    feed.seek(start);
}

fn block(feed: &FileFeed, frames: usize, run_rate: u32) -> Vec<(f32, f32)> {
    let Some(mut block) = feed.begin_block(run_rate, false, 0) else {
        return vec![(0.0, 0.0); frames];
    };
    let out = (0..frames).map(|_| block.next(feed)).collect();
    feed.end_block(block);
    out
}

/// The reader adopts the request, one callback block acknowledges it, and
/// the reader fills the ring.
fn settle(feed: &FileFeed, reader: &mut FileReader) {
    while reader.step(feed) {
        block(feed, 0, RATE);
    }
    block(feed, 0, RATE);
    while reader.step(feed) {}
}

fn playing_feed(path: &Path) -> (FileFeed, FileReader) {
    let feed = FileFeed::new();
    let mut reader = FileReader::default();
    feed.set_active(true);
    park(&feed, path, 0);
    settle(&feed, &mut reader);
    feed.set_playing(true);
    (feed, reader)
}

#[test]
fn a_stereo_file_plays_in_order_at_its_own_scale() {
    let dir = TempDir::new("stereo");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 1_000);
    let (feed, _reader) = playing_feed(&path);

    let out = block(&feed, 4, RATE);

    assert_eq!(
        out,
        vec![
            (0.0, 0.0),
            (step(1), -step(1)),
            (step(2), -step(2)),
            (step(3), -step(3))
        ]
    );
    assert_eq!(feed.shown_position(), 4);
}

#[test]
fn a_mono_file_is_in_1_only() {
    let dir = TempDir::new("mono");
    let path = ramp_wav(&dir.0, "take dry.wav", 1, RATE, 100);
    let (feed, _reader) = playing_feed(&path);

    let out = block(&feed, 3, RATE);

    assert_eq!(out, vec![(0.0, 0.0), (step(1), 0.0), (step(2), 0.0)]);
}

#[test]
fn a_float_extensible_take_reads_as_written() {
    let dir = TempDir::new("float");
    let path = dir.0.join("float.wav");
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(&path, spec).expect("wav");
    for sample in [0.25f32, -0.5, 0.75, -1.0] {
        writer.write_sample(sample).expect("sample");
    }
    writer.finalize().expect("close");
    let (feed, _reader) = playing_feed(&path);

    assert_eq!(block(&feed, 2, RATE), vec![(0.25, -0.5), (0.75, -1.0)]);
}

#[test]
fn a_paused_file_plays_silence_and_keeps_its_place() {
    let dir = TempDir::new("pause");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 1_000);
    let (feed, _reader) = playing_feed(&path);
    block(&feed, 10, RATE);

    feed.set_playing(false);
    assert_eq!(block(&feed, 5, RATE), vec![(0.0, 0.0); 5]);
    assert_eq!(feed.shown_position(), 10);

    feed.set_playing(true);
    assert_eq!(block(&feed, 1, RATE), vec![(step(10), -step(10))]);
}

#[test]
fn a_seek_drops_the_old_frames_and_starts_on_the_target() {
    let dir = TempDir::new("seek");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 20_000);
    let (feed, mut reader) = playing_feed(&path);
    block(&feed, 8, RATE);

    feed.seek(12_000);
    assert_eq!(feed.shown_position(), 12_000, "the target shows at once");
    // Nothing plays while the reader has not settled.
    assert_eq!(block(&feed, 4, RATE), vec![(0.0, 0.0); 4]);
    settle(&feed, &mut reader);

    assert_eq!(
        block(&feed, 2, RATE),
        vec![(step(12_000), -step(12_000)), (step(12_001), -step(12_001))]
    );
    assert_eq!(feed.shown_position(), 12_002);
}

#[test]
fn the_end_without_loop_stops_to_silence() {
    let dir = TempDir::new("end");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 6);
    let (feed, mut reader) = playing_feed(&path);

    let out = block(&feed, 8, RATE);
    while reader.step(&feed) {}
    block(&feed, 0, RATE);

    assert_eq!(out[5], (step(5), -step(5)));
    assert_eq!(&out[6..], &[(0.0, 0.0); 2]);
    let status = feed.status(None, RATE);
    assert!(status.ended);
    assert!(!status.playing);
    assert_eq!(status.position, 6);
    assert_eq!(block(&feed, 2, RATE), vec![(0.0, 0.0); 2]);
}

#[test]
fn play_after_the_end_and_a_seek_starts_again() {
    let dir = TempDir::new("replay");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 4);
    let (feed, mut reader) = playing_feed(&path);
    block(&feed, 6, RATE);
    assert!(feed.status(None, RATE).ended);

    feed.seek(0);
    feed.set_playing(true);
    // The pending seek holds the old end back: play stays on.
    block(&feed, 2, RATE);
    assert!(feed.status(None, RATE).playing);
    settle(&feed, &mut reader);

    assert_eq!(block(&feed, 2, RATE), vec![(0.0, 0.0), (step(1), -step(1))]);
}

#[test]
fn loop_wraps_to_the_first_frame_without_a_gap() {
    let dir = TempDir::new("loop");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 5);
    let feed = FileFeed::new();
    let mut reader = FileReader::default();
    feed.set_active(true);
    feed.set_looping(true);
    park(&feed, &path, 3);
    settle(&feed, &mut reader);
    feed.set_playing(true);

    let lefts: Vec<f32> = block(&feed, 7, RATE)
        .into_iter()
        .map(|(left, _)| left)
        .collect();

    let expected: Vec<f32> = [3, 4, 0, 1, 2, 3, 4].into_iter().map(step).collect();
    assert_eq!(lefts, expected);
    assert_eq!(feed.shown_position(), 0);
    assert!(feed.status(None, RATE).playing);
}

/// A float stereo WAV, `f(n)` in both channels.
fn float_wav(dir: &Path, name: &str, rate: u32, frames: u32, f: impl Fn(u32) -> f32) -> PathBuf {
    let path = dir.join(name);
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(&path, spec).expect("wav");
    for frame in 0..frames {
        let value = f(frame);
        writer.write_sample(value).expect("left");
        writer.write_sample(value).expect("right");
    }
    writer.finalize().expect("close");
    path
}

fn sine(rate: u32, hz: f64) -> impl Fn(u32) -> f32 {
    move |frame| {
        (0.5 * (std::f64::consts::TAU * hz * f64::from(frame) / f64::from(rate)).sin()) as f32
    }
}

/// `frames` ring frames, the reader topping the ring up between blocks.
fn play(feed: &FileFeed, reader: &mut FileReader, frames: usize, run_rate: u32) -> Vec<f32> {
    let mut lefts = Vec::with_capacity(frames);
    while lefts.len() < frames {
        while reader.step(feed) {}
        let count = (frames - lefts.len()).min(512);
        lefts.extend(
            block(feed, count, run_rate)
                .into_iter()
                .map(|(left, _)| left),
        );
    }
    lefts
}

/// Everything until the end, and the ring frames that played in all.
fn play_to_end(feed: &FileFeed, reader: &mut FileReader) -> (Vec<f32>, u64) {
    let mut lefts = Vec::new();
    while !feed.status(None, RATE).ended {
        lefts.extend(play(feed, reader, 512, RATE));
    }
    let played = feed.popped.load(Ordering::Relaxed);
    lefts.truncate(played as usize);
    (lefts, played)
}

/// From interpolated rising zero crossings, skipping the edges.
fn frequency(samples: &[f32], rate: u32) -> f64 {
    let mut crossings = Vec::new();
    for (index, pair) in samples.windows(2).enumerate().skip(1_000) {
        if pair[0] < 0.0 && pair[1] >= 0.0 {
            let fraction = f64::from(pair[0] / (pair[0] - pair[1]));
            crossings.push(index as f64 + fraction);
        }
    }
    crossings.truncate(crossings.len() - 2);
    let first = crossings[0];
    let last = crossings[crossings.len() - 1];
    (crossings.len() - 1) as f64 * f64::from(rate) / (last - first)
}

#[test]
fn a_file_at_another_rate_plays_at_its_pitch_and_length() {
    let dir = TempDir::new("rates");
    for file_rate in [8_000, 44_100, 96_000, 384_000] {
        let frames = file_rate / 2;
        let path = float_wav(
            &dir.0,
            &format!("{file_rate}.wav"),
            file_rate,
            frames,
            sine(file_rate, 1_000.0),
        );
        let (feed, mut reader) = playing_feed(&path);

        let (lefts, pushed) = play_to_end(&feed, &mut reader);

        let expected = f64::from(frames) * f64::from(RATE) / f64::from(file_rate);
        assert!(
            (pushed as f64 - expected).abs() <= 1.0,
            "{file_rate}: {pushed} frames"
        );
        let hz = frequency(&lefts, RATE);
        assert!((hz - 1_000.0).abs() < 0.5, "{file_rate}: {hz} Hz");
        let status = feed.status(None, RATE);
        assert_eq!(status.position, u64::from(frames), "{file_rate}");
        // Through the stopband the level holds.
        let peak = lefts[1_000..lefts.len() - 1_000]
            .iter()
            .fold(0.0f32, |peak, left| peak.max(left.abs()));
        assert!((peak - 0.5).abs() < 0.005, "{file_rate}: peak {peak}");
    }
}

#[test]
fn a_file_at_the_run_rate_plays_bit_for_bit() {
    let dir = TempDir::new("same-rate");
    let tone = sine(RATE, 997.0);
    let path = float_wav(&dir.0, "take.wav", RATE, 20_000, &tone);
    let (feed, mut reader) = playing_feed(&path);

    let (lefts, pushed) = play_to_end(&feed, &mut reader);

    assert_eq!(pushed, 20_000);
    let expected: Vec<u32> = (0..20_000).map(|frame| tone(frame).to_bits()).collect();
    let played: Vec<u32> = lefts.iter().map(|left| left.to_bits()).collect();
    assert_eq!(played, expected);
}

/// 44.1 kHz to 48 kHz puts every 441st file frame on a 480th ring frame,
/// where the kernel is a single tap.
#[test]
fn a_seek_in_a_resampled_file_lands_on_its_file_time() {
    let dir = TempDir::new("resampled-seek");
    let path = ramp_wav(&dir.0, "take.wav", 2, 44_100, 30_000);
    let (feed, mut reader) = playing_feed(&path);
    play(&feed, &mut reader, 960, RATE);
    assert_eq!(feed.shown_position(), 882);

    feed.seek(12_000);
    settle(&feed, &mut reader);
    let lefts = play(&feed, &mut reader, 960, RATE);

    assert_eq!(lefts[0], step(12_000), "no history from before the seek");
    assert_eq!(lefts[480], step(12_441));
    for (index, left) in lefts.iter().enumerate().skip(300) {
        let at = 12_000.0 + index as f64 * 44_100.0 / 48_000.0;
        let want = (at / 32_768.0) as f32;
        assert!(
            (left - want).abs() < 2e-6,
            "frame {index}: {left} for {want}"
        );
    }
    assert_eq!(feed.shown_position(), 12_882);
}

#[test]
fn a_new_run_rate_rebuilds_from_where_the_file_stands() {
    let dir = TempDir::new("run-rate");
    let path = ramp_wav(&dir.0, "take.wav", 2, 44_100, 30_000);
    let (feed, mut reader) = playing_feed(&path);
    play(&feed, &mut reader, 480, RATE);
    assert_eq!(feed.shown_position(), 441);

    // Nothing queued for 48 kHz plays at 96 kHz.
    assert_eq!(block(&feed, 64, 96_000), vec![(0.0, 0.0); 64]);
    assert!(!feed.status(None, 96_000).ready);
    while reader.step(&feed) {
        block(&feed, 0, 96_000);
    }
    let lefts = play(&feed, &mut reader, 960, 96_000);

    assert_eq!(lefts[0], step(441));
    assert_eq!(lefts[320], step(441 + 147));
    assert_eq!(feed.shown_position(), 441 + 441);
}

/// A whole number of periods, so the loop is one unbroken tone.
#[test]
fn a_resampled_loop_wraps_without_a_step() {
    let dir = TempDir::new("resampled-loop");
    let path = float_wav(&dir.0, "loop.wav", 44_100, 4_400, sine(44_100, 441.0));
    let feed = FileFeed::new();
    let mut reader = FileReader::default();
    feed.set_active(true);
    feed.set_looping(true);
    park(&feed, &path, 0);
    settle(&feed, &mut reader);
    feed.set_playing(true);

    let lefts = play(&feed, &mut reader, 12_000, RATE);

    let tone = sine(RATE, 441.0);
    for (index, left) in lefts.iter().enumerate().skip(400) {
        let want = tone(index as u32);
        assert!(
            (left - want).abs() < 1e-3,
            "frame {index}: {left} for {want}"
        );
    }
    let at = (12_000.0 * 44_100.0 / 48_000.0) as u64 % 4_400;
    assert_eq!(feed.shown_position(), at);
}

/// The take starts on the block that carries the file's first ring frame,
/// and each file frame lands where the ratio puts it.
#[test]
fn a_take_start_in_a_resampled_file_marks_its_first_frame() {
    let dir = TempDir::new("resampled-take");
    let pulse = |frame: u32| {
        if frame > 0 && frame.is_multiple_of(441) {
            0.5
        } else {
            0.0
        }
    };
    let path = float_wav(&dir.0, "pulses.wav", 44_100, 30_000, pulse);
    let feed = FileFeed::new();
    let mut reader = FileReader::default();
    feed.set_active(true);
    park(&feed, &path, 0);
    settle(&feed, &mut reader);
    assert!(feed.status(None, RATE).ready);
    feed.set_start_with_take(true);

    let mut started = feed.begin_block(RATE, true, 4_096).expect("file mode");
    let first = started.next(&feed);
    feed.end_block(started);
    assert_eq!(feed.take_start_mark(), Some(4_096));
    assert_eq!(first, (0.0, 0.0));

    let lefts = play(&feed, &mut reader, 4_800, RATE);
    for pulse in 1..10 {
        // `lefts` starts on the second ring frame.
        let frame = pulse * 480 - 1;
        assert_eq!(lefts[frame], 0.5, "pulse {pulse}");
        assert!(lefts[frame - 1].abs() < 0.5 && lefts[frame + 1].abs() < 0.5);
    }
}

#[test]
fn device_mode_gets_no_file_block() {
    let dir = TempDir::new("device");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 100);
    let (feed, _reader) = playing_feed(&path);

    feed.set_active(false);

    assert!(feed.begin_block(RATE, false, 0).is_none());
}

#[test]
fn a_parked_file_is_ready_once_queued() {
    let dir = TempDir::new("ready");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 30_000);
    let feed = FileFeed::new();
    let mut reader = FileReader::default();
    feed.set_active(true);
    park(&feed, &path, 0);
    assert!(!feed.status(None, RATE).ready);

    settle(&feed, &mut reader);

    let status = feed.status(None, RATE);
    assert!(status.ready);
    assert_eq!(status.position, 0);
    assert!(!status.playing);
}

#[test]
fn the_ring_never_holds_more_than_its_capacity() {
    let dir = TempDir::new("full");
    let frames = u32::try_from(FILE_RING_FRAMES).expect("u32") + 5_000;
    let path = dir.0.join("long.wav");
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&path, spec).expect("wav");
    for frame in 0..frames {
        writer
            .write_sample((frame % 30_000) as i16)
            .expect("sample");
    }
    writer.finalize().expect("close");
    let (feed, mut reader) = playing_feed(&path);

    let queued = feed.head.load(Ordering::Relaxed) - feed.tail.load(Ordering::Relaxed);
    assert_eq!(queued, FILE_RING_FRAMES as u64);
    block(&feed, 1_000, RATE);
    while reader.step(&feed) {}
    let lefts: Vec<f32> = block(&feed, FILE_RING_FRAMES, RATE)
        .into_iter()
        .map(|(left, _)| left)
        .collect();
    for (offset, left) in lefts.iter().enumerate() {
        let frame = (1_000 + offset as u32) % 30_000;
        assert_eq!(*left, step(frame), "frame {offset}");
    }
}

#[test]
fn a_block_does_not_allocate() {
    let dir = TempDir::new("rt");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 1_000);
    let (feed, mut reader) = playing_feed(&path);
    feed.seek(100);
    reader.step(&feed);

    let guard = RtGuard::enter();
    // Acknowledges the seek, then plays.
    block(&feed, 0, RATE);
    let mut file = feed.begin_block(RATE, false, 0).expect("file mode");
    for _ in 0..64 {
        file.next(&feed);
    }
    feed.end_block(file);
    assert_eq!(guard.allocations(), 0);
    assert_eq!(guard.frees(), 0);
}

#[test]
fn a_bad_file_is_refused_before_anything_queues() {
    let dir = TempDir::new("bad");
    let path = dir.0.join("notes.wav");
    std::fs::write(&path, b"not a wav").expect("write");

    let Err(error) = WavSource::open(&path) else {
        panic!("a text file is not a WAV");
    };
    assert!(error.contains("notes.wav"), "{error}");
}

#[test]
fn the_reader_thread_fills_the_ring_and_ends_with_its_run() {
    let dir = TempDir::new("thread");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 2_000);
    let feed = Arc::new(FileFeed::new());
    feed.set_active(true);
    feed.load(WavSource::open(&path).expect("open"), 0)
        .expect("reader");

    let deadline = Instant::now() + Duration::from_secs(5);
    while !feed.status(None, RATE).ready {
        assert!(
            Instant::now() < deadline,
            "the reader never filled the ring"
        );
        block(&feed, 0, RATE);
        std::thread::sleep(Duration::from_millis(1));
    }
    feed.set_playing(true);
    assert_eq!(block(&feed, 2, RATE), vec![(0.0, 0.0), (step(1), -step(1))]);

    let weak = Arc::downgrade(&feed);
    drop(feed);
    let deadline = Instant::now() + Duration::from_secs(5);
    while weak.upgrade().is_some() {
        assert!(Instant::now() < deadline, "the reader never ended");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// In File mode the tuner tap still hears the device.  The ring takes the
/// file before the gain; the meter takes it after.
#[test]
fn the_tuner_tap_keeps_the_device_in_file_mode() {
    let dir = TempDir::new("tap");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 1_000);
    let shared = Shared::new(RATE);
    shared.source_rate.store(RATE, Ordering::Relaxed);
    shared.input_gain.store(2.0f32.to_bits(), Ordering::Relaxed);
    let feed = &shared.file_feed;
    let mut reader = FileReader::default();
    feed.set_active(true);
    park(feed, &path, 100);
    settle(feed, &mut reader);
    feed.set_playing(true);

    let mut stage = InputStage::new(&shared);
    for _ in 0..4 {
        let (left, right) = stage.frame(&shared, 0.1, -0.1);
        shared.push_frame(left, right);
    }
    stage.publish(&shared);

    let tap = crate::input::tests::tap(&shared, 4);
    assert!(tap
        .iter()
        .all(|&(left, right)| left == 0.2 && right == -0.2));
    let ring = crate::input::tests::ring(&shared);
    let expected: Vec<(f32, f32)> = (100..104)
        .map(|frame| (step(frame), -step(frame)))
        .collect();
    assert_eq!(ring, expected);
    let (peak_l, _) = crate::input::tests::peaks(&shared);
    assert_eq!(peak_l, 2.0 * step(103));
}

/// Paused, the paths get silence, never the device.
#[test]
fn a_paused_file_does_not_let_the_device_through() {
    let dir = TempDir::new("never-mixed");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 100);
    let shared = Shared::new(RATE);
    shared.source_rate.store(RATE, Ordering::Relaxed);
    let mut reader = FileReader::default();
    shared.file_feed.set_active(true);
    park(&shared.file_feed, &path, 0);
    settle(&shared.file_feed, &mut reader);

    crate::input::tests::run_block(&shared, &[(0.5, 0.5); 3]);

    assert_eq!(crate::input::tests::ring(&shared), vec![(0.0, 0.0); 3]);
    assert_eq!(crate::input::tests::tap(&shared, 3), vec![(0.5, 0.5); 3]);
}

/// A new run keeps the mode; the engine reloads the file itself.
#[test]
fn a_new_run_keeps_file_mode_and_loop() {
    let previous = Shared::new(RATE);
    previous.file_feed.set_active(true);
    previous.file_feed.set_looping(true);
    let mut run = Shared::new(RATE);

    run.adopt_settings_from(&previous);

    assert!(run.file_feed.is_active());
    assert!(run.file_feed.is_looping());
}

#[test]
fn a_take_start_waits_for_the_take_and_marks_its_block() {
    let dir = TempDir::new("take-start");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 30_000);
    let feed = FileFeed::new();
    let mut reader = FileReader::default();
    feed.set_active(true);
    park(&feed, &path, 100);
    settle(&feed, &mut reader);
    feed.set_start_with_take(true);

    let parked = feed.begin_block(RATE, false, 7).expect("file mode");
    feed.end_block(parked);
    assert!(!feed.status(None, RATE).playing, "no take records yet");
    assert_eq!(feed.take_start_mark(), None);

    let mut started = feed.begin_block(RATE, true, 4_096).expect("file mode");
    assert_eq!(started.next(&feed), (step(100), -step(100)));
    feed.end_block(started);
    assert!(feed.status(None, RATE).playing);
    assert_eq!(feed.take_start_mark(), Some(4_096));
    assert_eq!(feed.take_start_mark(), None, "taken once");

    let again = feed.begin_block(RATE, true, 9_000).expect("file mode");
    feed.end_block(again);
    assert_eq!(feed.take_start_mark(), None, "one start per take");
}

#[test]
fn a_take_start_waits_for_a_pending_seek() {
    let dir = TempDir::new("take-seek");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 30_000);
    let feed = FileFeed::new();
    let mut reader = FileReader::default();
    feed.set_active(true);
    park(&feed, &path, 0);
    settle(&feed, &mut reader);
    feed.seek(500);
    feed.set_start_with_take(true);

    let waiting = feed.begin_block(RATE, true, 1).expect("file mode");
    feed.end_block(waiting);
    assert_eq!(feed.take_start_mark(), None);

    settle(&feed, &mut reader);
    let mut started = feed.begin_block(RATE, true, 2).expect("file mode");
    assert_eq!(started.next(&feed), (step(500), -step(500)));
    feed.end_block(started);
    assert_eq!(feed.take_start_mark(), Some(2));
}

#[test]
fn a_take_start_on_a_pending_seek_to_the_end_plays_from_the_beginning() {
    let dir = TempDir::new("take-end");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 30_000);
    let feed = FileFeed::new();
    let mut reader = FileReader::default();
    feed.set_active(true);
    park(&feed, &path, 0);
    settle(&feed, &mut reader);
    feed.seek(30_000);
    feed.set_start_with_take(true);

    settle(&feed, &mut reader);
    let waiting = feed.begin_block(RATE, true, 1).expect("file mode");
    feed.end_block(waiting);
    assert_eq!(feed.take_start_mark(), None, "no silent take at the end");

    settle(&feed, &mut reader);
    let mut started = feed.begin_block(RATE, true, 2).expect("file mode");
    assert!(started.available > 0, "the take has frames to record");
    assert_eq!(started.next(&feed), (0.0, 0.0));
    assert_eq!(started.next(&feed), (step(1), -step(1)));
    feed.end_block(started);
    assert_eq!(feed.take_start_mark(), Some(2));
}

fn looping_feed(path: &Path) -> (FileFeed, FileReader) {
    let feed = FileFeed::new();
    let mut reader = FileReader::default();
    feed.set_active(true);
    feed.set_looping(true);
    park(&feed, path, 0);
    settle(&feed, &mut reader);
    feed.set_playing(true);
    (feed, reader)
}

/// The reader has queued the next passes; the end still stops.
#[test]
fn loop_off_after_the_reader_wrapped_stops_at_the_end() {
    let dir = TempDir::new("loop-off");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 1_000);
    let (feed, mut reader) = looping_feed(&path);
    play(&feed, &mut reader, 1_200, RATE);

    feed.set_looping(false);
    assert_eq!(feed.shown_position(), 200);
    let lefts = play(&feed, &mut reader, 1_000, RATE);

    let expected: Vec<f32> = (200..1_000).map(step).collect();
    assert_eq!(&lefts[..800], &expected[..]);
    assert_eq!(&lefts[800..], &[0.0; 200]);
    let status = feed.status(None, RATE);
    assert!(status.ended);
    assert!(!status.playing);
    assert_eq!(status.position, 1_000);
}

#[test]
fn loop_on_after_the_reader_reached_the_end_plays_on_from_0() {
    let dir = TempDir::new("loop-on");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 1_000);
    let (feed, mut reader) = playing_feed(&path);
    play(&feed, &mut reader, 600, RATE);

    feed.set_looping(true);
    let lefts = play(&feed, &mut reader, 600, RATE);

    let expected: Vec<f32> = (600..1_000).chain(0..200).map(step).collect();
    assert_eq!(lefts, expected);
    let status = feed.status(None, RATE);
    assert!(status.playing);
    assert!(!status.ended);
    assert_eq!(status.position, 200);
}

/// 30 000 frames at 44.1 kHz are 32 653.06 ring frames at 48 kHz.
#[test]
fn loop_off_in_a_resampled_file_stops_on_its_file_end() {
    let dir = TempDir::new("resampled-loop-off");
    let path = ramp_wav(&dir.0, "take.wav", 2, 44_100, 30_000);
    let (feed, mut reader) = looping_feed(&path);
    play(&feed, &mut reader, 48_000, RATE);

    feed.set_looping(false);
    assert_eq!(feed.shown_position(), 44_100 - 30_000);
    play_to_end(&feed, &mut reader);

    assert_eq!(feed.popped.load(Ordering::Relaxed), 2 * 32_653 + 1);
    assert_eq!(feed.status(None, RATE).position, 30_000);

    feed.set_looping(true);
    feed.seek(29_000);
    settle(&feed, &mut reader);
    feed.set_playing(true);
    feed.set_looping(false);
    feed.set_looping(true);
    play(&feed, &mut reader, 2_400, RATE);
    assert_eq!(feed.shown_position(), 2_400 * 441 / 480 - 1_000);
}

#[test]
fn a_file_parked_at_its_end_has_ended() {
    let dir = TempDir::new("parked-end");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 6);
    let feed = FileFeed::new();
    let mut reader = FileReader::default();
    feed.set_active(true);
    park(&feed, &path, 6);
    assert!(
        !feed.status(None, RATE).ended,
        "not while the seek is pending"
    );

    reader.step(&feed);
    block(&feed, 0, RATE);
    assert!(feed.status(None, RATE).ended, "before the reader finishes");
    settle(&feed, &mut reader);

    let status = feed.status(None, RATE);
    assert!(status.ended);
    assert_eq!(status.position, 6);
}

#[test]
fn a_looping_file_parked_at_its_end_wraps() {
    let dir = TempDir::new("parked-loop");
    let path = ramp_wav(&dir.0, "take.wav", 2, RATE, 6);
    let feed = FileFeed::new();
    let mut reader = FileReader::default();
    feed.set_active(true);
    feed.set_looping(true);
    park(&feed, &path, 6);
    settle(&feed, &mut reader);
    assert!(!feed.status(None, RATE).ended);

    feed.set_playing(true);
    assert_eq!(block(&feed, 2, RATE), vec![(0.0, 0.0), (step(1), -step(1))]);
    assert_eq!(feed.shown_position(), 2);
}

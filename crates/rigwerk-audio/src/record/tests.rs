use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::{
    dry_take_path, push_device_frame, DryInput, DryTake, RecordEvent, RecordPhase, RecordRing,
    RecordSource, RecordStatus, Recorder, TakeStart, RECORD_SECONDS,
};
use crate::output_map::DeviceFrame;

const IEEE_FLOAT_GUID: [u8; 16] = [
    0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71,
];

struct TempTake {
    dir: PathBuf,
}

impl TempTake {
    fn new(name: &str) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("rigwerk-record-{name}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    /// Parent does not exist yet.  The writer creates it.
    fn wav(&self) -> PathBuf {
        self.dir.join("nested").join("take.wav")
    }
}

impl Drop for TempTake {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn simultaneous_writers_reserve_distinct_takes() {
    let temp = TempTake::new("collision");
    let path = temp.wav();
    let first = Recorder::new();
    let second = Recorder::new();
    let dry = DryTake {
        path: dry_take_path(&path),
        input: DryInput::In1,
    };
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&dry.path, b"leftover dry take").unwrap();

    for recorder in [&first, &second] {
        assert!(recorder.arm(
            path.clone(),
            8,
            1,
            RecordSource::Clock,
            Some(dry.clone()),
            TakeStart::Now,
        ));
    }
    wait_phase(&first, RecordPhase::Recording);
    wait_phase(&second, RecordPhase::Recording);
    first.push(RecordSource::Clock, &[0.25], [0.5, 0.0]);
    second.push(RecordSource::Clock, &[0.75], [1.0, 0.0]);
    let first = finish(&first);
    let second = finish(&second);
    let path_for = |status: &RecordStatus| PathBuf::from(status.path.as_ref().unwrap());
    let first_path = path_for(&first);
    let second_path = path_for(&second);
    assert_ne!(first_path, second_path);
    assert_eq!(read_wav(&first_path).samples, [0.25]);
    assert_eq!(read_wav(&second_path).samples, [0.75]);
    assert_eq!(read_wav(&dry_take_path(&first_path)).samples, [0.5]);
    assert_eq!(read_wav(&dry_take_path(&second_path)).samples, [1.0]);
    assert_eq!(std::fs::read(&dry.path).unwrap(), b"leftover dry take");
    assert!(!path.exists());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_changed_output_stops_feeding_the_take_before_reindexing() {
    use crate::shared::{ExtraOutputLink, ExtraOutputPlan};

    let temp = TempTake::new("removed-output");
    let engine = crate::AudioEngine::new(48_000);
    let shared = &engine.shared;
    let recorder = &shared.recorder;
    let host = if cfg!(target_os = "windows") {
        "wasapi"
    } else if cfg!(target_os = "linux") {
        "alsa"
    } else {
        "coreaudio"
    };
    let cable = format!("{host}:cable");
    let mut plan = ExtraOutputPlan {
        count: 2,
        ..Default::default()
    };
    plan.slots[0] = ExtraOutputLink {
        device_id: cable.clone(),
        ..Default::default()
    };
    plan.slots[1] = ExtraOutputLink {
        device_id: format!("{host}:speakers"),
        ..Default::default()
    };
    shared.set_extra_outputs(&[Default::default(); 2], &plan, &[]);
    assert!(shared.open_extra_output_stream(0, &cable, 8));
    let source = RecordSource::ExtraOutput(0);
    assert!(engine.arm_recording(temp.wav(), source, None, TakeStart::WithFile));
    wait_phase(recorder, RecordPhase::Recording);
    recorder.release_hold();
    recorder.push(source, &[0.25], [0.0; 2]);

    plan.slots[0] = plan.slots[1].clone();
    plan.count = 1;
    shared.set_extra_outputs(&[Default::default()], &plan, &[]);
    assert!(!shared.file_feed.cancel_start_with_take());
    recorder.push(source, &[0.75], [0.0; 2]);
    wait_phase(recorder, RecordPhase::Idle);
    assert_eq!(read_wav(&temp.wav()).samples, [0.25, 0.0]);
    assert!(recorder
        .take_events()
        .iter()
        .any(|event| matches!(event, RecordEvent::SourceChanged)));
    assert!(!shared.open_extra_output_stream(0, &cable, 8));
    assert!(!engine.arm_recording(temp.wav(), source, None, TakeStart::Now));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn closing_the_engine_finalizes_the_recording() {
    let temp = TempTake::new("engine-drop");
    let engine = crate::AudioEngine::new(48_000);
    let recorder = &engine.shared.recorder;
    assert!(recorder.arm(temp.wav(), 8, 1, RecordSource::Clock, None, TakeStart::Now));
    wait_phase(recorder, RecordPhase::Recording);
    recorder.push(RecordSource::Clock, &[0.375], [0.0; 2]);
    drop(engine);
    let take = read_wav(&temp.wav());
    assert_eq!(take.data_size, 4);
    assert_eq!(take.samples, [0.375]);
}

pub struct Wav {
    rate: u32,
    channels: u16,
    mask: u32,
    data_size: u32,
    samples: Vec<f32>,
}

pub fn read_wav(path: &std::path::Path) -> Wav {
    let bytes = std::fs::read(path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
    assert!(bytes.len() >= 68, "header truncated: {} bytes", bytes.len());
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[12..16], b"fmt ");
    assert_eq!(u32::from_le_bytes(bytes[16..20].try_into().unwrap()), 40);
    assert_eq!(
        u16::from_le_bytes(bytes[20..22].try_into().unwrap()),
        0xFFFE
    );
    let channels = u16::from_le_bytes(bytes[22..24].try_into().unwrap());
    let rate = u32::from_le_bytes(bytes[24..28].try_into().unwrap());
    let byte_rate = u32::from_le_bytes(bytes[28..32].try_into().unwrap());
    let block_align = u16::from_le_bytes(bytes[32..34].try_into().unwrap());
    assert_eq!(block_align, channels * 4);
    assert_eq!(byte_rate, rate * u32::from(block_align));
    assert_eq!(u16::from_le_bytes(bytes[34..36].try_into().unwrap()), 32);
    assert_eq!(u16::from_le_bytes(bytes[36..38].try_into().unwrap()), 22);
    assert_eq!(u16::from_le_bytes(bytes[38..40].try_into().unwrap()), 32);
    let mask = u32::from_le_bytes(bytes[40..44].try_into().unwrap());
    assert_eq!(&bytes[44..60], &IEEE_FLOAT_GUID);
    assert_eq!(&bytes[60..64], b"data");
    let data_size = u32::from_le_bytes(bytes[64..68].try_into().unwrap());
    let riff_size = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    assert_eq!(riff_size as usize, bytes.len() - 8, "RIFF size");
    assert_eq!(data_size as usize, bytes.len() - 68, "data size");
    assert_eq!(data_size % 4, 0);
    let mut samples = Vec::with_capacity(data_size as usize / 4);
    for chunk in bytes[68..68 + data_size as usize].chunks_exact(4) {
        samples.push(f32::from_le_bytes(chunk.try_into().unwrap()));
    }
    Wav {
        rate,
        channels,
        mask,
        data_size,
        samples,
    }
}

pub fn wait_until(recorder: &Recorder, done: impl Fn(&RecordStatus) -> bool) -> RecordStatus {
    let start = Instant::now();
    loop {
        let status = recorder.status();
        if done(&status) {
            return status;
        }
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "timed out, last status {status:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn wait_phase(recorder: &Recorder, phase: RecordPhase) -> RecordStatus {
    let status = wait_until(recorder, |status| {
        status.phase == phase || status.phase == RecordPhase::Failed
    });
    assert_eq!(status.phase, phase, "{status:?}");
    status
}

pub fn finish(recorder: &Recorder) -> RecordStatus {
    recorder.disarm();
    wait_phase(recorder, RecordPhase::Idle)
}

/// No writer thread, so this is the only producer and consumer.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_full_ring_refuses_the_next_frame_and_keeps_the_rest_in_order() {
    let rate = 8u32;
    let capacity = rate as usize * RECORD_SECONDS as usize;
    assert_eq!(RECORD_SECONDS, 5);
    assert_eq!(capacity, 40);

    let ring = RecordRing::new(rate, 1, None);
    assert_eq!(ring.capacity, capacity as u64);

    let mut pushed = Vec::with_capacity(capacity);
    for index in 0..capacity {
        let sample = index as f32;
        assert!(
            ring.push(&[sample], [0.0; 2]),
            "frame {index} refused before full"
        );
        pushed.push(sample);
    }
    assert!(
        !ring.push(&[capacity as f32], [0.0; 2]),
        "a full ring accepted"
    );

    let mut drained = Vec::with_capacity(capacity);
    let mut frame = [0.0f32; 1];
    while ring.pop(&mut frame[..1]) {
        drained.push(frame[0]);
    }
    assert_eq!(drained, pushed);
    assert!(!ring.pop(&mut frame[..1]));
}

/// A frame that does not fit is dropped from both files, so neither
/// runs ahead of the other.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_full_ring_drops_the_take_and_the_dry_frame_together() {
    let ring = RecordRing::new(8, 2, Some(DryInput::Both));
    for index in 0..40 {
        let sample = index as f32;
        assert!(ring.push(&[sample, -sample], [sample + 0.5, -sample - 0.5]));
    }
    assert!(!ring.push(&[99.0, 99.0], [99.0, 99.0]));
    let mut frame = [0.0f32; 4];
    let mut count = 0;
    while ring.pop(&mut frame) {
        let sample = count as f32;
        assert_eq!(frame, [sample, -sample, sample + 0.5, -sample - 0.5]);
        count += 1;
    }
    assert_eq!(count, 40);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_dry_take_of_in_1_is_a_mono_file_beside_the_take() {
    let temp = TempTake::new("dry");
    let recorder = Recorder::new();
    let dry_path = temp.dir.join("nested").join("take dry.wav");
    let dry = DryTake {
        path: dry_path.clone(),
        input: DryInput::In1,
    };
    assert!(recorder.arm(
        temp.wav(),
        8,
        2,
        RecordSource::Clock,
        Some(dry),
        TakeStart::Now
    ));
    wait_phase(&recorder, RecordPhase::Recording);
    let mapped = DeviceFrame::from_lanes(&[0.5, -0.25], 2).with_input([0.125, -0.75]);
    push_device_frame(&recorder, RecordSource::Clock, &mapped, 2);
    recorder.push(RecordSource::Clock, &[0.25, 0.75], [-0.5, 1.0]);
    // Another endpoint's frame and its input stay out of both files.
    recorder.push(RecordSource::ExtraOutput(0), &[9.0, 9.0], [9.0, 9.0]);

    let done = finish(&recorder);
    assert!(done.error.is_none(), "{done:?}");
    assert_eq!(done.dry_path, Some(dry_path.display().to_string()));
    let take = read_wav(&temp.wav());
    assert_eq!(take.channels, 2);
    assert_eq!(take.samples, vec![0.5, -0.25, 0.25, 0.75]);
    let dry = read_wav(&dry_path);
    assert_eq!(dry.rate, 8);
    assert_eq!(dry.channels, 1);
    assert_eq!(dry.mask, 0x1);
    assert_eq!(dry.samples, vec![0.125, -0.5]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_take_without_a_dry_take_writes_one_file() {
    let temp = TempTake::new("no-dry");
    let recorder = Recorder::new();
    assert!(recorder.arm(temp.wav(), 8, 1, RecordSource::Clock, None, TakeStart::Now));
    wait_phase(&recorder, RecordPhase::Recording);
    let done = finish(&recorder);
    assert_eq!(done.dry_path, None);
    let files = std::fs::read_dir(temp.dir.join("nested")).unwrap().count();
    assert_eq!(files, 1);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn dry_input_follows_the_enabled_inputs() {
    assert_eq!(DryInput::from_enabled(true, true), Some(DryInput::Both));
    assert_eq!(DryInput::from_enabled(true, false), Some(DryInput::In1));
    assert_eq!(DryInput::from_enabled(false, true), Some(DryInput::In2));
    assert_eq!(DryInput::from_enabled(false, false), None);
    assert_eq!(DryInput::Both.channels(), 2);
    assert_eq!(DryInput::In2.channels(), 1);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_full_ring_accounts_for_every_frame() {
    let rate = 8u32;
    let capacity = rate as usize * RECORD_SECONDS as usize;
    assert_eq!(RECORD_SECONDS, 5);
    assert_eq!(capacity, 40);

    let temp = TempTake::new("full");
    let recorder = Recorder::new();
    assert!(recorder.arm(
        temp.wav(),
        rate,
        1,
        RecordSource::Clock,
        None,
        TakeStart::Now
    ));
    wait_phase(&recorder, RecordPhase::Recording);

    // Twice the ring.  The writer drains during the burst, so which frames
    // land depends on timing; only the accounting and the order are fixed.
    let total = 2 * capacity;
    let mut pushed = Vec::with_capacity(total);
    for index in 0..total {
        let sample = index as f32;
        recorder.push(RecordSource::Clock, &[sample], [0.0; 2]);
        pushed.push(sample);
    }
    let live = recorder.status();
    assert_eq!(live.phase, RecordPhase::Recording);
    assert_eq!(live.rate, rate);
    assert_eq!(live.channels, 1);
    assert_eq!(live.frames + live.overruns, total as u64, "{live:?}");

    let done = finish(&recorder);
    assert!(done.error.is_none(), "{done:?}");
    assert_eq!(done.frames, live.frames);
    assert_eq!(done.overruns, live.overruns);
    assert_eq!(done.rate, rate);
    assert_eq!(done.channels, 1);
    assert_eq!(done.frames + done.overruns, total as u64, "{done:?}");

    let wav = read_wav(&temp.wav());
    assert_eq!(wav.rate, rate);
    assert_eq!(wav.channels, 1);
    assert_eq!(wav.mask, 0x1);
    // Every accepted frame, once, in push order.  A dropped frame is absent,
    // not reordered, repeated, or replaced.
    assert_eq!(wav.samples.len(), done.frames as usize);
    // Frame 0 is always accepted: the burst starts while the status is
    // Recording and nothing has been pushed yet, so the ring is empty.
    assert_eq!(wav.samples.first(), Some(&0.0));
    let mut previous = None;
    for &sample in &wav.samples {
        let index = sample as usize;
        assert!(index < total, "not a pushed frame: {sample}");
        assert_eq!(sample, pushed[index], "not a pushed frame: {sample}");
        assert!(
            previous.is_none_or(|previous| index > previous),
            "repeated or out of order: frame {index} after {previous:?}"
        );
        previous = Some(index);
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn frames_are_channel_interleaved_and_other_sources_are_ignored() {
    let temp = TempTake::new("interleaved");
    let recorder = Recorder::new();
    assert!(recorder.arm(
        temp.wav(),
        8,
        2,
        RecordSource::ExtraOutput(1),
        None,
        TakeStart::Now
    ));
    wait_phase(&recorder, RecordPhase::Recording);

    recorder.push(RecordSource::Clock, &[9.0, 9.0], [0.0; 2]);
    recorder.push(RecordSource::ExtraOutput(0), &[8.0, 8.0], [0.0; 2]);
    recorder.push(RecordSource::ExtraOutput(1), &[0.25, -0.5], [0.0; 2]);
    recorder.push(RecordSource::ExtraOutput(2), &[7.0, 7.0], [0.0; 2]);
    recorder.push(RecordSource::ExtraOutput(1), &[0.75, 0.125], [0.0; 2]);
    let live = recorder.status();
    assert_eq!(live.frames, 2);
    assert_eq!(live.overruns, 0);

    let done = finish(&recorder);
    assert!(done.error.is_none(), "{done:?}");
    let wav = read_wav(&temp.wav());
    assert_eq!(wav.channels, 2);
    assert_eq!(wav.mask, 0x3);
    assert_eq!(wav.rate, 8);
    assert_eq!(wav.samples, vec![0.25, -0.5, 0.75, 0.125]);
    assert_eq!(wav.data_size as usize, wav.samples.len() * 4);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn arm_returns_false_while_a_take_is_recording() {
    let temp = TempTake::new("busy");
    let recorder = Recorder::new();
    let path = temp.wav();
    assert!(recorder.arm(
        path.clone(),
        8,
        1,
        RecordSource::Clock,
        None,
        TakeStart::Now
    ));
    wait_phase(&recorder, RecordPhase::Recording);
    assert!(!recorder.arm(
        path,
        48_000,
        2,
        RecordSource::ExtraOutput(0),
        None,
        TakeStart::Now
    ));
    let status = recorder.status();
    assert_eq!(status.phase, RecordPhase::Recording);
    assert_eq!(status.rate, 8);
    assert_eq!(status.channels, 1);
    let done = finish(&recorder);
    assert!(done.error.is_none(), "{done:?}");
    assert!(recorder.arm(temp.wav(), 8, 1, RecordSource::Clock, None, TakeStart::Now));
    wait_phase(&recorder, RecordPhase::Recording);
    finish(&recorder);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_push_while_idle_does_nothing() {
    let recorder = Recorder::new();
    let mapped = DeviceFrame::from_lanes(&[0.5, -0.25], 2);
    recorder.push(RecordSource::Clock, &[0.5, -0.25], [0.0; 2]);
    push_device_frame(&recorder, RecordSource::ExtraOutput(0), &mapped, 2);
    recorder.disarm();
    let status = recorder.status();
    assert_eq!(status.phase, RecordPhase::Idle);
    assert_eq!(status.frames, 0);
    assert_eq!(status.overruns, 0);
    assert_eq!(status.rate, 0);
    assert!(status.error.is_none());
    assert!(status.path.is_none());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_zero_rate_fails_on_the_writer_and_a_later_arm_works() {
    let temp = TempTake::new("rate");
    let recorder = Recorder::new();
    assert!(recorder.arm(temp.wav(), 0, 2, RecordSource::Clock, None, TakeStart::Now));
    let failed = wait_until(&recorder, |status| status.phase == RecordPhase::Failed);
    assert_eq!(failed.phase, RecordPhase::Failed);
    assert!(
        failed
            .error
            .as_deref()
            .is_some_and(|message| message.contains("sample rate")),
        "{failed:?}"
    );
    assert!(!temp.wav().exists());

    assert!(recorder.arm(temp.wav(), 8, 1, RecordSource::Clock, None, TakeStart::Now));
    wait_phase(&recorder, RecordPhase::Recording);
    recorder.push(RecordSource::Clock, &[0.5], [0.0; 2]);
    let done = finish(&recorder);
    assert!(done.error.is_none(), "{done:?}");
    assert_eq!(read_wav(&temp.wav()).samples, vec![0.5]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn push_device_frame_writes_the_mapped_channels() {
    let temp = TempTake::new("device");
    let recorder = Recorder::new();
    assert!(recorder.arm(temp.wav(), 8, 2, RecordSource::Clock, None, TakeStart::Now));
    wait_phase(&recorder, RecordPhase::Recording);
    let mapped = DeviceFrame::from_lanes(&[0.25, -0.5, 0.75], 2);
    push_device_frame(&recorder, RecordSource::ExtraOutput(3), &mapped, 2);
    push_device_frame(&recorder, RecordSource::Clock, &mapped, 2);
    let done = finish(&recorder);
    assert!(done.error.is_none(), "{done:?}");
    assert_eq!(done.frames, 1);
    assert_eq!(read_wav(&temp.wav()).samples, vec![0.25, -0.5]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn push_device_frame_leaves_the_click_out_unless_asked() {
    let temp = TempTake::new("click");
    let recorder = Recorder::new();
    assert!(!recorder.with_click());
    assert!(recorder.arm(temp.wav(), 8, 2, RecordSource::Clock, None, TakeStart::Now));
    wait_phase(&recorder, RecordPhase::Recording);
    let mapped = DeviceFrame::from_both_lanes(&[0.75, -0.5], &[0.25, -0.5], 2);
    push_device_frame(&recorder, RecordSource::Clock, &mapped, 2);
    // Mid-take, the next frame follows the switch.
    recorder.set_with_click(true);
    push_device_frame(&recorder, RecordSource::Clock, &mapped, 2);
    recorder.set_with_click(false);
    push_device_frame(&recorder, RecordSource::Clock, &mapped, 2);
    let done = finish(&recorder);
    assert!(done.error.is_none(), "{done:?}");
    assert_eq!(
        read_wav(&temp.wav()).samples,
        vec![0.25, -0.5, 0.75, -0.5, 0.25, -0.5]
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn channel_count_is_clamped_and_past_stereo_the_mask_is_zero() {
    let temp = TempTake::new("clamp");
    let recorder = Recorder::new();
    assert!(recorder.arm(temp.wav(), 8, 0, RecordSource::Clock, None, TakeStart::Now));
    wait_phase(&recorder, RecordPhase::Recording);
    assert_eq!(recorder.status().channels, 1);
    recorder.push(RecordSource::Clock, &[0.5, 0.25], [0.0; 2]);
    let done = finish(&recorder);
    assert!(done.error.is_none(), "{done:?}");
    let wav = read_wav(&temp.wav());
    assert_eq!(wav.channels, 1);
    assert_eq!(wav.mask, 0x1);
    assert_eq!(wav.samples, vec![0.5]);

    let surround = temp.wav().with_file_name("surround.wav");
    assert!(recorder.arm(
        surround.clone(),
        8,
        100,
        RecordSource::Clock,
        None,
        TakeStart::Now
    ));
    wait_phase(&recorder, RecordPhase::Recording);
    assert_eq!(recorder.status().channels, 9);
    let frame = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];
    recorder.push(RecordSource::Clock, &frame, [0.0; 2]);
    let done = finish(&recorder);
    assert!(done.error.is_none(), "{done:?}");
    let wav = read_wav(&surround);
    assert_eq!(wav.channels, 9);
    assert_eq!(wav.mask, 0);
    assert_eq!(wav.samples, &frame[..9]);
}

/// A take held for the file input writes nothing until it is released,
/// and the next take starts unheld.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_held_take_starts_on_its_release() {
    let temp = TempTake::new("held");
    let recorder = Recorder::new();
    assert!(recorder.arm(
        temp.wav(),
        8,
        1,
        RecordSource::Clock,
        None,
        TakeStart::WithFile
    ));
    wait_phase(&recorder, RecordPhase::Recording);
    assert!(recorder.is_recording());
    recorder.push(RecordSource::Clock, &[0.25], [0.0; 2]);
    assert_eq!(recorder.status().frames, 0);
    recorder.release_hold();
    recorder.push(RecordSource::Clock, &[0.5], [0.0; 2]);
    let done = finish(&recorder);
    assert!(done.error.is_none(), "{done:?}");
    assert_eq!(read_wav(&temp.wav()).samples, vec![0.5]);

    let next = TempTake::new("held-next");
    assert!(recorder.arm(next.wav(), 8, 1, RecordSource::Clock, None, TakeStart::Now));
    wait_phase(&recorder, RecordPhase::Recording);
    recorder.push(RecordSource::Clock, &[0.75], [0.0; 2]);
    finish(&recorder);
    assert_eq!(read_wav(&next.wav()).samples, vec![0.75]);
}

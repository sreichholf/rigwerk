use super::*;
use crate::path::{pan_gains, MAX_PATHS, PATH_LEVEL_MAX_DB};

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_settled_frame_matches_the_mapper() {
    let mut map = ChannelMap::default();
    map.set(MixSide::R, 2, true);
    map.set(MixSide::L, 3, true);
    let cases = [
        OutputDeviceSettings::default(),
        OutputDeviceSettings {
            level_db: -6.0,
            path_map: PathMapSettings::first(map),
            unused: UnusedChannels::Silent,
            ..OutputDeviceSettings::default()
        },
        OutputDeviceSettings {
            mute: true,
            ..OutputDeviceSettings::default()
        },
    ];
    for settings in cases {
        for channels in [1, 2, 6] {
            let controls = DeviceControls::new();
            controls.set(&settings);
            let mut mapper = DeviceMapper::new(channels);
            mapper.begin_block(&controls, 64.0);
            let mapped = mapper.map(0.5, -0.25);
            let settled = settings.settled_sum(
                ONE_PATH,
                [1.0; MAX_PATHS],
                [[1.0; 2]; MAX_PATHS],
                channels,
                0.5,
                -0.25,
            );
            for (channel, sample) in settled.iter().enumerate() {
                let expected = mapped.sample(channel);
                assert!(
                    (sample - expected).abs() < 1.0e-6,
                    "{settings:?} {channels} ch, channel {channel}: {sample} != {expected}"
                );
            }
        }
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn settled_sum_follows_pan_and_leaves_centre_unchanged() {
    let settings = OutputDeviceSettings::default();
    let centre = [[1.0; 2]; MAX_PATHS];
    let plain = settings.settled_sum(ONE_PATH, [1.0; MAX_PATHS], centre, 6, 0.5, -0.25);
    let mut explicit = centre;
    explicit[0] = pan_gains(0.0);
    let same = settings.settled_sum(ONE_PATH, [1.0; MAX_PATHS], explicit, 6, 0.5, -0.25);
    assert_eq!(
        plain
            .iter()
            .map(|sample| sample.to_bits())
            .collect::<Vec<_>>(),
        same.iter()
            .map(|sample| sample.to_bits())
            .collect::<Vec<_>>(),
        "centre pan is a copy"
    );
    let [gain_l, gain_r] = pan_gains(-1.0);
    let mut hard_left = centre;
    hard_left[0] = [gain_l, gain_r];
    let panned = settings.settled_sum(ONE_PATH, [1.0; MAX_PATHS], hard_left, 6, 0.5, -0.25);
    let left = 0.5 * gain_l;
    let right = -0.25 * gain_r;
    let mono = (left + right) * 0.5;
    assert_eq!((panned[0], panned[1]), (left, right));
    assert!(
        panned[2..6].iter().all(|sample| *sample == mono),
        "{panned:?}"
    );
    assert_ne!(panned[0].to_bits(), plain[0].to_bits());
}

const RAMP: f32 = 288.0;

pub fn mapped_device(
    settings: OutputDeviceSettings,
    channels: usize,
) -> (DeviceMapper, DeviceControls) {
    let controls = DeviceControls::new();
    controls.set(&settings);
    let mut mapper = DeviceMapper::new(channels);
    mapper.begin_block(&controls, RAMP);
    (mapper, controls)
}

pub fn samples(frame: &DeviceFrame, channels: usize) -> Vec<f32> {
    (0..channels).map(|channel| frame.sample(channel)).collect()
}

pub fn bits(values: &[f32]) -> Vec<u32> {
    values.iter().map(|value| value.to_bits()).collect()
}

/// Awkward inputs: signed zeros, rounding-sensitive pairs, subnormals,
/// hot and huge values.
const PAIRS: [(f32, f32); 12] = [
    (0.5, -0.25),
    (-0.0, 0.0),
    (-0.0, -0.0),
    (0.0, -0.0),
    (0.1, 0.2),
    (1.0e-30, -3.0e-30),
    (1.0e-40, 2.0e-41),
    (1.7, -2.3),
    (f32::MAX, f32::MAX),
    (0.333_333_34, 0.666_666_7),
    (-1.0, 1.0),
    (0.123_456_79, -0.987_654_3),
];

/// Pairs the safety ceiling does not touch.  Hot pairs are covered by
/// [`the_safety_ceiling_holds_a_hot_signal_and_publishes_the_reduction`].
pub fn under_the_ceiling((left, right): &(f32, f32)) -> bool {
    left.abs().max(right.abs()) <= crate::safety_ceiling_linear()
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_default_map_writes_exactly_what_the_output_always_wrote() {
    for channels in [1, 2, 3, 4, 8, 10] {
        let (mut mapper, controls) = mapped_device(OutputDeviceSettings::default(), channels);
        // Two blocks: the adopted first block and a steady later one.
        for block in 0..2 {
            if block == 1 {
                mapper.begin_block(&controls, RAMP);
            }
            for (left, right) in PAIRS.into_iter().filter(under_the_ceiling) {
                let mut expected = vec![0.0f32; channels];
                old_write_frame(&mut expected, left, right);
                let got = samples(mapper.map(left, right), channels);
                assert_eq!(
                    bits(&got),
                    bits(&expected),
                    "{channels} ch, block {block}, ({left:e}, {right:e})"
                );
            }
        }
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_safety_ceiling_holds_a_hot_signal_and_publishes_the_reduction() {
    let ceiling = crate::safety_ceiling_linear();
    let (mut mapper, controls) = mapped_device(OutputDeviceSettings::default(), 2);
    let quiet = samples(mapper.map(-0.0, 0.25), 2);
    assert_eq!(bits(&quiet), bits(&[-0.0, 0.25]));

    let hot = samples(mapper.map(1.0, -0.5), 2);
    assert_eq!(hot[0], ceiling);
    assert!((hot[1] + 0.5 * ceiling).abs() < 1.0e-6, "{}", hot[1]);
    mapper.end_block(&controls);
    let gr = controls.reduction_db();
    assert!(
        (gr - 1.0).abs() < 0.05,
        "full scale is about 1 dB under: {gr}"
    );

    // Mute is after the ceiling: a snapped mute is silence, and the
    // reduction is still the levelled signal.
    let (mut mapper, controls) = mapped_device(
        OutputDeviceSettings {
            mute: true,
            ..OutputDeviceSettings::default()
        },
        2,
    );
    let silenced = samples(mapper.map(1.0, -1.0), 2);
    assert_eq!(silenced, [0.0, 0.0]);
    mapper.end_block(&controls);
    assert!(
        controls.reduction_db() >= crate::SAFETY_GR_DB,
        "limiter runs before mute: {}",
        controls.reduction_db()
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn both_sides_on_one_channel_play_their_average() {
    let settings = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap {
            left: 0b01,
            right: 0b01,
        }),
        unused: UnusedChannels::Silent,
        ..OutputDeviceSettings::default()
    };
    let (mut mapper, _) = mapped_device(settings, 2);
    assert_eq!(samples(mapper.map(0.5, -0.25), 2), [0.125, 0.0]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn silent_leaves_unreached_channels_at_zero() {
    let settings = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap {
            left: 0b0100,
            right: 0b1000,
        }),
        unused: UnusedChannels::Silent,
        ..OutputDeviceSettings::default()
    };
    let (mut mapper, _) = mapped_device(settings, 4);
    let out = samples(mapper.map(0.5, -0.25), 4);
    assert_eq!(out, [0.0, 0.0, 0.5, -0.25]);
    assert_eq!(bits(&out[..2]), [0, 0], "silence is +0");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_mono_device_reads_any_map_as_both_sides() {
    let swapped = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap {
            left: 0b10,
            right: 0,
        }),
        unused: UnusedChannels::Silent,
        ..OutputDeviceSettings::default()
    };
    let (mut mapper, _) = mapped_device(swapped, 1);
    assert_eq!(samples(mapper.map(0.5, -0.25), 1), [0.125]);

    let empty = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap { left: 0, right: 0 }),
        ..swapped
    };
    let (mut mapper, _) = mapped_device(empty, 1);
    assert_eq!(samples(mapper.map(0.5, -0.25), 1), [0.0]);
    let (mut mapper, _) = mapped_device(
        OutputDeviceSettings {
            unused: UnusedChannels::MonoCopy,
            ..empty
        },
        1,
    );
    assert_eq!(samples(mapper.map(0.5, -0.25), 1), [0.125]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn channels_past_the_maximum_are_unused() {
    let all = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap {
            left: 0xff,
            right: 0,
        }),
        ..OutputDeviceSettings::default()
    };
    let (mut mapper, _) = mapped_device(all, 10);
    let out = samples(mapper.map(0.5, -0.25), 10);
    assert_eq!(&out[..8], &[0.5; 8]);
    assert_eq!(&out[8..], &[0.125; 2]);

    let silent = OutputDeviceSettings {
        unused: UnusedChannels::Silent,
        ..all
    };
    let (mut mapper, _) = mapped_device(silent, 10);
    let out = samples(mapper.map(0.5, -0.25), 10);
    assert_eq!(&out[8..], &[0.0; 2]);
    // Past the device's own channels there is nothing to play.
    assert_eq!(mapper.map(0.5, -0.25).sample(10), 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_device_level_scales_after_the_map() {
    let settings = OutputDeviceSettings {
        level_db: -6.0,
        ..OutputDeviceSettings::default()
    };
    let (mut mapper, _) = mapped_device(settings, 3);
    let gain = 10.0f32.powf(-6.0 / 20.0);
    let out = samples(mapper.map(0.5, -0.25), 3);
    assert_eq!(out, [0.5 * gain, -0.25 * gain, 0.125 * gain]);
    assert!((gain - 0.501).abs() < 0.001);
}

pub fn run(
    mapper: &mut DeviceMapper,
    controls: &DeviceControls,
    channels: usize,
    frames: usize,
) -> Vec<Vec<f32>> {
    mapper.begin_block(controls, RAMP);
    let out = (0..frames)
        .map(|_| samples(mapper.map(0.5, -0.25), channels))
        .collect();
    mapper.end_block(controls);
    out
}

pub fn largest_step(out: &[Vec<f32>], channel: usize) -> f32 {
    out.windows(2)
        .map(|pair| (pair[1][channel] - pair[0][channel]).abs())
        .fold(0.0, f32::max)
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn device_mute_fades_to_silence() {
    let (mut mapper, controls) = mapped_device(OutputDeviceSettings::default(), 2);
    let _adopted = run(&mut mapper, &controls, 2, 16);
    controls.set(&OutputDeviceSettings {
        mute: true,
        ..OutputDeviceSettings::default()
    });
    let out = run(&mut mapper, &controls, 2, 400);
    assert!(out[0][0] > 0.49 && out[0][0] < 0.5);
    assert!(largest_step(&out, 0) < 0.5 / 100.0);
    let settled = out
        .iter()
        .position(|frame| frame.iter().all(|value| *value == 0.0))
        .expect("mute reaches silence");
    assert!(settled <= RAMP as usize + 1, "{settled}");
    assert!(out[settled..]
        .iter()
        .all(|frame| frame.iter().all(|value| *value == 0.0)));
    let meters = controls.meters();
    assert!(meters[0] > 0.49, "the block's peak includes the fade");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_map_change_crossfades_and_settles() {
    let (mut mapper, controls) = mapped_device(OutputDeviceSettings::default(), 4);
    let before = run(&mut mapper, &controls, 4, 16);
    assert_eq!(before[15], [0.5, -0.25, 0.125, 0.125]);

    // Swap the sides and silence the rest.
    let swapped = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap {
            left: 0b10,
            right: 0b01,
        }),
        unused: UnusedChannels::Silent,
        ..OutputDeviceSettings::default()
    };
    controls.set(&swapped);
    let mut out = run(&mut mapper, &controls, 4, 100);
    // A block boundary mid-ramp continues the same slope.
    out.extend(run(&mut mapper, &controls, 4, 300));
    let full = 0.75;
    for channel in 0..4 {
        let step = largest_step(&out, channel);
        assert!(step < full / 100.0, "channel {channel} stepped by {step}");
    }
    assert!(out[0][0] > 0.49, "the first sample barely moves");
    let mid = &out[144];
    assert!(mid[0] > -0.2 && mid[0] < 0.45, "{mid:?}");
    assert_eq!(*out.last().unwrap(), [-0.25, 0.5, 0.0, 0.0]);
    let settled = out
        .iter()
        .position(|frame| frame[..] == [-0.25, 0.5, 0.0, 0.0])
        .expect("the new map is reached");
    assert!(settled <= RAMP as usize + 1, "{settled}");
    assert!(out[settled..]
        .iter()
        .all(|frame| frame[..] == [-0.25, 0.5, 0.0, 0.0]));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn meters_hold_each_channels_block_peak() {
    let settings = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap {
            left: 0b001,
            right: 0b100,
        }),
        unused: UnusedChannels::Silent,
        ..OutputDeviceSettings::default()
    };
    let controls = DeviceControls::new();
    controls.set(&settings);
    let mut mapper = DeviceMapper::new(3);
    mapper.begin_block(&controls, RAMP);
    mapper.map(0.25, 0.1);
    mapper.map(-0.75, -0.5);
    mapper.map(0.5, 0.2);
    mapper.end_block(&controls);
    let meters = controls.meters();
    assert_eq!(meters[..3], [0.75, 0.0, 0.5]);
    assert!(meters[3..].iter().all(|meter| *meter == 0.0));
    mapper.publish_channels(&controls);
    assert_eq!(controls.channels(), 3);

    // The next block starts its peaks over.
    mapper.begin_block(&controls, RAMP);
    mapper.map(0.1, 0.0);
    mapper.end_block(&controls);
    assert_eq!(controls.meters()[..3], [0.1, 0.0, 0.0]);

    controls.reset();
    assert_eq!(controls.meters(), [0.0; MAX_OUTPUT_CHANNELS]);
    assert_eq!(controls.channels(), 0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn controls_store_the_sanitized_level_and_copy_to_a_new_run() {
    let controls = DeviceControls::new();
    let (map, unused, gain) = controls.load();
    assert_eq!(
        (map, unused, gain),
        (ChannelMap::default(), UnusedChannels::MonoCopy, 1.0)
    );
    let settings = OutputDeviceSettings {
        level_db: 40.0,
        mute: false,
        path_map: PathMapSettings::first(ChannelMap {
            left: 0b1100,
            right: 0b0011,
        }),
        unused: UnusedChannels::Silent,
        align: false,
        click_mask: 0,
        ..OutputDeviceSettings::default()
    };
    controls.set(&settings);
    let next = DeviceControls::new();
    next.adopt_settings_from(&controls);
    let (map, unused, gain) = next.load();
    assert_eq!(map, settings.map(0));
    assert_eq!(unused, UnusedChannels::Silent);
    assert_eq!(gain, 10.0f32.powf(DEVICE_LEVEL_MAX_DB / 20.0));
    next.set(&OutputDeviceSettings {
        mute: true,
        ..settings
    });
    assert_eq!(next.load().2, 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn live_paths_add_up_on_each_channel_and_others_are_ignored() {
    use crate::path::{LiveSlots, PathState, MAX_PATHS};
    let controls = DeviceControls::new();
    let live = LiveSlots::from_states([
        PathState::Active,
        PathState::Inactive,
        PathState::FadingOut,
        PathState::Inactive,
    ]);
    let mut mapper = DeviceMapper::new(3);
    mapper.begin_paths(&controls, RAMP, live, &super::PathTiming::default(), 64);
    let mut frames = [[0.0f32; 2]; MAX_PATHS];
    frames[0] = [0.5, -0.25];
    frames[1] = [9.0, 9.0];
    frames[2] = [0.25, 0.5];
    let out = samples(mapper.map_frames(&frames, 0.0), 3);
    assert_eq!(out, [0.75, 0.25, 0.125 + 0.375]);
    let next = DeviceControls::new();
    next.adopt_settings_from(&controls);
    assert_eq!(next.path_map(2), ChannelMap::default());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn unreached_channels_copy_the_paths_mapped_to_the_device() {
    use crate::path::{LiveSlots, PathState};
    let live = LiveSlots::from_states([
        PathState::Active,
        PathState::Active,
        PathState::Inactive,
        PathState::Inactive,
    ]);
    let mut frames = [[0.0f32; 2]; MAX_PATHS];
    frames[0] = [0.5, -0.25];
    frames[1] = [0.25, 0.75];
    let run = |settings: OutputDeviceSettings| {
        let controls = DeviceControls::new();
        controls.set(&settings);
        let mut mapper = DeviceMapper::new(4);
        mapper.begin_paths(&controls, RAMP, live, &super::PathTiming::default(), 64);
        samples(mapper.map_frames(&frames, 0.0), 4)
    };
    // Path 1 is routed nowhere: Out 3/4 copy path 0 only.
    let mut settings = OutputDeviceSettings::default();
    settings.path_map[1] = PathMapSettings::unrouted();
    assert_eq!(run(settings), [0.5, -0.25, 0.125, 0.125]);
    // Path 1 on Out 3 only: Out 4 copies both (mono of each, summed).
    settings.path_map[1].map = ChannelMap {
        left: 0b0100,
        right: 0,
    };
    assert_eq!(run(settings), [0.5, -0.25, 0.25, 0.125 + 0.5]);
    // No path reaches the device: every channel copies every path.
    settings.path_map[0] = PathMapSettings::unrouted();
    settings.path_map[1] = PathMapSettings::unrouted();
    assert_eq!(run(settings), [0.625; 4]);
    settings.unused = UnusedChannels::Silent;
    assert_eq!(run(settings), [0.0; 4]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn path_entries_save_compactly_and_old_maps_load_as_path_one() {
    let old: OutputDeviceSettings =
        ron::from_str("(level_db:-3.0,map:(left:4,right:8),unused:silent)").unwrap();
    assert_eq!(old.map(0), ChannelMap { left: 4, right: 8 });
    assert_eq!(old.path_map[1], PathMapSettings::default());
    assert_eq!(old.level_db, -3.0);
    // A save that omits align still aligns.
    assert!(old.align);

    let unaligned = OutputDeviceSettings {
        align: false,
        ..OutputDeviceSettings::default()
    };
    let text = ron::to_string(&unaligned).unwrap();
    assert_eq!(
        ron::from_str::<OutputDeviceSettings>(&text).unwrap(),
        unaligned
    );

    let mut settings = OutputDeviceSettings::default();
    settings.path_map[1] = PathMapSettings {
        map: ChannelMap { left: 1, right: 0 },
        level_db: -6.0,
        invert: true,
        trim_ms: 1.5,
        ..PathMapSettings::default()
    };
    let text = ron::to_string(&settings).unwrap();
    assert!(!text.contains(",map:("), "no legacy map: {text}");
    let back: OutputDeviceSettings = ron::from_str(&text).unwrap();
    assert_eq!(back, settings);
    // Trailing default entries are left out.
    let text = ron::to_string(&OutputDeviceSettings::default()).unwrap();
    assert!(text.contains("path_map:[]"), "{text}");

    // Reordered for saving: slot 2 becomes entry 1.
    settings.path_map[2].level_db = -9.0;
    let saved = settings.with_path_order(&[0, 2]);
    assert_eq!(saved.path_map[1].level_db, -9.0);
    assert_eq!(saved.path_map[2], PathMapSettings::default());
    // Out-of-range levels and trims are clamped.
    settings.path_map[1].level_db = 40.0;
    settings.path_map[1].trim_ms = f32::NAN;
    let clean = settings.sanitized();
    assert_eq!(clean.path_map[1].level_db, PATH_LEVEL_MAX_DB);
    assert_eq!(clean.path_map[1].trim_ms, 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn channel_map_routes_and_sets_device_channels() {
    let mut map = ChannelMap::default();
    assert!(map.routes(MixSide::L, 0) && !map.routes(MixSide::L, 1));
    assert!(map.routes(MixSide::R, 1) && !map.routes(MixSide::R, 0));
    assert!(!map.routes(MixSide::L, MAX_OUTPUT_CHANNELS));
    map.set(MixSide::L, 7, true);
    assert_eq!(map.left, 0b1000_0001);
    map.set(MixSide::R, MAX_OUTPUT_CHANNELS, true);
    assert_eq!(map.right, 0b10);
    map.set(MixSide::L, 0, false);
    map.set(MixSide::L, 7, false);
    map.set(MixSide::R, 1, false);
    assert!(map.is_empty());
    assert!(!ChannelMap::default().is_empty());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn device_level_is_clamped_and_nan_is_zero() {
    let level = |level_db| {
        OutputDeviceSettings {
            level_db,
            ..OutputDeviceSettings::default()
        }
        .sanitized()
        .level_db
    };
    assert_eq!(level(20.0), 6.0);
    assert_eq!(level(-100.0), -36.0);
    assert_eq!(level(f32::NAN), 0.0);
    assert_eq!(level(f32::INFINITY), DEVICE_LEVEL_MAX_DB);
    assert_eq!(level(-3.0), -3.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn unmute_returns_to_exact_unity_and_the_default_output() {
    let (mut mapper, controls) = mapped_device(OutputDeviceSettings::default(), 4);
    let _adopted = run(&mut mapper, &controls, 4, 16);
    controls.set(&OutputDeviceSettings {
        mute: true,
        ..OutputDeviceSettings::default()
    });
    let _muted = run(&mut mapper, &controls, 4, 400);
    controls.set(&OutputDeviceSettings::default());
    let _back = run(&mut mapper, &controls, 4, 400);
    assert_eq!(mapper.gain.next(), 1.0);
    mapper.begin_block(&controls, RAMP);
    for (left, right) in PAIRS.into_iter().filter(under_the_ceiling) {
        let mut expected = vec![0.0f32; 4];
        old_write_frame(&mut expected, left, right);
        let got = samples(mapper.map(left, right), 4);
        assert_eq!(bits(&got), bits(&expected), "({left:e}, {right:e})");
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_level_change_ramps_and_settles_exactly_on_the_target() {
    let (mut mapper, controls) = mapped_device(OutputDeviceSettings::default(), 2);
    let _adopted = run(&mut mapper, &controls, 2, 16);
    controls.set(&OutputDeviceSettings {
        level_db: -6.0,
        ..OutputDeviceSettings::default()
    });
    let gain = 10.0f32.powf(-6.0 / 20.0);
    let out = run(&mut mapper, &controls, 2, 400);
    assert!(out[0][0] < 0.5 && out[0][0] > 0.49);
    assert!(largest_step(&out, 0) < 0.25 / 100.0);
    let target = [0.5 * gain, -0.25 * gain];
    let settled = out
        .iter()
        .position(|frame| frame[..] == target)
        .expect("the level settles");
    assert!(settled <= RAMP as usize + 1, "{settled}");
    assert!(out[settled..].iter().all(|frame| frame[..] == target));
    assert_eq!(mapper.gain.next(), gain);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn silent_mono_device_with_an_empty_map_is_silent() {
    let settings = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap { left: 0, right: 0 }),
        unused: UnusedChannels::Silent,
        ..OutputDeviceSettings::default()
    };
    let (mut mapper, controls) = mapped_device(settings, 1);
    let out = run(&mut mapper, &controls, 1, 8);
    assert!(out.iter().all(|frame| frame[0].to_bits() == 0));
    assert_eq!(controls.meters()[0], 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_channel_count_is_published_at_open() {
    let controls = DeviceControls::new();
    assert_eq!(controls.channels(), 0, "unknown until a stream opens");
    DeviceMapper::new(6).publish_channels(&controls);
    assert_eq!(controls.channels(), 6);
    controls.reset();
    assert_eq!(controls.channels(), 0);
}

pub fn map(left: u8, right: u8) -> ChannelMap {
    ChannelMap { left, right }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn presets_fit_the_channel_count() {
    use MapPreset::*;
    assert_eq!(MapPreset::available(1), &[MonoToAll, Clear]);
    assert_eq!(MapPreset::available(2), &[Stereo12, MonoToAll, Swap, Clear]);
    assert_eq!(MapPreset::available(3), &[Stereo12, MonoToAll, Swap, Clear]);
    for channels in [4, 6, 8] {
        assert_eq!(
            MapPreset::available(channels),
            &[Stereo12, Stereo34, BothPairs, MonoToAll, Swap, Clear]
        );
    }
    assert_eq!(Stereo12.label(2), "Stereo");
    assert_eq!(Stereo12.label(4), "Stereo 1/2");
    assert_eq!(BothPairs.label(4), "1/2 + 3/4");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn presets_set_the_shown_channels() {
    let default = ChannelMap::default();
    assert_eq!(default.with_preset(MapPreset::Stereo12, 4), map(0b01, 0b10));
    assert_eq!(
        default.with_preset(MapPreset::Stereo34, 4),
        map(0b0100, 0b1000)
    );
    assert_eq!(
        default.with_preset(MapPreset::BothPairs, 4),
        map(0b0101, 0b1010)
    );
    assert_eq!(
        default.with_preset(MapPreset::MonoToAll, 4),
        map(0b1111, 0b1111)
    );
    assert_eq!(
        default.with_preset(MapPreset::MonoToAll, 8),
        map(0xFF, 0xFF)
    );
    assert_eq!(default.with_preset(MapPreset::Swap, 2), map(0b10, 0b01));
    assert_eq!(default.with_preset(MapPreset::Clear, 2), map(0, 0));
    assert_eq!(
        default.with_preset(MapPreset::MonoToAll, 1),
        map(0b01, 0b11),
        "only channel 1 changes on a 1-channel device"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn presets_keep_channels_the_device_does_not_have() {
    // Out 3/4 set on a 4-channel interface, now seen as stereo.
    let wide = map(0b0101, 0b1010);
    assert_eq!(wide.with_preset(MapPreset::Clear, 2), map(0b0100, 0b1000));
    assert_eq!(wide.with_preset(MapPreset::Swap, 2), map(0b0110, 0b1001));
    // Not offered on 2 channels; it would only clear Out 1/2.
    assert_eq!(
        wide.with_preset(MapPreset::Stereo34, 2),
        map(0b0100, 0b1000)
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_mono_device_is_reached_by_any_map() {
    assert_eq!(map(0b0100, 0).sides_at(1, 0), (true, true));
    assert_eq!(map(0, 0).sides_at(1, 0), (false, false));
    assert_eq!(ChannelMap::default().sides_at(2, 1), (false, true));
    assert!(map(0b0100, 0).reaches_any(1));
    assert!(
        !map(0b0100, 0).reaches_any(2),
        "channel 3 is past the device"
    );
    assert!(map(0b0100, 0).reaches_any(4));
    assert!(!map(0, 0).reaches_any(8));
}

const ONE_PATH: [bool; MAX_PATHS] = [true, false, false, false];

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn playing_channels_count_reached_and_copied_ones() {
    let settings = |map, unused| OutputDeviceSettings {
        path_map: PathMapSettings::first(map),
        unused,
        ..OutputDeviceSettings::default()
    };
    let copy = UnusedChannels::MonoCopy;
    let silent = UnusedChannels::Silent;
    // A channel plays the path when its weight is not zero: reached
    // channels always, unreached ones under MonoCopy only.
    let playing = |settings: OutputDeviceSettings, channels: usize| {
        let maps = settings.path_map.map(|entry| entry.map);
        (0..channels.min(crate::MAX_OUTPUT_CHANNELS))
            .filter(|&channel| {
                (0..MAX_PATHS).any(|path| {
                    super::weights::path_channel_weights(
                        &maps,
                        ONE_PATH,
                        settings.unused,
                        channels,
                        channel,
                        path,
                    ) != [0.0; 3]
                })
            })
            .count()
    };
    assert_eq!(playing(settings(ChannelMap::default(), copy), 2), 2);
    assert_eq!(playing(settings(ChannelMap::default(), copy), 4), 4);
    assert_eq!(playing(settings(ChannelMap::default(), silent), 4), 2);
    assert_eq!(playing(settings(map(0b0100, 0b1000), silent), 4), 2);
    assert_eq!(playing(settings(map(0, 0), silent), 4), 0);
    assert_eq!(playing(settings(map(0, 0), copy), 4), 4);
    assert_eq!(playing(settings(map(0b0100, 0), silent), 1), 1);
    assert_eq!(playing(settings(map(0, 0), silent), 1), 0);
    let muted = OutputDeviceSettings {
        mute: true,
        ..OutputDeviceSettings::default()
    };
    assert_eq!(playing(muted, 2), 2, "mute is not routing");
}

pub fn one_path(left: f32, right: f32) -> [[f32; 2]; MAX_PATHS] {
    let mut frames = [[0.0; 2]; MAX_PATHS];
    frames[0] = [left, right];
    frames
}

pub fn lane_bits(frame: &[f32]) -> Vec<u32> {
    frame.iter().map(|sample| sample.to_bits()).collect()
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_tick_lands_only_on_the_masked_channels() {
    let settings = OutputDeviceSettings {
        unused: UnusedChannels::Silent,
        click_mask: 0b1100,
        ..OutputDeviceSettings::default()
    };
    let frames = one_path(0.4, -0.2);
    let (mut with_tick, _) = mapped_device(settings, 4);
    let (mut without, _) = mapped_device(settings, 4);
    let ticked = samples(with_tick.map_frames(&frames, 0.25), 4);
    let quiet = samples(without.map_frames(&frames, 0.0), 4);
    assert_eq!(lane_bits(&ticked[..2]), lane_bits(&quiet[..2]));
    assert_ne!(ticked[2].to_bits(), quiet[2].to_bits());
    assert_ne!(ticked[3].to_bits(), quiet[3].to_bits());
    assert_eq!(ticked[2], 0.25);
    assert_eq!(ticked[3], 0.25);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_zero_click_sample_does_not_write_a_lane() {
    let (mut mapper, _) = mapped_device(OutputDeviceSettings::default(), 4);
    let frames = one_path(-0.0, -0.0);
    let out = samples(mapper.map_frames(&frames, 0.0), 4);
    // Channels 1 and 2 copy the inputs.  The unmapped pair is the mono
    // copy, which stays a negative zero.  Adding 0.0 would have cleared it.
    assert_eq!(out[0].to_bits(), (-0.0f32).to_bits());
    assert_eq!(out[1].to_bits(), (-0.0f32).to_bits());
    assert_eq!(out[2].to_bits(), (-0.0f32).to_bits());
    assert_eq!(out[3].to_bits(), (-0.0f32).to_bits());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_zero_mask_adds_the_tick_nowhere() {
    let settings = OutputDeviceSettings {
        click_mask: 0,
        ..OutputDeviceSettings::default()
    };
    let frames = one_path(0.4, -0.2);
    let (mut with_tick, _) = mapped_device(settings, 4);
    let (mut without, _) = mapped_device(settings, 4);
    let ticked = samples(with_tick.map_frames(&frames, 0.5), 4);
    let quiet = samples(without.map_frames(&frames, 0.0), 4);
    assert_eq!(lane_bits(&ticked), lane_bits(&quiet));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn device_mute_ramps_the_tick_out() {
    let settings = OutputDeviceSettings {
        unused: UnusedChannels::Silent,
        click_mask: 0b0100,
        ..OutputDeviceSettings::default()
    };
    let (mut mapper, controls) = mapped_device(settings, 4);
    let frames = one_path(0.4, -0.2);
    // Adopt the unmuted device, then point mute at silence.
    let _ = mapper.map_frames(&frames, 0.2);
    controls.set(&OutputDeviceSettings {
        mute: true,
        ..settings
    });
    mapper.begin_block(&controls, RAMP);
    let tick = 0.2;
    let mut lane = Vec::new();
    for _ in 0..(RAMP as usize + 2) {
        lane.push(samples(mapper.map_frames(&frames, tick), 4)[2]);
    }
    assert!(
        lane[0] > 0.0 && lane[0] < tick,
        "not a hard cut: {}",
        lane[0]
    );
    assert!(lane[1] > 0.0 && lane[1] < lane[0], "the ramp keeps moving");
    // 1/288 is not exact in f32, so the ramp lands on 0 one sample past
    // the nominal length.
    let settled = lane
        .iter()
        .position(|sample| *sample == 0.0)
        .expect("mute reaches silence");
    assert!(settled <= RAMP as usize + 1, "{settled}");
    assert!(lane[settled..].iter().all(|sample| *sample == 0.0));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_limiter_does_not_pump_when_the_tick_hits_the_ceiling() {
    let settings = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap {
            left: 0b0001,
            right: 0,
        }),
        unused: UnusedChannels::Silent,
        click_mask: 0b0100,
        ..OutputDeviceSettings::default()
    };
    let (mut mapper, controls) = mapped_device(settings, 4);
    let out = samples(mapper.map_frames(&one_path(0.5, 0.0), 2.0), 4);
    assert_eq!(out[0].to_bits(), 0.5f32.to_bits());
    assert_eq!(out[2].to_bits(), crate::safety_ceiling_linear().to_bits());
    mapper.end_block(&controls);
    // The music limiter did not move (channel 0 is the sample it was given).
    // The click's own limiter did, and that reduction is what gets published.
    assert!(controls.reduction_db() > 0.0, "{}", controls.reduction_db());
    let again = samples(mapper.map_frames(&one_path(0.5, 0.0), 0.0), 4);
    assert_eq!(again[0].to_bits(), 0.5f32.to_bits());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_click_sharing_a_channel_is_limited_and_other_channels_are_not() {
    let settings = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap {
            left: 0b0011,
            right: 0,
        }),
        unused: UnusedChannels::Silent,
        click_mask: 0b0001,
        ..OutputDeviceSettings::default()
    };
    let (mut mapper, controls) = mapped_device(settings, 2);
    let frames = one_path(0.5, 0.0);
    let hot = samples(mapper.map_frames(&frames, 0.8), 2);
    let ceiling = crate::safety_ceiling_linear();
    assert_eq!(hot[0].to_bits(), ceiling.to_bits());
    assert_eq!(hot[1].to_bits(), 0.5f32.to_bits());
    // 0.05 sits under the ceiling on top of the 0.5.  A hard clip would
    // leave that sum alone.  The limiter still holds the gain from the
    // sample before, so this one is quieter, and channel 2 is not.
    let released = samples(mapper.map_frames(&frames, 0.05), 2);
    assert!(
        released[0] < 0.5,
        "the shared lane is gained down, not flat-topped: {}",
        released[0]
    );
    assert_eq!(released[1].to_bits(), 0.5f32.to_bits());
    mapper.end_block(&controls);
    assert!(controls.reduction_db() > 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_click_limiter_releases_smoothly_after_the_click_ends() {
    use crate::metronome::Metronome;
    let settings = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap {
            left: 0b0001,
            right: 0,
        }),
        unused: UnusedChannels::Silent,
        click_mask: 0b0001,
        ..OutputDeviceSettings::default()
    };
    let (mut mapper, _) = mapped_device(settings, 2);
    // Hot music under the ceiling, and a 0 dB accent on the same lane.
    let music = 0.8;
    let frames = one_path(music, 0.0);
    let mut metronome = Metronome::new();
    metronome.latch(true, 120.0, crate::ClickRhythm::FourFour, 48_000);
    let mut gains = Vec::new();
    let mut end = None;
    // The next beat is 24 000 samples away.
    for index in 0..20_000 {
        let tick = metronome.next();
        if tick == 0.0 && index > 0 && end.is_none() {
            end = Some(index);
        }
        let out = mapper.map_frames(&frames, tick).sample(0);
        gains.push(out / (music + tick));
    }
    let end = end.expect("the click dies away");
    assert!(
        gains[end - 1] < 0.99,
        "the click left a reduction behind: {}",
        gains[end - 1]
    );
    let step = (gains[end] - gains[end - 1]).abs();
    assert!(
        step < 1.0e-3,
        "the lane gain steps by {step} at the click's end"
    );
    let largest = gains[end..]
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0f32, f32::max);
    assert!(largest < 1.0e-3, "the release is a ramp: {largest}");
    assert_eq!(gains[19_999], 1.0, "and it gets back to unity");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_click_mask_change_while_limiting_does_not_step_a_lane() {
    let mut settings = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap {
            left: 0b0011,
            right: 0,
        }),
        unused: UnusedChannels::Silent,
        click_mask: 0b0001,
        ..OutputDeviceSettings::default()
    };
    let (mut mapper, controls) = mapped_device(settings, 2);
    let music = 0.8;
    let frames = one_path(music, 0.0);
    // A hot tick on channel 1 leaves a reduction there.
    mapper.map_frames(&frames, 0.8);
    let before = samples(mapper.map_frames(&frames, 0.0), 2);
    assert!(
        before[0] < music,
        "the tick left a reduction: {}",
        before[0]
    );
    assert_eq!(before[1].to_bits(), music.to_bits());

    // The click moves to channel 2 mid-release.
    settings.click_mask = 0b0010;
    controls.set(&settings);
    mapper.begin_block(&controls, RAMP);
    let after = samples(mapper.map_frames(&frames, 0.0), 2);
    // The lane it left keeps releasing instead of jumping back to unity.
    assert!(
        after[0] < music && (after[0] - before[0]).abs() < 1.0e-2,
        "the old lane steps from {} to {}",
        before[0],
        after[0]
    );
    // The limiter gets back to unity on both lanes, then leaves the old
    // lane alone.
    for _ in 0..48_000 {
        mapper.map_frames(&frames, 0.0);
    }
    mapper.begin_block(&controls, RAMP);
    let released = samples(mapper.map_frames(&frames, 0.0), 2);
    assert_eq!(bits(&released), bits(&[music, music]));
    // A tick on the new mask only touches channel 2.
    let ticked = samples(mapper.map_frames(&frames, 0.1), 2);
    assert_eq!(ticked[0].to_bits(), music.to_bits());
    assert!(ticked[1] < music + 0.1 && ticked[1] > music);
}

/// A 4-channel device with the tick alone on channel 3 (bit 2).
pub fn tick_device() -> OutputDeviceSettings {
    OutputDeviceSettings {
        unused: UnusedChannels::Silent,
        click_mask: 0b0100,
        ..OutputDeviceSettings::default()
    }
}

/// Path 0 with `latency` frames of chain latency, at 48 kHz.
pub fn latency_timing(latency: u32) -> PathTiming {
    let mut timing = PathTiming::default();
    timing.latency[0] = latency;
    timing
}

/// Maps `frames` silent frames of every path, with a 0.25 tick on each
/// frame in `ticks`, and returns the tick lane (channel 3).
pub fn tick_lane(mapper: &mut DeviceMapper, ticks: &[usize], frames: usize) -> Vec<f32> {
    use crate::delay::DelayLine;
    let mut lines: PathLines = std::array::from_fn(|_| DelayLine::new(256));
    let mut lane = Vec::new();
    for index in 0..frames {
        for line in &mut lines {
            line.push([0.0, 0.0]);
        }
        let tick = if ticks.contains(&index) { 0.25 } else { 0.0 };
        lane.push(mapper.map_paths(&lines, tick).sample(2));
    }
    lane
}

pub fn ticked(lane: &[f32]) -> Vec<usize> {
    (0..lane.len()).filter(|&i| lane[i] != 0.0).collect()
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_silent_click_line_is_skipped_and_still_aligns_the_next_tick() {
    use crate::delay::DelayLine;
    use crate::path::LiveSlots;
    let controls = DeviceControls::new();
    controls.set(&tick_device());
    let mut mapper = DeviceMapper::new(4);
    // Path 0 is 48 frames late, so a dry path (and the tick) waits 48.
    mapper.begin_paths(&controls, RAMP, LiveSlots::main(), &latency_timing(48), 64);
    let mut lines: PathLines = std::array::from_fn(|_| DelayLine::new(256));
    let mut lane = Vec::new();
    // Two ticks far apart: the line goes quiet (and is skipped) between them.
    for index in 0..400 {
        lines[0].push([0.0, 0.0]);
        let tick = if index == 0 || index == 300 {
            0.25
        } else {
            0.0
        };
        lane.push(mapper.map_paths(&lines, tick).sample(2));
        if index == 100 {
            assert!(
                mapper.click_line_silent(),
                "the line is quiet once the tick has played"
            );
        }
    }
    assert_eq!(ticked(&lane), [48, 348]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_click_line_is_silent_after_its_delay_drops_and_settles() {
    use crate::delay::DelayLine;
    use crate::path::LiveSlots;
    let controls = DeviceControls::new();
    controls.set(&tick_device());
    let mut mapper = DeviceMapper::new(4);
    mapper.begin_paths(&controls, RAMP, LiveSlots::main(), &latency_timing(200), 64);
    let mut lines: PathLines = std::array::from_fn(|_| DelayLine::new(256));
    let mut run = |mapper: &mut DeviceMapper, frames: usize, every: Option<usize>| {
        for index in 0..frames {
            lines[0].push([0.0, 0.0]);
            let tick = match every {
                Some(every) if index % every == 0 => 0.25,
                _ => 0.0,
            };
            mapper.map_paths(&lines, tick);
        }
    };
    run(&mut mapper, 300, Some(100));
    // The delay drops from 200 to 10 frames while ticks keep the line busy,
    // so the 15 ms fade runs to its end instead of being snapped.
    mapper.begin_paths(&controls, RAMP, LiveSlots::main(), &latency_timing(10), 64);
    run(&mut mapper, 1_001, Some(100));
    // 50 frames after the last tick: past the 10 frames still read, short
    // of the 200 the tap left.
    run(&mut mapper, 50, None);
    assert!(
        mapper.click_line_silent(),
        "the settled tap still counts the delay it faded away from"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_block_without_mapping_drops_the_queued_ticks() {
    use crate::path::LiveSlots;
    let controls = DeviceControls::new();
    controls.set(&tick_device());
    let mut mapper = DeviceMapper::new(4);
    let timing = latency_timing(48);
    mapper.begin_paths(&controls, RAMP, LiveSlots::main(), &timing, 64);
    // The tick goes in, but the device stops being mapped before it is due.
    let before = tick_lane(&mut mapper, &[0], 16);
    assert!(before.iter().all(|sample| *sample == 0.0));
    mapper.begin_paths(&controls, RAMP, LiveSlots::main(), &timing, 64);
    mapper.begin_paths(&controls, RAMP, LiveSlots::main(), &timing, 64);
    let lane = tick_lane(&mut mapper, &[], 128);
    assert!(
        lane.iter().all(|sample| *sample == 0.0),
        "a stale tick played: {lane:?}"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_zero_frame_block_keeps_a_queued_tick() {
    use crate::path::LiveSlots;
    let controls = DeviceControls::new();
    controls.set(&tick_device());
    let mut mapper = DeviceMapper::new(4);
    let timing = latency_timing(48);
    mapper.begin_paths(&controls, RAMP, LiveSlots::main(), &timing, 64);
    let before = tick_lane(&mut mapper, &[0], 16);
    assert!(before.iter().all(|sample| *sample == 0.0));
    // A block of no frames maps nothing, and is no gap.
    mapper.begin_paths(&controls, RAMP, LiveSlots::main(), &timing, 0);
    mapper.begin_paths(&controls, RAMP, LiveSlots::main(), &timing, 64);
    let lane = tick_lane(&mut mapper, &[], 128);
    assert_eq!(ticked(&lane), [32], "the tick plays on time: {lane:?}");
    assert_eq!(lane[32], 0.25);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_delay_change_while_silent_plays_the_next_tick_once() {
    use crate::path::LiveSlots;
    let controls = DeviceControls::new();
    controls.set(&tick_device());
    let mut mapper = DeviceMapper::new(4);
    mapper.begin_paths(&controls, RAMP, LiveSlots::main(), &latency_timing(0), 64);
    let quiet = tick_lane(&mut mapper, &[], 64);
    assert!(quiet.iter().all(|sample| *sample == 0.0));
    // A plugin on path 0 now reports 48 frames: the tick waits 48 from
    // here.  Nothing is queued, so the first tick must not be read
    // mid-crossfade at both delays.
    mapper.begin_paths(&controls, RAMP, LiveSlots::main(), &latency_timing(48), 64);
    let lane = tick_lane(&mut mapper, &[0], 128);
    assert_eq!(ticked(&lane), [48], "one tick, at the new delay: {lane:?}");
    assert_eq!(lane[48], 0.25);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_tick_waits_the_device_alignment_delay() {
    use crate::path::LiveSlots;
    // Path 0 is 48 frames late (1 ms at 48 kHz).  With align on, a path
    // with no latency would wait 48 frames on this device, so the tick
    // waits with it and lands with that path's music.
    let run = |latency: u32| {
        let controls = DeviceControls::new();
        controls.set(&tick_device());
        let mut mapper = DeviceMapper::new(4);
        mapper.begin_paths(
            &controls,
            RAMP,
            LiveSlots::main(),
            &latency_timing(latency),
            64,
        );
        tick_lane(&mut mapper, &[0], 128)
    };
    let aligned = run(48);
    assert_eq!(ticked(&aligned), [48], "{aligned:?}");
    assert_eq!(aligned[48], 0.25);
    let unaligned = run(0);
    assert_eq!(unaligned[0], 0.25, "no delay plays the tick at once");
    assert!(unaligned[1..].iter().all(|sample| *sample == 0.0));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_trim_on_one_path_does_not_move_the_tick() {
    use crate::path::{LiveSlots, PathState};
    let live = LiveSlots::from_states([
        PathState::Active,
        PathState::Active,
        PathState::Inactive,
        PathState::Inactive,
    ]);
    // Path 0 is 48 frames late; path 1 has none and a 1 ms (48 frame)
    // trim, so it waits 96.  A dry path would wait 48: so does the tick.
    let mut settings = tick_device();
    settings.path_map[1].trim_ms = 1.0;
    let controls = DeviceControls::new();
    controls.set(&settings);
    let mut mapper = DeviceMapper::new(4);
    mapper.begin_paths(&controls, RAMP, live, &latency_timing(48), 64);
    let report = controls.alignment().expect("aligned");
    assert_eq!(report.delays[1], Some(96));
    let lane = tick_lane(&mut mapper, &[0], 160);
    assert_eq!(ticked(&lane), [48], "{lane:?}");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn with_align_off_a_trim_alone_does_not_delay_the_tick() {
    use crate::path::LiveSlots;
    let run = |trim_ms: f32| {
        let mut settings = OutputDeviceSettings {
            align: false,
            ..tick_device()
        };
        settings.path_map[0].trim_ms = trim_ms;
        let controls = DeviceControls::new();
        controls.set(&settings);
        let mut mapper = DeviceMapper::new(4);
        mapper.begin_paths(&controls, RAMP, LiveSlots::main(), &latency_timing(48), 64);
        ticked(&tick_lane(&mut mapper, &[0], 128))
    };
    // The latency is not aligned and the trim is path 0's own.
    assert_eq!(run(1.0), [0]);
    // A negative trim makes every other path wait instead, so a dry one
    // would wait too: the device's own alignment, not the trim.
    assert_eq!(run(-1.0), [48]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn mono_copy_still_fills_a_channel_the_tick_lands_on() {
    let frames = one_path(0.4, -0.2);
    let tick = 0.25;
    let mono = OutputDeviceSettings {
        unused: UnusedChannels::MonoCopy,
        click_mask: 0b0100,
        ..OutputDeviceSettings::default()
    };
    let silent = OutputDeviceSettings {
        unused: UnusedChannels::Silent,
        ..mono
    };
    let (mut copy, _) = mapped_device(mono, 4);
    let (mut alone, _) = mapped_device(silent, 4);
    let copied = samples(copy.map_frames(&frames, tick), 4);
    let ticked = samples(alone.map_frames(&frames, tick), 4);
    assert_eq!(copied[2], 0.1 + tick);
    assert_eq!(ticked[2], tick);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn adopt_settings_from_copies_the_click_mask() {
    let controls = DeviceControls::new();
    controls.set(&OutputDeviceSettings {
        click_mask: 0b1100,
        ..OutputDeviceSettings::default()
    });
    let next = DeviceControls::new();
    next.adopt_settings_from(&controls);
    assert_eq!(next.click_mask(), 0b1100);
}

pub fn record_samples(frame: &DeviceFrame, channels: usize) -> Vec<f32> {
    (0..channels)
        .map(|channel| frame.record_sample(channel))
        .collect()
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_click_free_lanes_leave_out_the_tick_and_keep_the_level() {
    let settings = OutputDeviceSettings {
        unused: UnusedChannels::Silent,
        click_mask: 0b0101,
        level_db: -6.0,
        ..OutputDeviceSettings::default()
    };
    let frames = one_path(0.4, -0.2);
    let (mut ticked, _) = mapped_device(settings, 4);
    let (mut quiet, _) = mapped_device(settings, 4);
    let frame = ticked.map_frames(&frames, 0.25);
    let wet = samples(frame, 4);
    let record = record_samples(frame, 4);
    let plain = samples(quiet.map_frames(&frames, 0.0), 4);
    // The played frame has the tick on the mask; the click-free one is the
    // levelled music without it, bit for bit.
    assert_ne!(wet[0].to_bits(), plain[0].to_bits());
    assert_eq!(wet[2], 0.25);
    assert_eq!(lane_bits(&record), lane_bits(&plain));
    assert_eq!(record[2], 0.0);
    assert!(
        record[0] > 0.0 && record[0] < 0.4,
        "the level applies: {}",
        record[0]
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn device_mute_reaches_the_click_free_lanes() {
    let settings = OutputDeviceSettings {
        unused: UnusedChannels::Silent,
        click_mask: 0b0001,
        ..OutputDeviceSettings::default()
    };
    let (mut mapper, controls) = mapped_device(settings, 2);
    let frames = one_path(0.4, -0.2);
    let _ = mapper.map_frames(&frames, 0.2);
    controls.set(&OutputDeviceSettings {
        mute: true,
        ..settings
    });
    mapper.begin_block(&controls, RAMP);
    let mut first = None;
    let mut last = Vec::new();
    for _ in 0..(RAMP as usize + 2) {
        last = record_samples(mapper.map_frames(&frames, 0.2), 2);
        first.get_or_insert(last[0]);
    }
    let first = first.expect("mapped");
    assert!(first > 0.0 && first < 0.4, "the mute ramps: {first}");
    assert_eq!(last, vec![0.0, 0.0]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn without_a_tick_the_click_free_lanes_equal_the_played_ones() {
    for channels in [1, 2, 4, 10] {
        let (mut mapper, _) = mapped_device(OutputDeviceSettings::default(), channels);
        for (left, right) in PAIRS.into_iter().filter(under_the_ceiling) {
            let frame = mapper.map(left, right);
            assert_eq!(
                bits(&record_samples(frame, channels)),
                bits(&samples(frame, channels)),
                "{channels} ch, ({left:e}, {right:e})"
            );
            assert_eq!(lane_bits(frame.record_lanes()), lane_bits(frame.lanes()));
        }
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn ducked_scales_the_click_free_lanes_without_the_calibration_click() {
    let frame = DeviceFrame::from_both_lanes(&[0.5, -0.0, 0.25], &[0.4, -0.0, 0.2], 3);
    let ducked = frame.ducked(0.5, 0.1, 0b001);
    assert_eq!(samples(&ducked, 3), vec![0.25 + 0.1, -0.0, 0.125]);
    assert_eq!(record_samples(&ducked, 3), vec![0.2, -0.0, 0.1]);
    // A click alone leaves the click-free lanes as they were.
    let clicked = frame.ducked(1.0, 0.1, 0b001);
    assert_eq!(
        lane_bits(clicked.record_lanes()),
        lane_bits(frame.record_lanes())
    );
    // Unity copies both halves bit for bit, signed zeros included.
    let unity = frame.ducked(1.0, 0.0, 0b001);
    assert_eq!(lane_bits(unity.lanes()), lane_bits(frame.lanes()));
    assert_eq!(
        lane_bits(unity.record_lanes()),
        lane_bits(frame.record_lanes())
    );
    assert_eq!(unity.record_sample(1).to_bits(), (-0.0f32).to_bits());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn from_lanes_uses_the_played_lanes_for_both() {
    let frame = DeviceFrame::from_lanes(&[0.5, -0.25], 2);
    assert_eq!(lane_bits(frame.record_lanes()), lane_bits(frame.lanes()));
    assert_eq!(frame.record_sample(2), 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_old_per_output_match_trim_loads_and_is_ignored() {
    let settings: OutputDeviceSettings =
        ron::from_str("(path_map:[(level_db:-2.0,invert:true,trim_ms:0.5,match_db:4.5)])")
            .expect("a save with the removed per-output match still loads");
    assert_eq!(settings.path_map[0].level_db, -2.0);
    assert!(settings.path_map[0].invert);
    assert_eq!(settings.path_map[0].trim_ms, 0.5);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_non_default_loudness_setting_survives_a_save() {
    let mut settings = OutputDeviceSettings::default();
    settings.loudness.target_lufs = -20.0;
    settings.loudness.trim_db = 3.5;
    let text = ron::to_string(&settings).expect("saved");
    let back: OutputDeviceSettings = ron::from_str(&text).expect("loaded");
    assert_eq!(back.loudness, settings.loudness);

    // The default is left out, so the save's bytes do not change.
    let text = ron::to_string(&OutputDeviceSettings::default()).expect("saved");
    assert!(!text.contains("loudness"), "{text}");

    // An unknown field is ignored and the target still loads.
    let old = r#"(level_db:0.0,loudness:(auto:true,target_lufs:-20.0))"#;
    let old: OutputDeviceSettings = ron::from_str(old).expect("old save");
    assert_eq!(old.loudness.target_lufs, -20.0);
    assert_eq!(old.loudness.trim_db, 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn loudness_settings_are_sanitized_and_copied() {
    let controls = DeviceControls::new();
    assert_eq!(
        controls.loudness_settings().target_lufs,
        crate::LOUDNESS_TARGET_DEFAULT_LUFS
    );
    assert_eq!(controls.loudness_settings().trim_db, 0.0);

    let mut settings = OutputDeviceSettings::default();
    settings.loudness.target_lufs = 40.0;
    settings.loudness.trim_db = 3.0;
    let controls = DeviceControls::new();
    controls.set(&settings);
    assert_eq!(
        controls.loudness_settings().target_lufs,
        crate::LOUDNESS_TARGET_MAX_LUFS
    );
    assert_eq!(controls.loudness_settings().trim_db, 3.0);

    let next = DeviceControls::new();
    next.adopt_settings_from(&controls);
    assert_eq!(
        next.loudness_settings().target_lufs,
        crate::LOUDNESS_TARGET_MAX_LUFS
    );
    assert_eq!(next.loudness_settings().trim_db, 3.0);

    settings.loudness.target_lufs = f32::NAN;
    settings.loudness.trim_db = f32::NAN;
    controls.set(&settings);
    assert_eq!(
        controls.loudness_settings().target_lufs,
        crate::LOUDNESS_TARGET_DEFAULT_LUFS
    );
    assert_eq!(controls.loudness_settings().trim_db, 0.0);
    settings.loudness.trim_db = 100.0;
    controls.set(&settings);
    assert_eq!(
        controls.loudness_settings().trim_db,
        crate::LOUDNESS_TRIM_MAX_DB
    );
}

pub fn learn_signal(level_db: f32, seconds: f32, amplitude: impl Fn(f64) -> f32) -> (f32, u32) {
    let settings = OutputDeviceSettings {
        level_db,
        ..OutputDeviceSettings::default()
    };
    let controls = DeviceControls::new();
    controls.set(&settings);
    controls.start_learn();
    let mut mapper = DeviceMapper::new(2);
    let mut phase = 0.0f64;
    let step = 2.0 * std::f64::consts::PI * 1000.0 / 48_000.0;
    let blocks = (seconds * 48_000.0 / 4_800.0).round() as usize;
    for block in 0..blocks {
        mapper.begin_paths(
            &controls,
            RAMP,
            crate::path::LiveSlots::main(),
            &PathTiming::default(),
            4_800,
        );
        for frame in 0..4_800 {
            let t = (block * 4_800 + frame) as f64 / 48_000.0;
            mapper.map(phase.sin() as f32 * amplitude(t), 0.0);
            phase += step;
            if phase > std::f64::consts::TAU {
                phase -= std::f64::consts::TAU;
            }
        }
        mapper.end_block(&controls);
    }
    controls.learn_reading().expect("still learning")
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_learn_reads_the_tone_and_counts_gated_blocks() {
    let (integrated, blocks) = learn_signal(0.0, 8.0, |_| 0.1);
    assert!(
        (integrated + 23.0).abs() < 0.3,
        "learned {integrated:.1} LUFS"
    );
    assert!(blocks >= 27);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_learn_does_not_depend_on_the_device_fader() {
    let unity = learn_signal(0.0, 8.0, |_| 0.1).0;
    let fader_down = learn_signal(-6.0, 8.0, |_| 0.1).0;
    assert!(
        (unity - fader_down).abs() < 0.1,
        "learn read {unity:.2} at 0 dB and {fader_down:.2} at -6 dB"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_learn_ignores_a_pause_inside_its_window() {
    let (integrated, _) = learn_signal(
        0.0,
        11.0,
        |t| {
            if !(4.0..7.0).contains(&t) {
                0.1
            } else {
                0.0
            }
        },
    );
    assert!(
        (integrated + 23.0).abs() < 0.3,
        "a paused learn read {integrated:.1} LUFS"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_new_device_in_a_slot_drops_an_in_progress_learn() {
    let settings = OutputDeviceSettings::default();
    let controls = DeviceControls::new();
    controls.set(&settings);
    controls.start_learn();
    let mut mapper = DeviceMapper::new(2);
    let mut phase = 0.0f64;
    let step = 2.0 * std::f64::consts::PI * 1000.0 / 48_000.0;
    for _ in 0..40 {
        mapper.begin_paths(
            &controls,
            RAMP,
            crate::path::LiveSlots::main(),
            &PathTiming::default(),
            4_800,
        );
        for _ in 0..4_800 {
            mapper.map(phase.sin() as f32 * 0.1, 0.0);
            phase += step;
            if phase > std::f64::consts::TAU {
                phase -= std::f64::consts::TAU;
            }
        }
        mapper.end_block(&controls);
    }
    assert!(controls.learn_reading().is_some());

    controls.note_new_device();
    mapper.begin_paths(
        &controls,
        RAMP,
        crate::path::LiveSlots::main(),
        &PathTiming::default(),
        4_800,
    );
    mapper.end_block(&controls);
    assert!(controls.learn_reading().is_none());
    assert!(!controls.learn_active());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_learned_trim_reaches_the_samples_through_the_ramp() {
    let mut settings = OutputDeviceSettings::default();
    settings.loudness.trim_db = 6.0;
    let controls = DeviceControls::new();
    controls.set(&settings);
    let mut mapper = DeviceMapper::new(2);
    mapper.begin_paths(
        &controls,
        RAMP,
        crate::path::LiveSlots::main(),
        &PathTiming::default(),
        4_800,
    );
    let loud = samples(mapper.map(0.2, 0.0), 2)[0];
    assert!(loud > 0.39, "learned +6 dB should be louder: {loud}");

    // Clear: the learned trim ramps back to unity instead of stepping.
    settings.loudness.trim_db = 0.0;
    controls.set(&settings);
    mapper.begin_paths(
        &controls,
        RAMP,
        crate::path::LiveSlots::main(),
        &PathTiming::default(),
        4_800,
    );
    let mut last = loud;
    let mut largest = 0.0f32;
    let mut final_sample = loud;
    for _ in 0..10_000 {
        let sample = samples(mapper.map(0.2, 0.0), 2)[0];
        largest = largest.max((sample - last).abs());
        last = sample;
        final_sample = sample;
    }
    assert!(largest < 0.01, "the trim stepped by {largest}");
    assert!(
        (final_sample - 0.2).abs() < 1.0e-3,
        "clear did not settle at unity: {final_sample}"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_loudness_reset_clears_the_published_reading() {
    let settings = OutputDeviceSettings::default();
    let controls = DeviceControls::new();
    controls.set(&settings);
    let mut mapper = DeviceMapper::new(1);
    let mut phase = 0.0f64;
    let step = 2.0 * std::f64::consts::PI * 1000.0 / 48_000.0;
    for _ in 0..30 {
        mapper.begin_block(&controls, RAMP);
        for _ in 0..4_800 {
            mapper.map(phase.sin() as f32 * 0.2, 0.0);
            phase += step;
            if phase > std::f64::consts::TAU {
                phase -= std::f64::consts::TAU;
            }
        }
        mapper.end_block(&controls);
    }
    assert!(controls.loudness().has_reading());

    controls.request_loudness_reset();
    mapper.begin_block(&controls, RAMP);
    mapper.end_block(&controls);
    assert!(!controls.loudness().has_reading());
}

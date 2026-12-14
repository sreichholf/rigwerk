use std::sync::atomic::Ordering;

use super::super::eq::{EqSettings, EqSlot};
use super::super::nam::NamStack;
use super::super::output::{block_chunks, write_frame};
use super::super::output_map::{
    old_write_frame, ChannelMap, DeviceFrame, OutputDeviceSettings, PathMapSettings, UnusedChannels,
};
use super::super::record::{push_device_frame, RecordPhase, RecordSource, TakeStart};
use super::super::rt_guard::RtGuard;
use super::super::shared::Shared;
use super::super::types::BufferMode;
use super::path::PathProcessor;
use super::{route_frame, OutputMixer, Ramp, CONTROL_RAMP_SECONDS};

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn default_routes_keep_channels_apart() {
    let routes = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]];
    assert_eq!(route_frame(0.5, -0.25, &routes), [0.5, -0.25, 0.0, 0.0]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_tap_can_receive_both_inputs() {
    let routes = [[0.0, 1.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]];
    assert_eq!(route_frame(0.5, 0.25, &routes), [0.0, 0.75, 0.0, 0.0]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn partial_routes_scale_each_input() {
    let routes = [[0.5, 0.0, 0.0, 0.0], [0.0, 0.5, 0.0, 0.0]];
    assert_eq!(route_frame(0.5, -0.25, &routes), [0.25, -0.125, 0.0, 0.0]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn muted_matrix_is_silent() {
    let routes = [[0.0; 4]; 2];
    assert_eq!(route_frame(0.5, 0.5, &routes), [0.0; 4]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn ramp_lands_on_its_target_and_holds() {
    let mut ramp = Ramp::new(0.0);
    ramp.set_target(1.0, 4.0);
    let values: Vec<f32> = (0..6).map(|_| ramp.next()).collect();
    assert_eq!(values, vec![0.25, 0.5, 0.75, 1.0, 1.0, 1.0]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn ramp_keeps_its_slope_when_the_target_is_repeated() {
    let mut ramp = Ramp::new(0.0);
    ramp.set_target(1.0, 4.0);
    assert_eq!(ramp.next(), 0.25);
    // A block boundary that repeats the same target must not restart the
    // move from wherever the ramp currently sits.
    ramp.set_target(1.0, 4.0);
    assert_eq!(ramp.next(), 0.5);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn ramp_retargets_from_where_it_is() {
    let mut ramp = Ramp::new(0.0);
    ramp.set_target(1.0, 4.0);
    assert_eq!(ramp.next(), 0.25);
    ramp.set_target(0.0, 2.0);
    assert_eq!(ramp.next(), 0.125);
    assert_eq!(ramp.next(), 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn snap_adopts_a_value_without_moving() {
    let mut ramp = Ramp::new(1.0);
    ramp.snap(0.25);
    assert_eq!(ramp.next(), 0.25);
    assert_eq!(ramp.next(), 0.25);
}

/// A 1:1 bridge with drift off, a deep bridge buffer and the EQs bypassed, so a
/// rendered frame is the mix itself and not the resampler or a filter.
pub fn steady_mixer(signal: (f32, f32)) -> (OutputMixer, Shared) {
    let shared = Shared::new(48_000);
    shared.set_source_rate(48_000);
    shared.set_bridge_buffer(BufferMode::Fixed, 100.0);
    shared.set_mix(false, false, [true, true], [true, true], false);
    let bypassed = EqSettings {
        enabled: false,
        ..EqSettings::default()
    };
    shared.set_eq(EqSlot::Pre, bypassed);
    shared.set_eq(EqSlot::Post, bypassed);
    for _ in 0..5_000 {
        shared.push_frame(signal.0, signal.1);
    }
    (OutputMixer::new(48_000, 2), shared)
}

pub fn render(mixer: &mut OutputMixer, shared: &Shared, frames: usize) -> Vec<[f32; 4]> {
    // Sized here: the callback must not allocate.
    mixer.prepare(frames);
    let mut out = vec![[0.0f32; 4]; frames];
    mixer.render_taps(shared, frames, |index, frame| out[index] = frame);
    out
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn zero_latency_effect_bypass_services_clap_requests_and_smooths_the_audio() {
    use crate::clap::tests::{fake, fake_plugin_with_params_for_test};
    use crate::path::PathControls;

    const FRAMES: usize = 64;
    const DRY: [f32; 2] = [0.25, -0.5];
    const WET: [f32; 2] = [1.0, 2.0];
    let _main = crate::claim_main_thread();
    for chain_bypass in [false, true] {
        let plugin = fake_plugin_with_params_for_test();
        let handle = plugin.handle().clone();
        fake::record_audio(false);

        let controls = PathControls::new(48_000);
        controls.edit_chain(|chain| chain.insert_clap_for_test(plugin));
        let mut path = PathProcessor::new(48_000, 0);
        path.prepare(FRAMES);
        let mut run_block = || -> [[f32; 2]; FRAMES] {
            path.begin_block(&controls, 48_000, 1.0, false, false);
            path.block.fill([DRY[0], DRY[1], 0.0, 0.0]);
            let guard = RtGuard::enter();
            path.run_effects(&controls, FRAMES);
            let counts = (guard.allocations(), guard.frees());
            drop(guard);
            assert_eq!(counts, (0, 0));
            std::array::from_fn(|index| [path.block[index][0], path.block[index][1]])
        };
        let set_bypass = |bypass| {
            if chain_bypass {
                controls.set_chain_bypass(bypass);
            } else {
                controls.set_plugin_bypass(0, bypass);
            }
        };

        assert_eq!(run_block(), [WET; FRAMES]);
        assert_eq!(controls.latency_samples(), 0);
        set_bypass(true);
        assert_eq!(run_block()[0], WET, "bypass steps from the wet signal");
        assert_eq!(run_block()[FRAMES - 1], DRY, "the bypass fade settles");

        let before = fake::process_calls();
        fake::request_process();
        assert_eq!(run_block(), [DRY; FRAMES]);
        assert_eq!(fake::process_calls(), before + 1);
        fake::request_flush();
        assert_eq!(run_block(), [DRY; FRAMES]);
        assert_eq!(fake::process_calls(), before + 1);
        assert_eq!(handle.with_clap(|clap| clap.flush_requested()), Some(false));

        set_bypass(false);
        assert_eq!(run_block()[0], DRY, "unbypass steps from the dry signal");
        assert_eq!(run_block()[FRAMES - 1], WET, "the wet fade settles");
    }
}

/// The prepared size is the path scratch's length, so a block at that size
/// must not touch it: the audio thread would allocate otherwise.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_block_at_the_prepared_size_does_not_grow_the_scratch() {
    let mut path = PathProcessor::new(48_000, 0);
    path.prepare(512);
    assert_eq!(path.block.len(), 512);
    let scratch = path.block.as_ptr();
    path.reserve_block(512);
    assert_eq!(path.block.len(), 512);
    assert_eq!(
        path.block.as_ptr(),
        scratch,
        "the prepared block reallocated"
    );
}

/// Release grows the scratch and still renders.  Debug asserts, so this
/// runs in every profile.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_block_larger_than_prepared_grows_the_scratch() {
    let mut path = PathProcessor::new(48_000, 0);
    path.prepare(64);
    path.reserve_block(128);
    assert_eq!(path.block.len(), 128);
}

/// The prepared size is an invariant, not a hope: the debug build stops a
/// host block larger than prepared, which would allocate in the callback.
#[cfg(debug_assertions)]
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
#[should_panic(expected = "does not fit the 64 prepared")]
pub fn a_block_larger_than_prepared_is_a_host_bug() {
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    mixer.prepare(64);
    mixer.render_taps(&shared, 128, |_, _| {});
}

/// A host block split into prepared-size pieces publishes the whole block:
/// the bridge buffer floor follows the host's step, not one piece, or Auto
/// and Minimum would size the ring for 8192 frames.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_chunked_host_block_publishes_the_whole_block() {
    let shared = Shared::new(48_000);
    shared.set_source_rate(48_000);
    let mut mixer = OutputMixer::new(48_000, 2);
    mixer.prepare(8_192);
    // The first block only seeds the mixer; the second one is published.
    for _ in 0..2 {
        mixer.note_host_block(&shared, 16_000);
        for (_, count) in block_chunks(16_000, 8_192) {
            mixer.render_chunk(&shared, count, |_, _| {});
        }
    }
    assert_eq!(shared.output_block.load(Ordering::Relaxed), 16_000);
    // An unsplit block publishes its own size.
    mixer.render(&shared, 128, |_, _| {});
    assert_eq!(shared.output_block.load(Ordering::Relaxed), 128);
}

/// The first host block only seeds the mixer: a start-up buffer is often
/// several times the steady step, and sizing the bridge buffer from it would
/// keep latency high.  The second block is published.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_first_host_block_publishes_nothing() {
    let shared = Shared::new(48_000);
    let mut mixer = OutputMixer::new(48_000, 2);

    mixer.note_host_block(&shared, 16_000);
    assert_eq!(
        shared.output_block.load(Ordering::Relaxed),
        0,
        "the start-up block sized the bridge buffer"
    );
    mixer.note_host_block(&shared, 128);
    assert_eq!(shared.output_block.load(Ordering::Relaxed), 128);
}

pub fn store_gain(shared: &Shared, gain: f32) {
    shared.output_gain.store(gain.to_bits(), Ordering::Relaxed);
}

/// A varied stereo signal, so the comparison sees the whole chain move.
pub fn test_signal(frames: usize) -> (Vec<f32>, Vec<f32>) {
    let left = (0..frames)
        .map(|n| (n as f32 * 0.031).sin() * 0.6)
        .collect();
    let right = (0..frames)
        .map(|n| (n as f32 * 0.017).cos() * 0.4)
        .collect();
    (left, right)
}

/// Settings that exercise routing, mono, both EQs and a level ramp.
pub fn busy_settings(shared: &Shared) {
    shared.set_source_rate(48_000);
    shared.set_bridge_buffer(BufferMode::Fixed, 2.0);
    shared.set_mix(false, false, [true, true], [true, true], false);
    shared.set_routes([[true, false, true, false], [false, true, false, true]]);
    let mut pre = EqSettings::default();
    pre.bands[1].gain_db = 6.0;
    let mut post = EqSettings::default();
    post.bands[3].gain_db = -4.0;
    shared.set_eq(EqSlot::Pre, pre);
    shared.set_eq(EqSlot::Post, post);
    store_gain(shared, 0.8);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_direct_path_matches_the_ring_path_at_one_clock() {
    let frames = 256;
    let blocks = 6;
    let (left, right) = test_signal(frames * blocks);

    // Ring path: each block's input is pushed just before it renders, as
    // a capture callback in the same cycle would.  The 2 ms bridge buffer is
    // below one block, so priming ends at once, nothing is purged and
    // every frame comes straight through.
    let ring_shared = Shared::new(48_000);
    busy_settings(&ring_shared);
    let mut ring_mixer = OutputMixer::new(48_000, 2);
    ring_mixer.prepare(frames);

    let direct_shared = Shared::new(48_000);
    busy_settings(&direct_shared);
    let mut direct_mixer = OutputMixer::new(48_000, 2);
    direct_mixer.prepare(frames);

    for block in 0..blocks {
        if block == 3 {
            // A level change mid-run must ramp identically on both.
            store_gain(&ring_shared, 0.3);
            store_gain(&direct_shared, 0.3);
        }
        let span = block * frames..(block + 1) * frames;
        for (l, r) in left[span.clone()].iter().zip(&right[span.clone()]) {
            ring_shared.push_frame(*l, *r);
        }
        let ring = render(&mut ring_mixer, &ring_shared, frames);
        let mut direct = vec![[0.0f32; 4]; frames];
        direct_mixer.render_direct_taps(
            &direct_shared,
            &left[span.clone()],
            &right[span],
            |index, frame| direct[index] = frame,
        );
        assert_eq!(ring, direct, "block {block} differs");
    }
    assert_eq!(
        ring_shared.frames.load(Ordering::Relaxed),
        direct_shared.frames.load(Ordering::Relaxed)
    );
    assert_eq!(ring_shared.dropouts.load(Ordering::Relaxed), 0);
    assert_eq!(direct_shared.dropouts.load(Ordering::Relaxed), 0);
    assert_eq!(
        ring_shared.out_l.load(Ordering::Relaxed),
        direct_shared.out_l.load(Ordering::Relaxed)
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn default_device_settings_write_what_the_output_always_wrote() {
    let frames = 256;
    let blocks = 6;
    let (left, right) = test_signal(frames * blocks);
    for channels in [1, 2, 4, 8] {
        // The same chain twice: one hands over the taps, one the mapped
        // device frame.  A level ramp mid-run must not change that.
        let taps_shared = Shared::new(48_000);
        busy_settings(&taps_shared);
        let mut taps_mixer = OutputMixer::new(48_000, channels);
        taps_mixer.prepare(frames);
        let device_shared = Shared::new(48_000);
        busy_settings(&device_shared);
        let mut device_mixer = OutputMixer::new(48_000, channels);
        device_mixer.prepare(frames);

        for block in 0..blocks {
            if block == 3 {
                store_gain(&taps_shared, 0.3);
                store_gain(&device_shared, 0.3);
            }
            let span = block * frames..(block + 1) * frames;
            for (l, r) in left[span.clone()].iter().zip(&right[span]) {
                taps_shared.push_frame(*l, *r);
                device_shared.push_frame(*l, *r);
            }
            let taps = render(&mut taps_mixer, &taps_shared, frames);
            let mut device = vec![0.0f32; frames * channels];
            device_mixer.render(&device_shared, frames, |index, mapped| {
                for channel in 0..channels {
                    device[index * channels + channel] = mapped.sample(channel);
                }
            });
            let mut expected = vec![0.0f32; frames * channels];
            for (frame, tap) in expected.chunks_mut(channels).zip(&taps) {
                old_write_frame(frame, tap[0], tap[1]);
            }
            let bits = |values: &[f32]| values.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
            assert_eq!(
                bits(&device),
                bits(&expected),
                "{channels} ch, block {block}"
            );
        }
        // Per-channel meters: channel 1 and 2 carry the master L/R peaks.
        let meters = device_shared.clock_output.meters();
        if channels >= 2 {
            assert_eq!(
                meters[0],
                f32::from_bits(device_shared.out_l.load(Ordering::Relaxed))
            );
            assert_eq!(
                meters[1],
                f32::from_bits(device_shared.out_r.load(Ordering::Relaxed))
            );
        }
        assert!(meters[..channels].iter().all(|meter| *meter > 0.0));
        assert!(meters[channels..].iter().all(|meter| *meter == 0.0));
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_ten_channel_device_fills_every_channel_through_write_frame() {
    let (_, shared) = steady_mixer((0.5, -0.25));
    let mut mixer = OutputMixer::new(48_000, 10);
    mixer.publish_device_channels(&shared);
    assert_eq!(shared.clock_output.channels(), 10);
    let frames = 64;
    // Sized here: the callback must not allocate.
    mixer.prepare(frames);
    let mut data = vec![f32::NAN; frames * 10];
    mixer.render(&shared, frames, |index, mapped| {
        write_frame(&mut data[index * 10..(index + 1) * 10], mapped);
    });
    for frame in data.chunks(10) {
        let mut expected = [0.0f32; 10];
        old_write_frame(&mut expected, 0.5, -0.25);
        assert_eq!(frame, expected);
    }
    // Channels 9 and 10 are past the map and get the unused value.
    shared.clock_output.set(&OutputDeviceSettings {
        unused: UnusedChannels::Silent,
        ..OutputDeviceSettings::default()
    });
    // 8 blocks of 64 outlast the 6 ms ramp.
    for _ in 0..8 {
        mixer.render(&shared, frames, |index, mapped| {
            write_frame(&mut data[index * 10..(index + 1) * 10], mapped);
        });
    }
    let last = &data[(frames - 1) * 10..];
    assert_eq!(last[..2], [0.5, -0.25]);
    assert!(last[2..].iter().all(|value| *value == 0.0));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_device_map_follows_the_master_and_crossfades() {
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    let render_device = |mixer: &mut OutputMixer, shared: &Shared, frames: usize| {
        // The scratch is sized before the callback, as the backends do.
        mixer.prepare(frames);
        let mut out = vec![[0.0f32; 2]; frames];
        mixer.render(shared, frames, |index, mapped| {
            out[index] = [mapped.sample(0), mapped.sample(1)];
        });
        out
    };
    store_gain(&shared, 0.5);
    let adopted = render_device(&mut mixer, &shared, 16);
    assert_eq!(adopted[0], [0.25, -0.125]);

    // Swap the sides at -6 dB: a crossfade, then the swapped, scaled pair.
    let gain = 10.0f32.powf(-6.0 / 20.0);
    shared.clock_output.set(&OutputDeviceSettings {
        level_db: -6.0,
        path_map: crate::PathMapSettings::first(ChannelMap {
            left: 0b10,
            right: 0b01,
        }),
        ..OutputDeviceSettings::default()
    });
    let out = render_device(&mut mixer, &shared, 600);
    let step = out
        .windows(2)
        .map(|pair| (pair[1][0] - pair[0][0]).abs())
        .fold(0.0, f32::max);
    assert!(step < 0.375 / 100.0, "stepped by {step}");
    assert_eq!(*out.last().unwrap(), [-0.125 * gain, 0.25 * gain]);
    // The master meters stay before the device stage.
    assert_eq!(f32::from_bits(shared.out_l.load(Ordering::Relaxed)), 0.25);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_direct_path_follows_a_new_graph_rate() {
    let shared = Shared::new(48_000);
    busy_settings(&shared);
    let mut mixer = OutputMixer::new(48_000, 2);
    mixer.prepare(128);
    let (left, right) = test_signal(128);
    mixer.render_direct_taps(&shared, &left, &right, |_, _| {});
    mixer.set_direct_rate(44_100);
    let mut at_new_rate = vec![[0.0f32; 4]; 128];
    mixer.render_direct_taps(&shared, &left, &right, |index, frame| {
        at_new_rate[index] = frame
    });

    // A mixer built at 44.1 kHz from the start, after the same history.
    let reference_shared = Shared::new(44_100);
    busy_settings(&reference_shared);
    let mut reference = OutputMixer::new(44_100, 2);
    reference.prepare(128);
    reference.render_direct_taps(&reference_shared, &left, &right, |_, _| {});
    let mut expected = vec![[0.0f32; 4]; 128];
    reference.render_direct_taps(&reference_shared, &left, &right, |index, frame| {
        expected[index] = frame
    });
    // The filter state differs (it ran at another rate), so compare the
    // tail, after the EQ memory has mostly converged, loosely.
    for (got, want) in at_new_rate[96..].iter().zip(&expected[96..]) {
        assert!((got[0] - want[0]).abs() < 0.05, "{got:?} vs {want:?}");
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_first_block_adopts_the_live_level() {
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    store_gain(&shared, 0.25);
    let out = render(&mut mixer, &shared, 64);
    assert!(out.iter().all(|frame| frame == &[0.125, -0.0625, 0.0, 0.0]));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_level_change_ramps_across_blocks_and_then_holds() {
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    let adopted = render(&mut mixer, &shared, 32);
    assert_eq!(adopted[0], [0.5, -0.25, 0.0, 0.0]);

    store_gain(&shared, 0.5);
    let ramp_frames = (CONTROL_RAMP_SECONDS * 48_000.0).round() as usize;
    let first = render(&mut mixer, &shared, 100);
    let second = render(&mut mixer, &shared, ramp_frames);
    let joined = [first.clone(), second.clone()].concat();

    assert!(first[0][0] < 0.5 && first[0][0] > 0.49);
    let step = (first[0][0] - first[1][0]).abs();
    let full_drop = 0.5 - 0.25;
    assert!(step > 0.0 && step < full_drop / 50.0);
    // The block boundary continues the same slope instead of jumping
    // back toward the old level or landing on the new one early.
    let boundary = (first[99][0] - second[0][0]).abs();
    assert!(boundary < step * 1.5);

    let settled_at = joined
        .iter()
        .position(|frame| frame[0] == 0.25)
        .expect("ramp reaches the new level");
    assert!((settled_at as i32 - (ramp_frames as i32 - 1)).abs() <= 2);
    assert!(joined[settled_at..].iter().all(|frame| frame[0] == 0.25));
    assert!(joined[settled_at..].iter().all(|frame| frame[1] == -0.125));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_match_change_ramps_the_path_output_without_a_step() {
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    let adopted = render(&mut mixer, &shared, 32);
    assert_eq!(adopted[0], [0.5, -0.25, 0.0, 0.0]);

    shared.paths[0].set_match_db(-6.0);
    let gain = 10.0f32.powf(-6.0 / 20.0);
    let ramp_frames = (CONTROL_RAMP_SECONDS * 48_000.0).round() as usize;
    let first = render(&mut mixer, &shared, 100);
    let second = render(&mut mixer, &shared, ramp_frames);
    let joined = [first.clone(), second.clone()].concat();

    assert!(first[0][0] < 0.5 && first[0][0] > 0.49);
    let step = (first[0][0] - first[1][0]).abs();
    let full_drop = 0.5 - 0.5 * gain;
    assert!(step > 0.0 && step < full_drop / 50.0);
    let settled_at = joined
        .iter()
        .position(|frame| frame[0] == 0.5 * gain)
        .expect("the match ramp reaches its target");
    assert!((settled_at as i32 - (ramp_frames as i32 - 1)).abs() <= 2);
    assert!(joined[settled_at..]
        .iter()
        .all(|frame| frame[0] == 0.5 * gain && frame[1] == -0.25 * gain));
    assert_eq!(shared.paths[0].match_db(), -6.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_pan_change_ramps_each_side_and_then_holds() {
    use super::super::path::pan_gains;
    let (mut mixer, shared) = steady_mixer((0.5, 0.5));
    let adopted = render(&mut mixer, &shared, 32);
    assert_eq!(adopted[0], [0.5, 0.5, 0.0, 0.0]);

    shared.paths[0].set_pan(-1.0);
    let [left, right] = pan_gains(-1.0);
    let ramp_frames = (CONTROL_RAMP_SECONDS * 48_000.0).round() as usize;
    let first = render(&mut mixer, &shared, 100);
    let second = render(&mut mixer, &shared, ramp_frames);
    let joined = [first, second].concat();
    let full = 0.5 * std::f32::consts::SQRT_2 - 0.5;
    for pair in joined.windows(2) {
        assert!((pair[1][0] - pair[0][0]).abs() < full / 50.0, "{pair:?}");
        assert!((pair[1][1] - pair[0][1]).abs() < 0.5 / 50.0, "{pair:?}");
    }
    let settled = joined.last().unwrap();
    assert_eq!([settled[0], settled[1]], [0.5 * left, 0.5 * right]);
    assert!(settled[1].abs() < 1e-6, "hard left: {settled:?}");

    // Centre is unity again, bit for bit.
    shared.paths[0].set_pan(0.0);
    let _ = render(&mut mixer, &shared, 2 * ramp_frames);
    let back = render(&mut mixer, &shared, 16);
    assert!(back.iter().all(|frame| frame == &[0.5, 0.5, 0.0, 0.0]));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_send_follows_the_senders_pan() {
    use super::super::path::{pan_gains, PathFeed, SEND_OFF_DB};
    let (mut mixer, shared) = two_path_mixer((0.5, 0.5), 2);
    shared.paths[1].set_feed(PathFeed::Sends);
    let mut sends = [SEND_OFF_DB; 4];
    sends[1] = 0.0;
    shared.paths[0].set_sends(sends);
    shared.paths[0].set_pan(0.5);
    let _ = render(&mut mixer, &shared, 512);
    let out = render(&mut mixer, &shared, 64);
    let [left, right] = pan_gains(0.5);
    // The sender plays panned, and its send arrives panned the same way.
    let frame = out.last().unwrap();
    assert!((frame[0] - 2.0 * 0.5 * left).abs() < 1e-6, "{frame:?}");
    assert!((frame[1] - 2.0 * 0.5 * right).abs() < 1e-6, "{frame:?}");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_send_includes_the_senders_match_trim() {
    use super::super::path::{PathFeed, SEND_OFF_DB};
    let (mut mixer, shared) = two_path_mixer((0.5, -0.25), 2);
    shared.paths[1].set_feed(PathFeed::Sends);
    let mut sends = [SEND_OFF_DB; 4];
    sends[1] = 0.0;
    shared.paths[0].set_sends(sends);
    // Adopt the two paths while the sender is still at 0 dB.
    let _adopted = render(&mut mixer, &shared, 16);

    shared.paths[0].set_match_db(-6.0);
    let gain = 10.0f32.powf(-6.0 / 20.0);
    // Two blocks of the 6 ms ramp settle the gain and the send tap.
    let out = render_blocks(&mut mixer, &shared, 3);
    // The direct path and its send are both scaled by the match: the sum is
    // 2 × 0.5 × gain.  A send taken before the match would leave the return
    // at full level and give 0.5 × (1 + gain).
    let expected = 2.0 * 0.5 * gain;
    assert!(
        (out.last().unwrap()[0] - expected).abs() < 1.0e-6,
        "{:?}",
        out.last()
    );
    assert!((expected - 0.5 * (1.0 + gain)).abs() > 0.01);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_match_meter_runs_only_while_a_measurement_is_on() {
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    // No measurement: the meter is never fed.
    render_blocks(&mut mixer, &shared, 80);
    assert_eq!(shared.paths[0].match_measurement().0, crate::SILENCE_LUFS);
    assert_eq!(shared.paths[0].match_measurement().1, 0);

    // The meter needs four 400 ms blocks of real signal.  The first 80
    // blocks drained the ring, so fill it again before measuring.
    for _ in 0..30_000 {
        shared.push_frame(0.5, -0.25);
    }
    shared.paths[0].start_match_measurement();
    render_blocks(&mut mixer, &shared, 80);
    let (lufs, blocks) = shared.paths[0].match_measurement();
    assert!(lufs > crate::SILENCE_LUFS, "{lufs}");
    assert!(blocks > 0, "{blocks}");

    shared.paths[0].stop_match_measurement();
    let last = shared.paths[0].match_measurement();
    render_blocks(&mut mixer, &shared, 2);
    assert_eq!(
        shared.paths[0].match_measurement(),
        last,
        "a stopped meter keeps its last reading for the UI"
    );

    // The meter sits before the path gain: its own match must not move it,
    // or measuring again would ratchet the trim.
    shared.paths[0].set_match_db(6.0);
    for _ in 0..30_000 {
        shared.push_frame(0.5, -0.25);
    }
    shared.paths[0].start_match_measurement();
    render_blocks(&mut mixer, &shared, 80);
    let (matched_lufs, _) = shared.paths[0].match_measurement();
    assert!(
        (matched_lufs - lufs).abs() < 0.1,
        "read {lufs:.2} at 0 dB and {matched_lufs:.2} at +6 dB"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn mute_fades_out_and_a_new_level_fades_back_in() {
    let (mut mixer, shared) = steady_mixer((0.5, 0.0));
    let _adopted = render(&mut mixer, &shared, 16);
    store_gain(&shared, 0.5);
    shared.set_mix(true, false, [true, true], [true, true], false);
    let muted = render(&mut mixer, &shared, 320);
    assert!(muted[0][0] > 0.4);
    assert!(muted.last().unwrap()[0] == 0.0);
    assert!(muted.iter().all(|frame| frame[1] == 0.0));

    shared.set_mix(false, false, [true, true], [true, true], false);
    let restored = render(&mut mixer, &shared, 320);
    assert!(restored[0][0] > 0.0 && restored[0][0] < 0.2);
    assert_eq!(restored.last().unwrap()[0], 0.25);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_route_change_crossfades_and_leaves_other_taps_put() {
    let (mut mixer, shared) = steady_mixer((0.5, 0.0));
    let adopted = render(&mut mixer, &shared, 16);
    assert_eq!(adopted[0], [0.5, 0.0, 0.0, 0.0]);

    // Keep left on tap 1, and move it off tap 0.  Tap 1 fades in; tap 0
    // fades out; nothing else starts carrying the input.
    shared.set_routes([[false, true, false, false], [false, false, false, false]]);
    let out = render(&mut mixer, &shared, 320);
    assert!(out[0][0] > 0.4 && out[0][1] < 0.1);
    assert_eq!(*out.last().unwrap(), [0.0, 0.5, 0.0, 0.0]);
    assert!(out.iter().all(|frame| frame[2] == 0.0 && frame[3] == 0.0));
    let mid = out[out.len() / 2];
    assert!(mid[0] > 0.1 && mid[0] < 0.4);
    assert!(mid[1] > 0.1 && mid[1] < 0.4);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn disabling_a_channel_fades_that_tap_only() {
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    let _adopted = render(&mut mixer, &shared, 16);
    shared.set_mix(false, false, [true, true], [false, true], false);
    let out = render(&mut mixer, &shared, 320);
    assert!(out.iter().all(|frame| frame[1] == -0.25));
    assert!(out[0][0] > 0.4);
    assert_eq!(out.last().unwrap()[0], 0.0);
}

/// The largest sample-to-sample move on tap 0 across a run of blocks.
pub fn largest_step(out: &[[f32; 4]]) -> f32 {
    out.windows(2)
        .map(|pair| (pair[1][0] - pair[0][0]).abs())
        .fold(0.0, f32::max)
}

pub fn render_blocks(mixer: &mut OutputMixer, shared: &Shared, blocks: usize) -> Vec<[f32; 4]> {
    (0..blocks)
        .flat_map(|_| render(mixer, shared, 256))
        .collect()
}

pub fn dropout_fades_out(drift: bool) {
    let (mut mixer, shared) = steady_mixer((0.8, 0.8));
    shared.set_mix(false, false, [true, true], [true, true], drift);
    // 5 000 frames drain in a little under 20 blocks; the 20th has a dropout
    // part way through.
    let out = render_blocks(&mut mixer, &shared, 24);
    assert!(shared.dropouts.load(Ordering::Relaxed) >= 1);
    assert!((out[100][0] - 0.8).abs() < 1.0e-3, "{}", out[100][0]);
    assert_eq!(out.last().unwrap()[0], 0.0, "the dropout ends in silence");
    let step = largest_step(&out);
    assert!(step < 0.05, "dropout stepped by {step}");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_dropout_fades_the_held_frame_to_silence() {
    dropout_fades_out(false);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_dropout_through_the_resampler_fades_too() {
    dropout_fades_out(true);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn playback_fades_back_in_after_a_dropout() {
    let (mut mixer, shared) = steady_mixer((0.8, 0.8));
    let mut out = render_blocks(&mut mixer, &shared, 24);
    assert!(shared.dropouts.load(Ordering::Relaxed) >= 1);
    let resumed_from = out.len();
    for _ in 0..6_000 {
        shared.push_frame(0.8, 0.8);
    }
    out.extend(render_blocks(&mut mixer, &shared, 4));
    let first = out[resumed_from..]
        .iter()
        .position(|frame| frame[0] != 0.0)
        .map(|index| out[resumed_from + index][0])
        .expect("playback resumes");
    assert!(first > 0.0 && first < 0.05, "resumed at {first}");
    assert_eq!(out.last().unwrap()[0], 0.8);
    let step = largest_step(&out);
    assert!(step < 0.05, "recovery stepped by {step}");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_dropout_that_fades_out_by_the_block_end_resumes_next_block() {
    let (mut mixer, shared) = steady_mixer((0.8, 0.8));
    // 5 000 frames: four 1024 blocks leave 904, so the fifth has a dropout at
    // sample 904 and its 120-sample fade ends exactly at the block end.
    let _played = (0..5)
        .map(|_| render(&mut mixer, &shared, 1024))
        .collect::<Vec<_>>();
    assert_eq!(shared.dropouts.load(Ordering::Relaxed), 1);
    for _ in 0..6_000 {
        shared.push_frame(0.8, 0.8);
    }
    let resumed = render(&mut mixer, &shared, 1024);
    assert!(
        resumed[0][0] > 0.0 && resumed[0][0] < 0.05,
        "{}",
        resumed[0][0]
    );
    assert_eq!(resumed[200][0], 0.8);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_short_priming_fades_in_from_silence() {
    let shared = Shared::new(48_000);
    shared.set_source_rate(48_000);
    shared.set_bridge_buffer(BufferMode::Fixed, 100.0);
    shared.set_mix(false, false, [true, true], [true, true], false);
    let bypassed = EqSettings {
        enabled: false,
        ..EqSettings::default()
    };
    shared.set_eq(EqSlot::Pre, bypassed);
    shared.set_eq(EqSlot::Post, bypassed);
    let mut mixer = OutputMixer::new(48_000, 2);
    let empty = render(&mut mixer, &shared, 64);
    assert!(empty.iter().all(|frame| frame[0] == 0.0));
    // Block 2: the bridge buffer is full and playback fades in from about 0.
    for _ in 0..6_000 {
        shared.push_frame(0.8, 0.8);
    }
    let out = render(&mut mixer, &shared, 64);
    assert!(out[0][0] > 0.0 && out[0][0] < 0.05, "{}", out[0][0]);
    assert!(largest_step(&out) < 0.05);
}

/// Folds every output sample (as bits) into one FNV-1a hash.
pub struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn u32(&mut self, value: u32) {
        for byte in value.to_le_bytes() {
            self.0 ^= u64::from(byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn f32(&mut self, value: f32) {
        self.u32(value.to_bits());
    }
}

/// A deterministic, libm-free test signal: a triangle plus LCG noise.
struct Source {
    state: u32,
    phase: u32,
}

impl Source {
    fn new() -> Self {
        Self {
            state: 0x1234_5678,
            phase: 0,
        }
    }

    fn next(&mut self) -> (f32, f32) {
        self.state = self
            .state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let noise = (self.state >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
        self.phase = (self.phase + 1) % 200;
        let triangle = (self.phase as f32 - 100.0).abs() / 100.0 - 0.5;
        (triangle * 0.9 + noise * 0.2, noise * 0.6 - triangle * 0.3)
    }
}

/// The ring path through the resampler with drift on, every built-in
/// stage, control changes mid-run, a device map crossfade and an
/// dropout.  Feeds every device sample and meter into `hash`.
pub fn golden_ring_render(hash: &mut Fnv) {
    use super::super::gate::GateSettings;
    use super::super::placement::StagePlacement;
    let shared = Shared::new(48_000);
    shared.set_source_rate(44_100);
    shared.set_bridge_buffer(BufferMode::Fixed, 5.0);
    shared.set_mix(false, false, [true, true], [true, true], true);
    shared.set_routes([[true, false, true, false], [false, true, false, true]]);
    let mut pre = EqSettings::default();
    pre.bands[1].gain_db = 6.0;
    let mut post = EqSettings::default();
    post.bands[3].gain_db = -4.0;
    shared.set_eq(EqSlot::Pre, pre);
    shared.set_eq(EqSlot::Post, post);
    let mut gate = GateSettings {
        enabled: true,
        slot: StagePlacement::BeforeEffects,
        threshold_db: -20.0,
        ..GateSettings::default()
    };
    shared.set_gate(gate);
    store_gain(&shared, 0.8);
    let channels = 4;
    let mut mixer = OutputMixer::new(48_000, channels);
    mixer.configure_source_rate(&shared);
    mixer.publish_device_channels(&shared);
    mixer.prepare(256);
    let mut source = Source::new();
    for _ in 0..400 {
        let (l, r) = source.next();
        shared.push_frame(l, r);
    }
    for block in 0..48 {
        match block {
            8 => shared.set_mix(false, true, [true, true], [true, true], true),
            12 => shared.set_mix(false, false, [true, true], [false, true], true),
            16 => {
                gate.slot = StagePlacement::Output;
                shared.set_gate(gate);
            }
            20 => shared.clock_output.set(&OutputDeviceSettings {
                level_db: -3.0,
                path_map: crate::PathMapSettings::first(ChannelMap {
                    left: 0b1010,
                    right: 0b0101,
                }),
                unused: UnusedChannels::Silent,
                ..OutputDeviceSettings::default()
            }),
            24 => store_gain(&shared, 0.3),
            28 => shared.set_routes([[false, true, false, false], [true, false, false, true]]),
            36 => shared.set_mix(true, false, [true, true], [true, true], true),
            40 => shared.set_mix(false, false, [true, true], [true, true], false),
            _ => {}
        }
        // Blocks 30 and 31 starve the ring; block 33 catches up.
        let pushed = match block {
            30 | 31 => 0,
            33 => 1_200,
            _ => 236 + (block % 3),
        };
        for _ in 0..pushed {
            let (l, r) = source.next();
            shared.push_frame(l, r);
        }
        mixer.render(&shared, 256, |_, mapped| {
            for channel in 0..channels {
                hash.f32(mapped.sample(channel));
            }
        });
        hash.u32(shared.out_l.load(Ordering::Relaxed));
        hash.u32(shared.out_r.load(Ordering::Relaxed));
        hash.u32(shared.drift_ppm.load(Ordering::Relaxed));
        for meter in shared.clock_output.meters() {
            hash.f32(meter);
        }
    }
    let dropouts = shared.dropouts.load(Ordering::Relaxed);
    assert!(dropouts >= 1, "the scenario must count a dropout");
    hash.u32(dropouts as u32);
    hash.u32(shared.frames.load(Ordering::Relaxed) as u32);
}

/// The PipeWire direct path with two extra outputs, each with its own map
/// and level, and control changes mid-run.
pub fn golden_direct_render(hash: &mut Fnv) {
    use super::super::shared::ExtraOutputPlan;
    let shared = Shared::new(48_000);
    busy_settings(&shared);
    let extra_outputs = [
        OutputDeviceSettings {
            level_db: -6.0,
            path_map: crate::PathMapSettings::first(ChannelMap {
                left: 0b10,
                right: 0b01,
            }),
            ..OutputDeviceSettings::default()
        },
        OutputDeviceSettings {
            path_map: crate::PathMapSettings::first(ChannelMap {
                left: 0b11,
                right: 0,
            }),
            unused: UnusedChannels::Silent,
            ..OutputDeviceSettings::default()
        },
    ];
    let plan = ExtraOutputPlan {
        count: 2,
        ..ExtraOutputPlan::default()
    };
    shared.set_extra_outputs(&extra_outputs, &plan, &[]);
    // The duplex graph maps the extra outputs in this mixer.
    shared.direct.store(true, Ordering::Relaxed);
    let mut mixer = OutputMixer::new(48_000, 2);
    mixer.publish_device_channels(&shared);
    mixer.publish_extra_output_channels(&shared);
    mixer.prepare(128);
    let mut source = Source::new();
    for block in 0..32 {
        match block {
            6 => store_gain(&shared, 0.5),
            10 => shared.set_extra_outputs(
                &[
                    OutputDeviceSettings {
                        level_db: -12.0,
                        ..extra_outputs[0]
                    },
                    extra_outputs[1],
                ],
                &plan,
                &[],
            ),
            14 => shared.set_mix(false, true, [true, true], [true, true], false),
            18 => {
                let mut pre = EqSettings::default();
                pre.bands[0].gain_db = -6.0;
                shared.set_eq(EqSlot::Pre, pre);
            }
            22 => shared.set_routes([[true, true, false, false], [false, true, true, false]]),
            _ => {}
        }
        let (left, right): (Vec<f32>, Vec<f32>) = (0..128).map(|_| source.next()).unzip();
        mixer.render_direct_devices(&shared, &left, &right, |device, index, mapped| {
            hash.u32(device as u32);
            hash.u32(index as u32);
            hash.f32(mapped.sample(0));
            hash.f32(mapped.sample(1));
        });
        hash.u32(shared.out_l.load(Ordering::Relaxed));
        hash.u32(shared.out_r.load(Ordering::Relaxed));
        for extra_output in &shared.extra_outputs[..2] {
            for meter in extra_output.meters() {
                hash.f32(meter);
            }
        }
    }
}

/// One path matches the recorded hash.  The EQ, gate and resampler use
/// libm, so the hash is checked only where it was recorded.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn one_path_is_bit_identical_to_the_recorded_output() {
    let mut ring = Fnv::new();
    golden_ring_render(&mut ring);
    let mut direct = Fnv::new();
    golden_direct_render(&mut direct);
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        assert_eq!(ring.0, 0x9837_e736_8542_4c03, "ring path output changed");
        assert_eq!(
            direct.0, 0x4fa9_c550_12df_70db,
            "direct path output changed"
        );
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_plugin_effect_on_path_0_runs_inside_the_mixer() {
    let _main = super::super::shared::claim_main_thread();
    let fake = crate::clap::tests::fake_plugin_for_test;
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    shared.paths[0].edit_chain(|chain| chain.insert_clap_for_test(fake(false)));
    // The same effect run on its own over the same dry block.
    let reference = Shared::new(48_000);
    reference.paths[0].edit_chain(|chain| chain.insert_clap_for_test(fake(false)));
    let mut left = vec![0.5f32; 64];
    let mut right = vec![-0.25f32; 64];
    reference.paths[0].process_plugins(&mut left, &mut right, 64);

    let out = render(&mut mixer, &shared, 64);
    assert_ne!(out[0][0], 0.5, "the effect ran");
    for (index, frame) in out.iter().enumerate() {
        assert_eq!([frame[0], frame[1]], [left[index], right[index]]);
    }
    let peak = |side: &[f32]| side.iter().fold(0.0f32, |peak, v| peak.max(v.abs()));
    assert_eq!(shared.paths[0].meters(), (peak(&left), peak(&right)));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn live_slots_add_up_and_a_reactivated_slot_starts_fresh() {
    use super::super::path::PathState;
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    let bypassed = EqSettings {
        enabled: false,
        ..EqSettings::default()
    };
    shared.paths[1].set_eq(EqSlot::Pre, bypassed);
    shared.paths[1].set_eq(EqSlot::Post, bypassed);
    let device = |mixer: &mut OutputMixer, shared: &Shared| {
        // The scratch is sized before the callback, as the backends do.
        mixer.prepare(32);
        let mut out = vec![[0.0f32; 2]; 32];
        mixer.render(shared, 32, |index, mapped| {
            out[index] = [mapped.sample(0), mapped.sample(1)];
        });
        out
    };
    assert_eq!(render(&mut mixer, &shared, 16)[0], [0.5, -0.25, 0.0, 0.0]);

    // A second slot plays the same input: it fades in, then the sum
    // doubles, on the taps and on the device.
    shared.paths[1].set_state(PathState::Active);
    let out = render(&mut mixer, &shared, 400);
    assert!(out[0][0] > 0.5 && out[0][0] < 0.51, "{:?}", out[0]);
    assert!(largest_step(&out) < 0.5 / 100.0);
    assert_eq!(out[399], [1.0, -0.5, 0.0, 0.0]);
    let ceiling = crate::safety_ceiling_linear();
    assert!(device(&mut mixer, &shared)
        .iter()
        .all(|f| *f == [ceiling, -0.5 * ceiling]));
    // Removing slot 0 keeps it running through its fade-out, after
    // which the mixer makes it inactive; slot 1 stays where it is.
    shared.paths[0].set_state(PathState::FadingOut);
    let out = render(&mut mixer, &shared, 400);
    assert!(out[0][0] > 0.99, "{:?}", out[0]);
    assert_eq!(out[399], [0.5, -0.25, 0.0, 0.0]);
    assert_eq!(shared.paths[0].state(), PathState::Inactive);
    assert_eq!(render(&mut mixer, &shared, 16)[0], [0.5, -0.25, 0.0, 0.0]);
    // The summed pair was over the ceiling.  The remaining path is under
    // it; the limiter releases over tens of ms before the copy is exact.
    for _ in 0..20_000 {
        shared.push_frame(0.5, -0.25);
    }
    mixer.prepare(16_000);
    mixer.render(&shared, 16_000, |_, _| {});
    assert!(device(&mut mixer, &shared)
        .iter()
        .all(|f| *f == [0.5, -0.25]));

    // Slot 0 comes back with mono changed while it was off: a fresh
    // chain adopts the setting at once instead of ramping to it (every
    // tap gets the same mono share while the path fades in).
    shared.paths[0].set_mono(true);
    let generation = shared.paths[0].generation();
    shared.paths[0].set_state(PathState::Active);
    assert_eq!(shared.paths[0].generation(), generation + 1);
    let out = render(&mut mixer, &shared, 400);
    let share = out[0][2];
    assert!(share > 0.0 && share < 0.01, "fades in: {:?}", out[0]);
    assert_eq!(out[0][3], share);
    assert!((out[0][0] - 0.5 - share).abs() < 1.0e-6);
    assert_eq!(out[399], [0.625, -0.125, 0.125, 0.125]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn mono_crossfades_every_tap_to_the_average() {
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    let _adopted = render(&mut mixer, &shared, 16);
    shared.set_routes([[true, false, true, false], [false, true, false, false]]);
    // Adopt the new route on its own before mono, so this test only
    // watches the mono crossfade.  One long block settles the route.
    let _routed = render(&mut mixer, &shared, 320);
    shared.set_mix(false, true, [true, true], [true, true], false);
    let out = render(&mut mixer, &shared, 320);
    assert!(out[0][0] > 0.4);
    assert_eq!(*out.last().unwrap(), [0.125; 4]);
    // The third tap was carrying the left input and fades toward the average.
    let mid = out[out.len() / 2];
    assert!(mid[2] > 0.125 && mid[2] < 0.5);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_ring_path_pushes_finished_frames_into_active_extra_output_rings() {
    use super::super::shared::{ExtraOutputLink, ExtraOutputPlan};
    use super::super::types::BufferMode;

    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    shared.set_output(48_000, 64, crate::OutputMode::Standard, "test");
    let mut plan = ExtraOutputPlan {
        count: 1,
        ..ExtraOutputPlan::default()
    };
    plan.slots[0] = ExtraOutputLink {
        device_id: "test:extra-output".to_owned(),
        ..ExtraOutputLink::default()
    };
    shared.set_extra_outputs(
        &[OutputDeviceSettings::default()],
        &plan,
        &[(BufferMode::Fixed, 10.0)],
    );
    shared.extra_output_bus(0).set_device_channels(2);
    shared.extra_output_bus(0).reset_playback();
    shared
        .extra_output_ring_active(0)
        .store(true, Ordering::Relaxed);
    shared
        .extra_output_bus(0)
        .set_bridge_buffer(BufferMode::Fixed, 10.0);
    shared.extra_output_bus(0).set_source_rate(48_000);

    let frames = 64;
    // Sized up front: the write closure runs inside the allocation guard.
    mixer.prepare(frames);
    let mut clock = Vec::with_capacity(frames);
    mixer.render(&shared, frames, |_, mapped| {
        clock.push([mapped.sample(0), mapped.sample(1)]);
    });
    assert_eq!(
        shared.extra_output_bus(0).ring_frames(),
        frames,
        "every finished clock frame should land in the extra output ring"
    );
    // Default maps on both: the extra output carries what the clock plays.
    let mut frame = [0.0; crate::ring::RING_LANES];
    for expected in &clock {
        assert!(shared.extra_output_bus(0).pop_frame(&mut frame));
        assert_eq!([frame[0], frame[1]], *expected);
    }

    // Duplex path must not push (in-graph fan-out owns extra outputs).
    shared.direct.store(true, Ordering::Relaxed);
    shared.extra_output_bus(0).reset_playback();
    let _ = render(&mut mixer, &shared, frames);
    assert_eq!(
        shared.extra_output_bus(0).ring_frames(),
        0,
        "direct mode must not fill generic extra output rings"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_generic_extra_output_gets_its_own_sum_of_the_paths() {
    use super::super::shared::{ExtraOutputLink, ExtraOutputPlan};
    use super::super::types::BufferMode;

    let (mut mixer, shared) = two_path_mixer((0.5, -0.25), 2);
    // The clock output plays path 0 only; the 4-channel extra output plays
    // path 0 on Out 1/2 and path 1, inverted, on Out 3/4.
    shared
        .clock_output
        .set(&device_with(&[(1, PathMapSettings::unrouted())]));
    let extra_output = device_with(&[(
        1,
        PathMapSettings {
            map: ChannelMap {
                left: 0b0100,
                right: 0b1000,
            },
            invert: true,
            ..PathMapSettings::default()
        },
    )]);
    let mut plan = ExtraOutputPlan {
        count: 1,
        ..ExtraOutputPlan::default()
    };
    plan.slots[0] = ExtraOutputLink {
        device_id: "test:extra-output".to_owned(),
        ..ExtraOutputLink::default()
    };
    shared.set_extra_outputs(&[extra_output], &plan, &[(BufferMode::Auto, 10.0)]);
    let bus = shared.extra_output_bus(0);
    bus.set_device_channels(4);
    bus.reset_playback();
    shared
        .extra_output_ring_active(0)
        .store(true, Ordering::Relaxed);

    let clock = device_frames(&mut mixer, &shared, 2, 600);
    assert_eq!(clock[599], vec![0.5, -0.25]);
    assert_eq!(bus.ring_frames(), 600);
    let mut frame = [0.0; crate::ring::RING_LANES];
    for _ in 0..600 {
        assert!(bus.pop_frame(&mut frame));
    }
    assert_eq!(frame[..4], [0.5, -0.25, -0.5, 0.25]);
    // The clock side publishes the extra output's meters, per channel.
    assert_eq!(
        shared.extra_outputs[0].meters()[..4],
        [0.5, 0.25, 0.5, 0.25]
    );

    // An extra output whose stream stopped is not mapped: its ring stays put
    // and its meters fall to 0.
    shared
        .extra_output_ring_active(0)
        .store(false, Ordering::Relaxed);
    let _ = device_frames(&mut mixer, &shared, 2, 64);
    assert_eq!(bus.ring_frames(), 0);
    assert_eq!(shared.extra_outputs[0].meters()[..4], [0.0; 4]);
}

/// A steady mixer with a second path in slot 1 (EQs bypassed, playing
/// the same input) on a `channels`-channel clock output.
pub fn two_path_mixer(signal: (f32, f32), channels: usize) -> (OutputMixer, Shared) {
    use super::super::path::PathMix;
    let (_, shared) = steady_mixer(signal);
    let bypassed = EqSettings {
        enabled: false,
        ..EqSettings::default()
    };
    let mix = PathMix {
        eqs: [bypassed, bypassed],
        ..PathMix::default()
    };
    shared.restore_path(1, &mix, &NamStack::default(), Vec::new());
    (OutputMixer::new(48_000, channels), shared)
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn each_live_path_publishes_its_dsp_time_and_block_budget() {
    let (mut mixer, shared) = two_path_mixer((0.5, -0.25), 2);
    mixer.prepare(480);
    let _ = device_frames(&mut mixer, &shared, 2, 480);
    for slot in 0..2 {
        let time = shared.paths[slot].dsp_time();
        assert_eq!(time.block_ns, 10_000_000, "480 frames at 48 kHz are 10 ms");
        assert!(time.avg_ns < time.block_ns, "a plain chain fits its block");
        assert!(
            time.peak_ns >= time.avg_ns,
            "one block: the peak is that block"
        );
    }
    assert_eq!(
        shared.paths[2].dsp_time(),
        super::super::path::DspTime::default(),
        "an unused slot never runs"
    );
    shared.paths[0].reset_meters();
    assert_eq!(
        shared.paths[0].dsp_time(),
        super::super::path::DspTime::default()
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_new_block_length_starts_the_dsp_meter_over() {
    use super::path::DspMeter;
    const MS: u64 = 1_000_000;
    let mut meter = DspMeter::default();
    // 1024 frames at 48 kHz (21.3 ms), each taking 15 ms: 70%.
    for _ in 0..200 {
        meter.push(15 * MS, 1024, 48_000);
    }
    // The quantum drops to 256 frames (5.3 ms) and the load with it.
    let time = meter.push(3 * MS, 256, 48_000);
    assert_eq!(time.block_ns, 5_333_333);
    assert_eq!(time.avg_ns as u64, 3 * MS, "no 15 ms left over");
    assert_eq!(time.peak_ns as u64, 3 * MS, "no 15 ms peak left over");
    assert!(time.peak_share() < 0.95, "{}", time.peak_share());
    // A rate change is a new block length too.
    let time = meter.push(MS, 256, 96_000);
    assert_eq!(time.peak_ns as u64, MS);
    // The same block length keeps smoothing.
    let time = meter.push(2 * MS, 256, 96_000);
    assert!(time.avg_ns as u64 > MS && (time.avg_ns as u64) < 2 * MS);
    assert_eq!(time.peak_ns as u64, 2 * MS);
}

/// The peak holds a spike for about two seconds, then the current block
/// wins again.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_dsp_meter_peak_decays_over_about_two_seconds() {
    use super::path::DspMeter;
    const MS: u64 = 1_000_000;
    let mut meter = DspMeter::default();
    // 480 frames at 48 kHz: 10 ms blocks.  An 8 ms spike.
    let mut time = meter.push(8 * MS, 480, 48_000);
    assert_eq!(time.peak_ns as u64, 8 * MS);
    // 100 blocks (1 s) later: exp(-0.5) ≈ 0.61 of the spike.
    for _ in 0..100 {
        time = meter.push(MS, 480, 48_000);
    }
    assert!(
        time.peak_ns >= 4_800_000 && time.peak_ns <= 4_900_000,
        "peak {} after 1 s",
        time.peak_ns
    );
    // 10 s later the spike is below the current 1 ms block.
    for _ in 0..1_000 {
        time = meter.push(MS, 480, 48_000);
    }
    assert_eq!(time.peak_ns as u64, MS);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_mixer_publishes_the_whole_run_beside_its_paths() {
    let (mut mixer, shared) = two_path_mixer((0.5, -0.25), 2);
    mixer.prepare(480);
    assert_eq!(
        shared.total_dsp.load(),
        super::super::path::DspTime::default()
    );
    for _ in 0..4 {
        let _ = device_frames(&mut mixer, &shared, 2, 480);
    }
    let total = shared.total_dsp.load();
    assert_eq!(total.block_ns, 10_000_000);
    assert!(
        total.avg_ns < total.block_ns,
        "two plain chains fit the block"
    );
    assert!(total.peak_ns >= total.avg_ns);
    let paths: Vec<_> = (0..2).map(|slot| shared.paths[slot].dsp_time()).collect();
    // The total also ran the staging and the output map, so it is above the
    // two paths together, not just above either one.
    let chains: u64 = paths.iter().map(|time| u64::from(time.avg_ns)).sum();
    assert!(
        u64::from(total.avg_ns) > chains,
        "total {} ns, chains {chains} ns",
        total.avg_ns
    );
    shared.reset();
    assert_eq!(
        shared.total_dsp.load(),
        super::super::path::DspTime::default()
    );
}

pub fn device_frames(
    mixer: &mut OutputMixer,
    shared: &Shared,
    channels: usize,
    frames: usize,
) -> Vec<Vec<f32>> {
    // Sized here: the callback must not allocate.
    mixer.prepare(frames);
    let mut out = vec![vec![0.0f32; channels]; frames];
    mixer.render(shared, frames, |index, mapped| {
        for (channel, sample) in out[index].iter_mut().enumerate() {
            *sample = mapped.sample(channel);
        }
    });
    out
}

pub fn largest_device_step(out: &[Vec<f32>], channel: usize) -> f32 {
    out.windows(2)
        .map(|pair| (pair[1][channel] - pair[0][channel]).abs())
        .fold(0.0, f32::max)
}

pub fn device_with(paths: &[(usize, PathMapSettings)]) -> OutputDeviceSettings {
    let mut settings = OutputDeviceSettings::default();
    for (slot, entry) in paths {
        settings.path_map[*slot] = *entry;
    }
    settings
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn two_paths_add_up_where_their_maps_meet() {
    let (mut mixer, shared) = two_path_mixer((0.5, -0.25), 4);
    // Path 0 on Out 1/2, path 1's L on Out 1 and its R on Out 4.
    shared.clock_output.set(&device_with(&[(
        1,
        PathMapSettings {
            map: ChannelMap {
                left: 0b0001,
                right: 0b1000,
            },
            ..PathMapSettings::default()
        },
    )]));
    let out = device_frames(&mut mixer, &shared, 4, 32);
    // Out 3 is reached by no path, so it gets the mono copy.  Out 1 is
    // over the ceiling, so the frame is held and the other channels scale.
    let ceiling = crate::safety_ceiling_linear();
    assert_eq!(
        out[31],
        [ceiling, -0.25 * ceiling, 0.25 * ceiling, -0.25 * ceiling]
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn level_and_polarity_apply_per_path_and_device() {
    let (mut mixer, shared) = two_path_mixer((0.5, -0.25), 2);
    let gain = 10.0f32.powf(-6.0 / 20.0);
    shared.clock_output.set(&device_with(&[
        (
            0,
            PathMapSettings {
                level_db: -6.0,
                ..PathMapSettings::default()
            },
        ),
        (
            1,
            PathMapSettings {
                invert: true,
                ..PathMapSettings::default()
            },
        ),
    ]));
    // Extra output 0 keeps both paths at unity, normal polarity.
    let plan = super::super::shared::ExtraOutputPlan {
        count: 1,
        ..Default::default()
    };
    shared.set_extra_outputs(&[OutputDeviceSettings::default()], &plan, &[]);
    // The duplex graph maps the extra outputs in this mixer.
    shared.direct.store(true, Ordering::Relaxed);
    // Sized up front and written by index: the write closure runs inside
    // the allocation guard.
    mixer.prepare(64);
    let mut clock = [[0.0f32; 2]; 64];
    let mut extra_output = [[0.0f32; 2]; 64];
    mixer.render_direct_devices(
        &shared,
        &[0.5; 64],
        &[-0.25; 64],
        |device, index, mapped| {
            let frame = [mapped.sample(0), mapped.sample(1)];
            if device == 0 {
                clock[index] = frame;
            } else {
                extra_output[index] = frame;
            }
        },
    );
    assert_eq!(clock[63], [0.5 * gain - 0.5, -0.25 * gain + 0.25]);
    let ceiling = crate::safety_ceiling_linear();
    assert_eq!(extra_output[63], [ceiling, -0.5 * ceiling]);
    assert_eq!(shared.clock_output.path_gain(1), -1.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_polarity_flip_ramps_through_zero_without_a_click() {
    // Two copies stay under the safety ceiling, so the ramp stays linear.
    let (mut mixer, shared) = two_path_mixer((0.4, 0.4), 2);
    let _adopted = device_frames(&mut mixer, &shared, 2, 16);
    shared.clock_output.set(&device_with(&[(
        1,
        PathMapSettings {
            invert: true,
            ..PathMapSettings::default()
        },
    )]));
    let out = device_frames(&mut mixer, &shared, 2, 600);
    assert_eq!(
        out[0][0],
        0.8 - 0.8 / 288.0,
        "the first sample barely moves"
    );
    assert!(out.iter().any(|frame| frame[0].abs() < 0.01), "passes zero");
    assert_eq!(out[599], [0.0, 0.0]);
    assert!(largest_device_step(&out, 0) < 1.0 / 100.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn solo_silences_the_other_paths_with_a_ramp() {
    let (mut mixer, shared) = two_path_mixer((0.5, -0.25), 2);
    assert_eq!(render(&mut mixer, &shared, 16)[15], [1.0, -0.5, 0.0, 0.0]);
    shared.paths[1].set_solo(true);
    assert!(shared.any_solo());
    let out = render(&mut mixer, &shared, 600);
    assert!(out[0][0] > 0.99);
    assert_eq!(out[599], [0.5, -0.25, 0.0, 0.0]);
    assert!(largest_step(&out) < 0.5 / 100.0);
    // Soloing both is the same as soloing none.
    shared.paths[0].set_solo(true);
    assert_eq!(render(&mut mixer, &shared, 600)[599], [1.0, -0.5, 0.0, 0.0]);
    // A path fading out does not keep the others silent by its solo.
    shared.paths[0].set_solo(false);
    assert!(shared.remove_path(1));
    assert!(!shared.any_solo());
    let out = render(&mut mixer, &shared, 600);
    assert_eq!(out[599], [0.5, -0.25, 0.0, 0.0]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn path_mute_and_level_ramp_without_a_click() {
    let (mut mixer, shared) = two_path_mixer((0.8, 0.8), 2);
    let _adopted = render(&mut mixer, &shared, 16);
    shared.paths[1].set_mute(true);
    let muted = render_blocks(&mut mixer, &shared, 2);
    assert!(muted[0][0] > 1.59);
    assert_eq!(muted.last().unwrap()[0], 0.8);
    assert!(
        largest_step(&muted) < 0.8 / 100.0,
        "{}",
        largest_step(&muted)
    );

    shared.paths[1].set_mute(false);
    shared.paths[1].set_level_db(-6.0);
    let gain = 10.0f32.powf(-6.0 / 20.0);
    let back = render_blocks(&mut mixer, &shared, 2);
    assert!(largest_step(&back) < 0.8 / 100.0);
    assert_eq!(back.last().unwrap()[0], 0.8 + 0.8 * gain);
    // The path meters stay before the path level.
    assert_eq!(shared.paths[1].meters(), (0.8, 0.8));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_removed_path_fades_out_and_then_goes_inactive() {
    use super::super::path::PathState;
    let (mut mixer, shared) = two_path_mixer((0.8, 0.8), 2);
    let _adopted = render(&mut mixer, &shared, 16);
    assert!(shared.remove_path(0));
    assert_eq!(shared.paths[0].state(), PathState::FadingOut);
    assert!(!shared.remove_path(1), "the last active path stays");
    let out = render_blocks(&mut mixer, &shared, 2);
    assert!(out[0][0] > 1.59);
    assert_eq!(out.last().unwrap()[0], 0.8);
    assert!(largest_step(&out) < 0.8 / 100.0);
    assert_eq!(shared.paths[0].state(), PathState::Inactive);
    // A stalled fade (no block ran) is finished by the UI thread.
    assert!(!shared.remove_path(1));
    let added = shared.add_path().expect("slot 0 is free again");
    assert_eq!(added, 0);
    assert!(shared.remove_path(added));
    shared.service_paths();
    assert_eq!(shared.paths[added].state(), PathState::Inactive);
    // With a bridge running, the UI waits for the mixer, and only
    // finishes a fade that is overdue.
    shared.running.store(true, Ordering::Relaxed);
    let added = shared.add_path().unwrap();
    assert!(shared.remove_path(added));
    shared.service_paths();
    assert_eq!(shared.paths[added].state(), PathState::FadingOut);
    shared.paths[added].backdate_removal(std::time::Duration::from_secs(2));
    shared.service_paths();
    assert_eq!(shared.paths[added].state(), PathState::Inactive);
}

/// The release waits until the mixer parks the runtime.  The next
/// service frame destroys the slot on the UI thread.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_removed_path_releases_its_plugins_once_the_mixer_lets_go() {
    use super::super::path::PathState;
    let _main = super::super::shared::claim_main_thread();
    let alive = crate::plugins::tracked_slots_alive;
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    shared.running.store(true, Ordering::Relaxed);
    let added = shared.add_path().expect("a free slot");
    shared.paths[added].edit_chain(|chain| chain.insert_tracked_slot_for_test());
    render(&mut mixer, &shared, 64);
    assert_eq!(alive(), 1);

    assert!(shared.remove_path(added));
    for _ in 0..1_000 {
        if shared.paths[added].state() == PathState::Inactive {
            break;
        }
        render(&mut mixer, &shared, 64);
    }
    assert_eq!(shared.paths[added].state(), PathState::Inactive);
    // The block that ended the fade still holds the runtime.
    shared.service_paths();
    shared.service_plugins();
    assert_eq!(alive(), 1, "the release waits for the mixer");

    render(&mut mixer, &shared, 64);
    shared.service_plugins();
    assert_eq!(alive(), 0, "released on this thread");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_duplicate_starts_muted_and_copies_the_chain() {
    use super::super::gate::GateSettings;
    let _main = super::super::shared::claim_main_thread();
    let fake = crate::clap::tests::fake_plugin_for_test;
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    shared.set_routes([[false, true, false, false], [true, false, false, false]]);
    let gate = GateSettings {
        threshold_db: -50.0,
        ..GateSettings::default()
    };
    shared.set_gate(gate);
    shared.paths[0].set_level_db(-3.0);
    shared.paths[0].edit_chain(|chain| chain.insert_clap_for_test(fake(false)));
    let before = render(&mut mixer, &shared, 64);

    let copy = shared.duplicate_path(0).expect("a free slot");
    assert_eq!(copy, 1);
    let duplicate = &shared.paths[copy];
    assert!(duplicate.muted() && !duplicate.soloed());
    let mix = duplicate.mix();
    assert_eq!(mix.routes, shared.paths[0].mix().routes);
    assert_eq!(mix.gate, gate);
    assert_eq!(mix.level_db, -3.0);
    let plugins = duplicate.plugin_prefs();
    assert_eq!(plugins.len(), 1);
    assert_eq!(plugins, shared.paths[0].plugin_prefs());
    // Added muted: the sum does not move.
    let after = render(&mut mixer, &shared, 64);
    assert_eq!(after[63], before[63]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_new_path_stays_silent_until_its_plugins_open_then_fades_in() {
    use super::super::path::PathMix;
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    let _adopted = render(&mut mixer, &shared, 16);
    let bypassed = EqSettings {
        enabled: false,
        ..EqSettings::default()
    };
    let mix = PathMix {
        eqs: [bypassed, bypassed],
        ..PathMix::default()
    };
    let pending = crate::PluginPref {
        path: "missing.vst3".to_owned(),
        name: "Missing".to_owned(),
        ..crate::PluginPref::default()
    };
    shared.restore_path(1, &mix, &NamStack::default(), vec![pending]);
    assert!(shared.paths[1].chain_pending());
    let waiting = render(&mut mixer, &shared, 400);
    assert!(waiting.iter().all(|frame| *frame == [0.5, -0.25, 0.0, 0.0]));
    // The UI thread tries to open it (here it fails, so the effect is
    // left out): the path fades in instead of jumping.
    shared.paths[1].ensure_plugin_loaded(0);
    assert!(!shared.paths[1].chain_pending());
    let out = render(&mut mixer, &shared, 400);
    assert!(out[0][0] > 0.5 && out[0][0] < 0.51, "{:?}", out[0]);
    assert!(largest_step(&out) < 0.5 / 100.0);
    assert_eq!(out[399], [1.0, -0.5, 0.0, 0.0]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_calibration_click_reaches_the_clock_output_with_the_mix_ducked() {
    let (mut mixer, shared) = steady_mixer((0.25, 0.25));
    let click = super::super::calibration::click_waveform(48_000);
    shared.calibration.arm(&click, 48_000, 1, 1).expect("armed");

    // The mix ramps to silence first; the frame there is silent.
    mixer.prepare(64);
    let mut ducked = Vec::with_capacity(40 * 64);
    for _ in 0..40 {
        mixer.render(&shared, 64, |_, mapped| ducked.push(mapped.sample(0)));
    }
    // The duck is a ramp; by the end of it the clock output is silent.
    assert!(
        ducked[ducked.len() - 64..]
            .iter()
            .all(|sample| sample.abs() < 1e-6),
        "the mix did not reach silence before the measurement"
    );

    // The input now captures the settle window; the click may play.
    for _ in 0..4_000 {
        shared.calibration.capture_frame(0.0, 0.0);
    }
    let mut played = Vec::with_capacity(40 * 64);
    for _ in 0..40 {
        mixer.render(&shared, 64, |_, mapped| played.push(mapped.sample(0)));
    }
    assert_eq!(&played[..click.len()], click.as_slice());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_calibration_click_leaves_on_the_channels_the_clock_map_plays() {
    use super::super::output_map::{ChannelMap, PathMapSettings};

    let shared = Shared::new(48_000);
    shared.set_source_rate(48_000);
    shared.set_bridge_buffer(BufferMode::Fixed, 100.0);
    shared.set_mix(false, false, [true, true], [true, true], false);
    let bypassed = EqSettings {
        enabled: false,
        ..EqSettings::default()
    };
    shared.set_eq(EqSlot::Pre, bypassed);
    shared.set_eq(EqSlot::Post, bypassed);
    // The clock map plays the mix on channels 3 and 4 (0-based), not 0/1.
    shared.clock_output.set(&OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap {
            left: 1 << 3,
            right: 1 << 4,
        }),
        ..OutputDeviceSettings::default()
    });
    for _ in 0..5_000 {
        shared.push_frame(0.25, 0.25);
    }
    let mut mixer = OutputMixer::new(48_000, 6);
    let click = super::super::calibration::click_waveform(48_000);
    shared.calibration.arm(&click, 48_000, 1, 1).expect("armed");

    mixer.prepare(64);
    let mut ducked: Vec<[f32; 6]> = Vec::with_capacity(40 * 64);
    for _ in 0..40 {
        mixer.render(&shared, 64, |_, mapped| {
            ducked.push(std::array::from_fn(|channel| mapped.sample(channel)));
        });
    }
    assert!(
        ducked[ducked.len() - 64..]
            .iter()
            .all(|frame| frame.iter().all(|sample| sample.abs() < 1e-6)),
        "the mapped mix did not reach silence"
    );

    for _ in 0..4_000 {
        shared.calibration.capture_frame(0.0, 0.0);
    }
    let mut played: Vec<[f32; 6]> = Vec::with_capacity(40 * 64);
    for _ in 0..40 {
        mixer.render(&shared, 64, |_, mapped| {
            played.push(std::array::from_fn(|channel| mapped.sample(channel)));
        });
    }
    for (index, expected) in click.iter().enumerate() {
        assert_eq!(played[index][3], *expected, "left at frame {index}");
        assert_eq!(played[index][4], *expected, "right at frame {index}");
        for untouched in [0, 1, 2, 5] {
            assert_eq!(
                played[index][untouched], 0.0,
                "channel {untouched} at frame {index}"
            );
        }
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_calibration_click_on_a_mono_output_uses_its_only_channel() {
    let shared = Shared::new(48_000);
    shared.set_source_rate(48_000);
    shared.set_bridge_buffer(BufferMode::Fixed, 100.0);
    shared.set_mix(false, false, [true, true], [true, true], false);
    let bypassed = EqSettings {
        enabled: false,
        ..EqSettings::default()
    };
    shared.set_eq(EqSlot::Pre, bypassed);
    shared.set_eq(EqSlot::Post, bypassed);
    for _ in 0..5_000 {
        shared.push_frame(0.25, 0.25);
    }
    let mut mixer = OutputMixer::new(48_000, 1);
    let click = super::super::calibration::click_waveform(48_000);
    shared.calibration.arm(&click, 48_000, 1, 1).expect("armed");

    mixer.prepare(64);
    for _ in 0..40 {
        mixer.render(&shared, 64, |_, _| {});
    }
    for _ in 0..4_000 {
        shared.calibration.capture_frame(0.0, 0.0);
    }
    let mut played = Vec::with_capacity(40 * 64);
    for _ in 0..40 {
        mixer.render(&shared, 64, |_, mapped| {
            played.push((mapped.sample(0), mapped.sample(1)));
        });
    }
    for (index, expected) in click.iter().enumerate() {
        assert_eq!(played[index].0, *expected, "channel 0 at frame {index}");
        // The device has one channel; the next one reads silence.
        assert_eq!(played[index].1, 0.0, "extra channel at frame {index}");
    }
}

/// The file the recorder closed, as interleaved f32.  IEEE float (format 3)
/// and extensible float are both accepted.  Other chunks are skipped.
pub fn read_f32_wav(path: &std::path::Path) -> Vec<f32> {
    let bytes =
        std::fs::read(path).unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
    assert!(bytes.len() >= 12, "wav header is short");
    assert_eq!(&bytes[0..4], b"RIFF", "not a RIFF file");
    assert_eq!(&bytes[8..12], b"WAVE", "not a WAVE file");
    let mut offset = 12usize;
    let mut format = None;
    let mut bits = 0u16;
    let mut data: Option<&[u8]> = None;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let start = offset + 8;
        let end = start + size;
        assert!(end <= bytes.len(), "chunk {id:?} overruns the file");
        if id == b"fmt " {
            assert!(size >= 16, "fmt chunk is short");
            format = Some(u16::from_le_bytes(
                bytes[start..start + 2].try_into().unwrap(),
            ));
            bits = u16::from_le_bytes(bytes[start + 14..start + 16].try_into().unwrap());
        } else if id == b"data" {
            data = Some(&bytes[start..end]);
        }
        offset = end + (size & 1);
    }
    let format = format.expect("wav has no fmt chunk");
    let data = data.expect("wav has no data chunk");
    assert_eq!(bits, 32, "recording is 32-bit float, got {bits} bits");
    assert!(
        format == 3 || format == 0xFFFE,
        "recording format {format} is not IEEE float"
    );
    assert_eq!(
        data.len() % 4,
        0,
        "float data is not a whole number of samples"
    );
    data.chunks_exact(4)
        .map(|chunk| f32::from_le_bytes(chunk.try_into().unwrap()))
        .collect()
}

pub fn wait_for_phase(
    recorder: &super::super::record::Recorder,
    ready: impl Fn(&RecordPhase) -> bool,
) -> super::super::record::RecordStatus {
    let start = std::time::Instant::now();
    loop {
        let status = recorder.status();
        if ready(&status.phase) || matches!(&status.phase, RecordPhase::Failed) {
            return status;
        }
        if start.elapsed() >= std::time::Duration::from_secs(2) {
            panic!(
                "recording did not reach the expected phase within 2s ({} frames, error: {})",
                status.frames,
                status.error.clone().unwrap_or_else(|| "none".to_owned())
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

pub fn wait_until_recording(recorder: &super::super::record::Recorder) {
    let status = wait_for_phase(recorder, |phase| matches!(phase, RecordPhase::Recording));
    assert!(
        matches!(&status.phase, RecordPhase::Recording),
        "recording did not start: {}",
        status.error.unwrap_or_else(|| "no error".to_owned())
    );
}

pub fn wait_until_idle(
    recorder: &super::super::record::Recorder,
) -> super::super::record::RecordStatus {
    let status = wait_for_phase(recorder, |phase| matches!(phase, RecordPhase::Idle));
    assert!(
        matches!(&status.phase, RecordPhase::Idle),
        "recording failed: {}",
        status.error.unwrap_or_else(|| "no error".to_owned())
    );
    status
}

pub fn recording_file(name: &str) -> std::path::PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("rigwerk-{name}-{}-{nanos}.wav", std::process::id()))
}

pub fn sample_bits(samples: &[f32]) -> Vec<u32> {
    samples.iter().map(|sample| sample.to_bits()).collect()
}

/// The wav is the device frame after the safety limiter, not the pre-limiter
/// master sum the scope sees.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn recording_keeps_the_limited_device_frame() {
    let (mut mixer, shared) = steady_mixer((1.0, -1.0));
    let channels = 2usize;
    let rate = 48_000u32;
    shared.set_output(rate, 64, crate::OutputMode::Standard, "test");
    mixer.publish_device_channels(&shared);
    assert_eq!(shared.clock_output.channels() as usize, channels);
    let path = recording_file("limited");
    assert!(
        shared.recorder.arm(
            path.clone(),
            rate,
            channels,
            RecordSource::Clock,
            None,
            TakeStart::Now
        ),
        "arming the clock endpoint"
    );
    wait_until_recording(&shared.recorder);

    let frames = 64;
    mixer.prepare(frames);
    let mut written = Vec::with_capacity(frames * channels);
    mixer.render(&shared, frames, |_, mapped| {
        if channels > 0 {
            push_device_frame(&shared.recorder, RecordSource::Clock, mapped, channels);
        }
        for channel in 0..channels {
            written.push(mapped.sample(channel));
        }
    });
    let ceiling = crate::safety_ceiling_linear();
    // The master meters are the sum before the device limiter.  Full scale
    // there, the ceiling on the frame that was pushed.
    assert_eq!(f32::from_bits(shared.out_l.load(Ordering::Relaxed)), 1.0);
    assert_eq!(f32::from_bits(shared.out_r.load(Ordering::Relaxed)), 1.0);
    assert!(shared.clock_output.reduction_db() > 0.0);
    assert!(written.iter().all(|sample| sample.abs() <= ceiling));
    assert!(written.iter().any(|sample| sample.abs() == ceiling));
    assert!(written
        .iter()
        .any(|sample| (sample.abs() - 1.0).abs() > 1.0e-3));

    shared.recorder.disarm();
    let _status = wait_until_idle(&shared.recorder);
    let samples = read_f32_wav(&path);
    assert_eq!(sample_bits(&samples), sample_bits(&written));
    let _ = std::fs::remove_file(&path);
}

/// Input frames, silent but for a pulse every 50th whose height counts
/// up, so a pulse's position and height say which input frame it was.
pub fn pulse_input(shared: &Shared, frames: usize) -> Vec<f32> {
    let mut pushed = Vec::with_capacity(frames);
    for index in 0..frames {
        let sample = if index % 50 == 7 {
            0.001 * (index / 50 + 1) as f32
        } else {
            0.0
        };
        shared.push_frame(sample, -sample);
        pushed.push(sample);
    }
    pushed
}

/// `(frame, value)` of every non-zero sample on `channel`.
pub fn pulses(samples: &[f32], channels: usize, channel: usize) -> Vec<(usize, f32)> {
    samples
        .chunks_exact(channels)
        .enumerate()
        .filter(|(_, frame)| frame[channel] != 0.0)
        .map(|(index, frame)| (index, frame[channel]))
        .collect()
}

/// Armed mid-stream, the take and the dry take hold the same frames: the
/// same count, and every pulse on the same frame of both.  The dry take is
/// the input frame before the input gain.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_dry_take_lines_up_with_the_clock_take() {
    use super::super::record::{DryInput, DryTake};

    let (mut mixer, shared) = steady_mixer((0.0, 0.0));
    shared.set_output(48_000, 64, crate::OutputMode::Standard, "test");
    mixer.publish_device_channels(&shared);
    // Drain the steady silence down to the bridge buffer.
    let frames = 64;
    mixer.prepare(frames);
    let pushed = pulse_input(&shared, 4_000);
    let render = |mixer: &mut OutputMixer| {
        mixer.render(&shared, frames, |_, mapped| {
            push_device_frame(&shared.recorder, RecordSource::Clock, mapped, 2);
        });
    };
    for _ in 0..80 {
        render(&mut mixer);
    }
    let path = recording_file("dry-clock");
    let dry_path = recording_file("dry-clock dry");
    let dry = DryTake {
        path: dry_path.clone(),
        input: DryInput::Both,
    };
    assert!(shared.recorder.arm(
        path.clone(),
        48_000,
        2,
        RecordSource::Clock,
        Some(dry),
        TakeStart::Now
    ));
    wait_until_recording(&shared.recorder);
    for _ in 0..50 {
        render(&mut mixer);
    }
    shared.recorder.disarm();
    let status = wait_until_idle(&shared.recorder);
    assert_eq!(status.dry_path, Some(dry_path.display().to_string()));

    let take = read_f32_wav(&path);
    let dry = read_f32_wav(&dry_path);
    assert_eq!(take.len(), dry.len(), "the same number of frames");
    let dry_pulses = pulses(&dry, 2, 0);
    assert!(dry_pulses.len() >= 40, "{} pulses", dry_pulses.len());
    // The dry take is that input frame, before the input gain.
    let heights: Vec<f32> = pushed.iter().copied().filter(|v| *v != 0.0).collect();
    let first = heights
        .iter()
        .position(|height| *height == dry_pulses[0].1)
        .expect("a pushed pulse");
    for (pulse, height) in dry_pulses.iter().zip(&heights[first..]) {
        assert_eq!(pulse.1, *height);
    }
    assert_eq!(
        pulses(&dry, 2, 1),
        dry_pulses
            .iter()
            .map(|(index, value)| (*index, -value))
            .collect::<Vec<_>>()
    );
    // A dry path with no latency plays each pulse on the frame it came in.
    let take_frames: Vec<usize> = pulses(&take, 2, 0).iter().map(|p| p.0).collect();
    let dry_frames: Vec<usize> = dry_pulses.iter().map(|p| p.0).collect();
    assert_eq!(take_frames, dry_frames);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&dry_path);
}

/// Direct mode hands the input over in the same cycle; a mono dry take of
/// In 2 keeps only the right side.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_direct_dry_take_of_in_2_is_mono() {
    use super::super::record::{DryInput, DryTake};

    let (mut mixer, shared) = steady_mixer((0.0, 0.0));
    shared.direct.store(true, Ordering::Relaxed);
    shared.set_output(48_000, 64, crate::OutputMode::Standard, "test");
    mixer.publish_device_channels(&shared);
    let path = recording_file("dry-direct");
    let dry_path = recording_file("dry-direct dry");
    let dry = DryTake {
        path: dry_path.clone(),
        input: DryInput::In2,
    };
    assert!(shared.recorder.arm(
        path.clone(),
        48_000,
        2,
        RecordSource::Clock,
        Some(dry),
        TakeStart::Now
    ));
    wait_until_recording(&shared.recorder);
    let frames = 64;
    mixer.prepare(frames);
    let left: Vec<f32> = (0..frames).map(|index| index as f32 * 0.001).collect();
    let right: Vec<f32> = left.iter().map(|value| -value).collect();
    for _ in 0..4 {
        mixer.render_direct_devices(&shared, &left, &right, |device, _, mapped| {
            if device == 0 {
                push_device_frame(&shared.recorder, RecordSource::Clock, mapped, 2);
            }
        });
    }
    shared.recorder.disarm();
    let _status = wait_until_idle(&shared.recorder);
    let take = read_f32_wav(&path);
    let dry = read_f32_wav(&dry_path);
    assert_eq!(take.len(), frames * 4 * 2);
    assert_eq!(dry.len(), frames * 4);
    for block in dry.chunks_exact(frames) {
        assert_eq!(sample_bits(block), sample_bits(&right));
    }
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&dry_path);
}

/// The dry file stays at the input level.  The paths hear the input gain.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_input_gain_scales_the_paths_and_not_the_dry_take() {
    use super::super::record::{DryInput, DryTake};

    let (mut mixer, shared) = steady_mixer((0.0, 0.0));
    shared.input_gain.store(2.0f32.to_bits(), Ordering::Relaxed);
    shared.direct.store(true, Ordering::Relaxed);
    shared.set_output(48_000, 64, crate::OutputMode::Standard, "test");
    mixer.publish_device_channels(&shared);
    let path = recording_file("dry-gain");
    let dry_path = recording_file("dry-gain dry");
    assert!(shared.recorder.arm(
        path.clone(),
        48_000,
        2,
        RecordSource::Clock,
        Some(DryTake {
            path: dry_path.clone(),
            input: DryInput::Both,
        }),
        TakeStart::Now
    ));
    wait_until_recording(&shared.recorder);
    let frames = 32;
    mixer.prepare(frames);
    let left = vec![0.25f32; frames];
    let right = vec![-0.125f32; frames];
    let mut heard = Vec::new();
    mixer.render_direct_taps(&shared, &left, &right, |index, frame| {
        if index == frames - 1 {
            heard = frame.to_vec();
        }
    });
    // The direct writer is a separate call: record one more block.
    mixer.render_direct_devices(&shared, &left, &right, |device, _, mapped| {
        if device == 0 {
            push_device_frame(&shared.recorder, RecordSource::Clock, mapped, 2);
        }
    });
    shared.recorder.disarm();
    let _status = wait_until_idle(&shared.recorder);
    let dry = read_f32_wav(&dry_path);
    let block = &dry[dry.len() - frames * 2..];
    for pair in block.chunks_exact(2) {
        assert_eq!(pair, [0.25, -0.125]);
    }
    assert!(
        (heard[0] - 0.5).abs() < 1.0e-5 && (heard[1] + 0.25).abs() < 1.0e-5,
        "the paths should hear the gain once, got {heard:?}"
    );
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&dry_path);
}

/// Clock pushes while an extra output endpoint is armed stay out of the file.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn recording_a_extra_output_source_ignores_clock_frames() {
    let shared = Shared::new(48_000);
    shared.extra_outputs[0].set_channels(2);
    shared.extra_output_bus(0).set_playback_rate(48_000);
    let path = recording_file("extra output");
    assert!(shared.recorder.arm(
        path.clone(),
        48_000,
        2,
        RecordSource::ExtraOutput(0),
        None,
        TakeStart::Now
    ));
    wait_until_recording(&shared.recorder);

    let clock = DeviceFrame::from_lanes(&[0.9, -0.9], 2);
    let extra_output = DeviceFrame::from_lanes(&[0.25, -0.5], 2);
    let frames = 8;
    for _ in 0..frames {
        push_device_frame(&shared.recorder, RecordSource::Clock, &clock, 2);
        push_device_frame(
            &shared.recorder,
            RecordSource::ExtraOutput(0),
            &extra_output,
            2,
        );
        // Another extra output slot is a different endpoint.
        push_device_frame(&shared.recorder, RecordSource::ExtraOutput(1), &clock, 2);
    }

    shared.recorder.disarm();
    let _status = wait_until_idle(&shared.recorder);
    let samples = read_f32_wav(&path);
    let mut expected = Vec::with_capacity(frames * 2);
    for _ in 0..frames {
        expected.extend_from_slice(&[0.25, -0.5]);
    }
    assert_eq!(sample_bits(&samples), sample_bits(&expected));
    assert!(samples.iter().all(|sample| sample.abs() != 0.9));
    let _ = std::fs::remove_file(&path);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_published_beat_keeps_the_rhythm_that_is_playing() {
    use crate::ClickRhythm;

    let (_, shared) = steady_mixer((0.0, 0.0));
    let mut mixer = OutputMixer::new(48_000, 2);
    shared.direct.store(true, Ordering::Relaxed);
    arm_click(&shared);
    let silence = |mixer: &mut OutputMixer, frames: usize| {
        // The scratch is sized before the callback, as the backends do.
        mixer.prepare(frames);
        let input = vec![0.0f32; frames];
        mixer.render_direct_devices(&shared, &input, &input, |_, _, _| {});
    };
    silence(&mut mixer, 64);
    assert_eq!(shared.metronome_beat().0, 1);
    assert_eq!(shared.metronome_beat().1, ClickRhythm::FourFour as u8);
    shared
        .metronome_rhythm
        .store(ClickRhythm::ThreeFour as u8, Ordering::Relaxed);
    silence(&mut mixer, 64);
    assert_eq!(
        shared.metronome_beat().0,
        1,
        "the beat in progress stays beat 1"
    );
    assert_eq!(
        shared.metronome_beat().1,
        ClickRhythm::FourFour as u8,
        "the strip still names the bar that beat belongs to"
    );
    // One more click: 120 BPM at 48 kHz is 24_000 samples, and about 128
    // of this beat are already behind us.
    silence(&mut mixer, 24_000);
    assert_eq!(
        shared.metronome_beat().0,
        1,
        "the new bar starts on the one"
    );
    assert_eq!(shared.metronome_beat().1, ClickRhythm::ThreeFour as u8);
}

pub fn arm_click(shared: &Shared) {
    shared.metronome_running.store(true, Ordering::Relaxed);
    shared
        .metronome_bpm
        .store(120.0f32.to_bits(), Ordering::Relaxed);
    shared
        .metronome_rhythm
        .store(crate::ClickRhythm::FourFour as u8, Ordering::Relaxed);
    shared
        .metronome_gain
        .store(crate::click_level_gain(0.0).to_bits(), Ordering::Relaxed);
}

pub fn extra_output_plan() -> super::super::shared::ExtraOutputPlan {
    use super::super::shared::{ExtraOutputLink, ExtraOutputPlan};
    let mut plan = ExtraOutputPlan {
        count: 1,
        ..ExtraOutputPlan::default()
    };
    plan.slots[0] = ExtraOutputLink {
        device_id: "test:extra-output".to_owned(),
        ..ExtraOutputLink::default()
    };
    plan
}

pub fn direct_pair(
    clock_mask: u8,
    extra_output: OutputDeviceSettings,
    running: bool,
) -> (Vec<Vec<f32>>, Vec<Vec<f32>>) {
    let (_, shared) = steady_mixer((0.4, -0.2));
    let mut mixer = OutputMixer::new(48_000, 4);
    shared.clock_output.set(&OutputDeviceSettings {
        unused: UnusedChannels::Silent,
        click_mask: clock_mask,
        ..OutputDeviceSettings::default()
    });
    shared.direct.store(true, Ordering::Relaxed);
    shared.set_extra_outputs(&[extra_output], &extra_output_plan(), &[]);
    if running {
        arm_click(&shared);
    }
    let frames = 64;
    // Fixed rows, written by index: the write closure runs inside the
    // allocation guard.
    mixer.prepare(frames);
    let mut clock = [[0.0f32; 4]; 64];
    let mut followed = [[0.0f32; 4]; 64];
    let rendered = std::cell::Cell::new(0usize);
    mixer.render_direct_devices(&shared, &[0.4; 64], &[-0.2; 64], |device, index, mapped| {
        rendered.set(rendered.get().max(index + 1));
        let count = if device == 0 { 4 } else { 2 };
        let mut frame = [0.0f32; 4];
        for (channel, sample) in frame.iter_mut().enumerate().take(count) {
            *sample = mapped.sample(channel);
        }
        if device == 0 {
            clock[index] = frame;
        } else {
            followed[index] = frame;
        }
    });
    assert_eq!(rendered.get(), frames);
    let clock: Vec<Vec<f32>> = clock.iter().map(|frame| frame[..4].to_vec()).collect();
    let followed: Vec<Vec<f32>> = followed.iter().map(|frame| frame[..2].to_vec()).collect();
    (clock, followed)
}

pub fn bits_of(frames: &[Vec<f32>]) -> Vec<Vec<u32>> {
    frames
        .iter()
        .map(|frame| frame.iter().map(|sample| sample.to_bits()).collect())
        .collect()
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_clock_mask_does_not_tick_on_the_extra_output() {
    let extra_output = OutputDeviceSettings {
        click_mask: 0,
        ..OutputDeviceSettings::default()
    };
    let (clock, followed) = direct_pair(0b1100, extra_output, true);
    let (quiet_clock, quiet_followed) = direct_pair(0b1100, extra_output, false);
    assert_eq!(bits_of(&followed), bits_of(&quiet_followed));
    assert_eq!(
        bits_of(
            &clock
                .iter()
                .map(|frame| frame[..2].to_vec())
                .collect::<Vec<_>>()
        ),
        bits_of(
            &quiet_clock
                .iter()
                .map(|frame| frame[..2].to_vec())
                .collect::<Vec<_>>()
        )
    );
    assert!(
        clock
            .iter()
            .zip(&quiet_clock)
            .any(|(frame, quiet)| frame[2].to_bits() != quiet[2].to_bits()),
        "the masked clock channel should carry the tick"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_extra_output_mask_ticks_there_and_not_on_the_clock() {
    let extra_output = OutputDeviceSettings {
        click_mask: 0b0001,
        ..OutputDeviceSettings::default()
    };
    let (clock, followed) = direct_pair(0, extra_output, true);
    let (quiet_clock, quiet_followed) = direct_pair(0, extra_output, false);
    assert_eq!(bits_of(&clock), bits_of(&quiet_clock));
    assert!(
        followed
            .iter()
            .zip(&quiet_followed)
            .any(|(frame, quiet)| frame[0].to_bits() != quiet[0].to_bits()),
        "the masked extra output channel should carry the tick"
    );

    // The ring path writes the same sample into the extra output frame.
    let run = |running: bool| {
        let (mut mixer, shared) = two_path_mixer((0.4, -0.2), 2);
        shared.clock_output.set(&OutputDeviceSettings {
            click_mask: 0,
            ..OutputDeviceSettings::default()
        });
        let extra_output = OutputDeviceSettings {
            unused: UnusedChannels::Silent,
            click_mask: 0b0100,
            ..OutputDeviceSettings::default()
        };
        shared.set_extra_outputs(
            &[extra_output],
            &extra_output_plan(),
            &[(BufferMode::Fixed, 10.0)],
        );
        let bus = shared.extra_output_bus(0);
        bus.set_device_channels(4);
        bus.reset_playback();
        shared
            .extra_output_ring_active(0)
            .store(true, Ordering::Relaxed);
        if running {
            arm_click(&shared);
        }
        let clock = device_frames(&mut mixer, &shared, 2, 64);
        let mut popped = Vec::new();
        let mut frame = [0.0; crate::ring::RING_LANES];
        while bus.pop_frame(&mut frame) {
            popped.push(frame[..4].to_vec());
        }
        (clock, popped)
    };
    let (clock, followed) = run(true);
    let (quiet_clock, quiet_followed) = run(false);
    assert_eq!(bits_of(&clock), bits_of(&quiet_clock));
    assert_eq!(followed.len(), 64);
    assert!(
        followed
            .iter()
            .zip(&quiet_followed)
            .any(|(frame, quiet)| frame[2].to_bits() != quiet[2].to_bits()),
        "the ring frame should carry the tick on the masked channel"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn master_mute_and_a_path_mute_leave_the_tick() {
    let tick_device = OutputDeviceSettings {
        unused: UnusedChannels::Silent,
        click_mask: 0b0100,
        ..OutputDeviceSettings::default()
    };
    let run = |master: bool, path: bool| {
        let (_, shared) = steady_mixer((0.4, -0.2));
        let mut mixer = OutputMixer::new(48_000, 4);
        shared.clock_output.set(&tick_device);
        if master {
            shared.mute.store(true, Ordering::Relaxed);
        }
        if path {
            shared.paths[0].set_mute(true);
        }
        arm_click(&shared);
        let frames = device_frames(&mut mixer, &shared, 4, 64);
        let music_silent = frames
            .iter()
            .all(|frame| frame[0] == 0.0 && frame[1] == 0.0);
        let ticked = frames.iter().any(|frame| frame[2] != 0.0);
        let master_peak = f32::from_bits(shared.out_l.load(Ordering::Relaxed));
        (music_silent, ticked, master_peak)
    };
    let (silent, ticked, peak) = run(true, false);
    assert!(silent, "master mute silences the music");
    assert!(ticked, "the tick stays");
    assert_eq!(
        peak, 0.0,
        "the master meter is the path sum, before the tick"
    );
    let (silent, ticked, peak) = run(false, true);
    assert!(silent, "a path mute silences the music");
    assert!(ticked, "the tick stays");
    assert_eq!(peak, 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn device_mute_on_the_clock_does_not_mute_the_extra_output_tick() {
    let clock = OutputDeviceSettings {
        unused: UnusedChannels::Silent,
        click_mask: 0b0100,
        ..OutputDeviceSettings::default()
    };
    // Channel 2 of a stereo extra output is past its width, so the tick-only
    // lane is channel 1 (bit 1), with the music kept on channel 0.
    let extra_output = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap {
            left: 0b0001,
            right: 0,
        }),
        unused: UnusedChannels::Silent,
        click_mask: 0b0010,
        ..OutputDeviceSettings::default()
    };
    let (_, shared) = steady_mixer((0.4, -0.2));
    let mut mixer = OutputMixer::new(48_000, 4);
    shared.clock_output.set(&clock);
    shared.direct.store(true, Ordering::Relaxed);
    shared.set_extra_outputs(&[extra_output], &extra_output_plan(), &[]);
    arm_click(&shared);
    mixer.prepare(400);
    // Adopt the unmuted devices and start the voice.
    mixer.render_direct_devices(&shared, &[0.4; 64], &[-0.2; 64], |_, _, _| {});
    shared.clock_output.set(&OutputDeviceSettings {
        mute: true,
        ..clock
    });
    let mut clock_tick = Vec::with_capacity(400);
    let mut extra_output_tick = Vec::with_capacity(400);
    mixer.render_direct_devices(&shared, &[0.4; 400], &[-0.2; 400], |device, _, mapped| {
        if device == 0 {
            clock_tick.push(mapped.sample(2));
        } else {
            extra_output_tick.push(mapped.sample(1));
        }
    });
    assert!(clock_tick.len() > 289);
    assert!(
        clock_tick[..32].iter().any(|sample| *sample != 0.0),
        "the mute ramp is not a cut"
    );
    // 1/288 is not exact in f32, so the ramp lands on 0 one sample past the
    // nominal length.  The voice is still inside its envelope after that.
    assert!(
        clock_tick[289..].iter().all(|sample| *sample == 0.0),
        "the clock tick has ramped out"
    );
    assert!(
        extra_output_tick[289..].iter().any(|sample| *sample != 0.0),
        "the other device keeps ticking"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_armed_measurement_ducks_the_tick_on_every_device() {
    fn capture(running: bool) -> (Vec<Vec<f32>>, Vec<Vec<f32>>) {
        let (_, shared) = steady_mixer((0.25, 0.25));
        let mut mixer = OutputMixer::new(48_000, 2);
        let masked = OutputDeviceSettings {
            click_mask: 0b0001,
            ..OutputDeviceSettings::default()
        };
        shared.clock_output.set(&masked);
        shared.direct.store(true, Ordering::Relaxed);
        shared.set_extra_outputs(&[masked], &extra_output_plan(), &[]);
        if running {
            arm_click(&shared);
        }
        let click = super::super::calibration::click_waveform(48_000);
        shared.calibration.arm(&click, 48_000, 1, 1).expect("armed");
        // Sized up front and written by index: the write closure runs
        // inside the allocation guard.
        let mut clock = [[0.0f32; 2]; 80 * 64];
        let mut followed = [[0.0f32; 2]; 80 * 64];
        mixer.prepare(64);
        let mut written = 0usize;
        let mut take = |mixer: &mut OutputMixer| {
            let offset = written * 64;
            mixer.render_direct_devices(
                &shared,
                &[0.25; 64],
                &[0.25; 64],
                |device, index, mapped| {
                    let frame = [mapped.sample(0), mapped.sample(1)];
                    if device == 0 {
                        clock[offset + index] = frame;
                    } else {
                        followed[offset + index] = frame;
                    }
                },
            );
            written += 1;
        };
        for _ in 0..40 {
            take(&mut mixer);
        }
        for _ in 0..4_000 {
            shared.calibration.capture_frame(0.0, 0.0);
        }
        for _ in 0..40 {
            take(&mut mixer);
        }
        let clock: Vec<Vec<f32>> = clock.iter().map(|frame| frame.to_vec()).collect();
        let followed: Vec<Vec<f32>> = followed.iter().map(|frame| frame.to_vec()).collect();
        (clock, followed)
    }
    let (clock, followed) = capture(true);
    let (quiet_clock, quiet_followed) = capture(false);
    assert_eq!(bits_of(&clock), bits_of(&quiet_clock));
    assert_eq!(bits_of(&followed), bits_of(&quiet_followed));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_measurement_fades_a_sounding_tick_instead_of_cutting_it() {
    // Channel 2 carries only the tick, so the calibration click (on the
    // mapped pair) and the music stay off it.
    fn tick_lane(arm: bool) -> Vec<f32> {
        let (_, shared) = steady_mixer((0.25, 0.25));
        let mut mixer = OutputMixer::new(48_000, 4);
        shared.clock_output.set(&OutputDeviceSettings {
            unused: UnusedChannels::Silent,
            click_mask: 0b0100,
            ..OutputDeviceSettings::default()
        });
        shared.direct.store(true, Ordering::Relaxed);
        arm_click(&shared);
        // Sized up front: the write closure runs inside the allocation guard.
        let mut lane = Vec::with_capacity(9 * 64);
        mixer.prepare(64);
        let take = |mixer: &mut OutputMixer, lane: &mut Vec<f32>| {
            mixer.render_direct_devices(&shared, &[0.25; 64], &[0.25; 64], |device, _, mapped| {
                if device == 0 {
                    lane.push(mapped.sample(2));
                }
            });
        };
        // The accent fires on the first sample and is still loud at 64.
        take(&mut mixer, &mut lane);
        if arm {
            let click = super::super::calibration::click_waveform(48_000);
            shared.calibration.arm(&click, 48_000, 1, 1).expect("armed");
        }
        for _ in 0..8 {
            take(&mut mixer, &mut lane);
        }
        lane
    }
    let ducked = tick_lane(true);
    let plain = tick_lane(false);
    assert_eq!(
        bits_of(&[ducked[..64].to_vec()]),
        bits_of(&[plain[..64].to_vec()])
    );
    // The tick is the plain tick times a gain that falls from 1 to 0
    // without a jump: no step at the block boundary.
    let ramp = (CONTROL_RAMP_SECONDS * 48_000.0) as usize;
    let mut last = 1.0f32;
    for index in 64..64 + ramp + 2 {
        if plain[index].abs() < 1.0e-3 {
            continue;
        }
        let gain = ducked[index] / plain[index];
        assert!(
            (-1.0e-4..=last + 1.0e-4).contains(&gain),
            "sample {index}: gain {gain} after {last}"
        );
        if index == 64 {
            assert!(gain > 0.99, "the first ducked sample is not cut: {gain}");
        }
        last = gain;
    }
    assert!(
        ducked[64 + ramp + 2..].iter().all(|sample| *sample == 0.0),
        "the tick is silent once the ramp ends"
    );
}

/// Path 0 is trimmed −5 ms, so a dry path waits 240 frames and the
/// tick waits in that extra output's click line.
pub fn trimmed_tick_extra_output(channel_bit: u8) -> OutputDeviceSettings {
    let mut extra_output = OutputDeviceSettings {
        path_map: PathMapSettings::first(ChannelMap {
            left: 0b0001,
            right: 0,
        }),
        unused: UnusedChannels::Silent,
        click_mask: channel_bit,
        ..OutputDeviceSettings::default()
    };
    extra_output.path_map[0].trim_ms = -5.0;
    extra_output
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_measurement_ducks_a_tick_already_waiting_in_the_alignment_delay() {
    fn extra_output_tick(arm: bool) -> Vec<f32> {
        let (_, shared) = steady_mixer((0.25, 0.25));
        let mut mixer = OutputMixer::new(48_000, 2);
        shared.direct.store(true, Ordering::Relaxed);
        shared.set_extra_outputs(
            &[trimmed_tick_extra_output(0b0010)],
            &extra_output_plan(),
            &[],
        );
        arm_click(&shared);
        // Sized up front: the write closure runs inside the allocation guard.
        let mut lane = Vec::with_capacity(13 * 64);
        mixer.prepare(64);
        let take = |mixer: &mut OutputMixer, lane: &mut Vec<f32>| {
            mixer.render_direct_devices(&shared, &[0.25; 64], &[0.25; 64], |device, _, mapped| {
                if device == 1 {
                    lane.push(mapped.sample(1));
                }
            });
        };
        // The accent fires on the first sample and is queued for 240 frames.
        take(&mut mixer, &mut lane);
        if arm {
            let click = super::super::calibration::click_waveform(48_000);
            shared.calibration.arm(&click, 48_000, 1, 1).expect("armed");
        }
        for _ in 0..12 {
            take(&mut mixer, &mut lane);
        }
        lane
    }
    let ducked = extra_output_tick(true);
    let plain = extra_output_tick(false);
    assert!(
        plain[..241].iter().all(|sample| *sample == 0.0) && plain[241] != 0.0,
        "the tick waits the dry delay (its first sample is sin 0): {:?}",
        &plain[236..246]
    );
    // The queued accent comes out while the duck is already pulling the
    // tick down: it is scaled by at most that ramp, not played at full level.
    let ramp = (CONTROL_RAMP_SECONDS * 48_000.0) as usize;
    for index in 240..64 + ramp + 2 {
        if plain[index].abs() < 1.0e-3 {
            continue;
        }
        let gain = ducked[index] / plain[index];
        let duck = (1.0 - (index - 64) as f32 / ramp as f32).max(0.0);
        assert!(
            (-1.0e-4..=duck + 1.0e-3).contains(&gain),
            "sample {index}: gain {gain} over the duck {duck}"
        );
    }
    assert!(
        ducked[64 + ramp + 2..].iter().all(|sample| *sample == 0.0),
        "nothing queued plays into the measurement"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_extra_output_that_resumes_feeding_does_not_play_stale_ticks() {
    // Extra output blocks: fed or not, per block.  The click lane of the last
    // block (fed in both runs) must not depend on what the first queued.
    fn last_block(first_fed: bool) -> Vec<u32> {
        let (mut mixer, shared) = two_path_mixer((0.4, -0.2), 2);
        shared.clock_output.set(&OutputDeviceSettings {
            click_mask: 0,
            ..OutputDeviceSettings::default()
        });
        shared.set_extra_outputs(
            &[trimmed_tick_extra_output(0b0010)],
            &extra_output_plan(),
            &[(BufferMode::Fixed, 10.0)],
        );
        let bus = shared.extra_output_bus(0);
        bus.set_device_channels(2);
        bus.reset_playback();
        arm_click(&shared);
        let mut frame = [0.0; crate::ring::RING_LANES];
        let mut block = |fed: bool| {
            shared
                .extra_output_ring_active(0)
                .store(fed, Ordering::Relaxed);
            let _ = device_frames(&mut mixer, &shared, 2, 64);
            let mut lane = Vec::new();
            while bus.pop_frame(&mut frame) {
                lane.push(frame[1].to_bits());
            }
            lane
        };
        let first = block(first_fed);
        assert_eq!(first.len(), if first_fed { 64 } else { 0 });
        assert!(block(false).is_empty());
        let mut last = Vec::new();
        for _ in 0..8 {
            last.extend(block(true));
        }
        last
    }
    let resumed = last_block(true);
    let fresh = last_block(false);
    assert_eq!(resumed.len(), 512);
    assert_eq!(
        resumed, fresh,
        "the accent queued before the gap played late"
    );
}

/// The clock output's played and click-free frames over `blocks` blocks
/// of 64, with the tick on channels 1 and 3 of a 4-channel device.
pub fn played_and_recorded(running: bool, blocks: usize) -> (Vec<Vec<f32>>, Vec<Vec<f32>>) {
    let (_, shared) = steady_mixer((0.4, -0.2));
    let mut mixer = OutputMixer::new(48_000, 4);
    shared.clock_output.set(&OutputDeviceSettings {
        unused: UnusedChannels::Silent,
        click_mask: 0b0101,
        ..OutputDeviceSettings::default()
    });
    if running {
        arm_click(&shared);
    }
    // Sized up front: the write closure runs inside the allocation guard.
    mixer.prepare(64);
    let mut played = vec![[0.0f32; 4]; blocks * 64];
    let mut recorded = vec![[0.0f32; 4]; blocks * 64];
    for block in 0..blocks {
        mixer.render(&shared, 64, |index, mapped| {
            played[block * 64 + index] = std::array::from_fn(|channel| mapped.sample(channel));
            recorded[block * 64 + index] =
                std::array::from_fn(|channel| mapped.record_sample(channel));
        });
    }
    let played: Vec<Vec<f32>> = played.iter().map(|frame| frame.to_vec()).collect();
    let recorded: Vec<Vec<f32>> = recorded.iter().map(|frame| frame.to_vec()).collect();
    (played, recorded)
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_click_free_frame_has_no_tick_and_the_played_one_does() {
    let (played, recorded) = played_and_recorded(true, 4);
    let (quiet, quiet_recorded) = played_and_recorded(false, 4);
    assert!(
        played
            .iter()
            .zip(&quiet)
            .any(|(frame, quiet)| frame[2].to_bits() != quiet[2].to_bits()),
        "the masked channel should carry the tick"
    );
    // Without a tick the two frames agree, bit for bit, and the click-free
    // frame with one is that same music.
    assert_eq!(bits_of(&quiet), bits_of(&quiet_recorded));
    assert_eq!(bits_of(&recorded), bits_of(&quiet));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_click_free_frame_takes_the_calibration_duck_but_not_its_click() {
    let (mut mixer, shared) = steady_mixer((0.25, 0.25));
    let click = super::super::calibration::click_waveform(48_000);
    shared.calibration.arm(&click, 48_000, 1, 1).expect("armed");
    mixer.prepare(64);
    for _ in 0..40 {
        mixer.render(&shared, 64, |_, _| {});
    }
    for _ in 0..4_000 {
        shared.calibration.capture_frame(0.0, 0.0);
    }
    let mut played = Vec::with_capacity(40 * 64);
    let mut recorded = Vec::with_capacity(40 * 64);
    for _ in 0..40 {
        mixer.render(&shared, 64, |_, mapped| {
            played.push(mapped.sample(0));
            recorded.push(mapped.record_sample(0));
        });
    }
    assert_eq!(&played[..click.len()], click.as_slice());
    assert!(
        recorded[..click.len()]
            .iter()
            .all(|sample| sample.abs() < 1e-6),
        "the take should hold the ducked mix, not the click"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_narrow_extra_output_ring_gets_the_tick_free_lanes_from_the_mixer() {
    // The clock side's own producer: each popped ring frame is the played
    // lanes, then the click-free ones.
    fn ring_frames(running: bool) -> Vec<[u32; 4]> {
        let (mut mixer, shared) = two_path_mixer((0.4, -0.2), 2);
        shared.set_extra_outputs(
            &[trimmed_tick_extra_output(0b0010)],
            &extra_output_plan(),
            &[(BufferMode::Fixed, 10.0)],
        );
        let bus = shared.extra_output_bus(0);
        bus.set_device_channels(2);
        bus.reset_playback();
        if running {
            arm_click(&shared);
        }
        shared
            .extra_output_ring_active(0)
            .store(true, Ordering::Relaxed);
        let mut frame = [0.0; crate::ring::RING_LANES];
        let mut out = Vec::new();
        for _ in 0..8 {
            let _ = device_frames(&mut mixer, &shared, 2, 64);
            while bus.pop_frame(&mut frame) {
                out.push([0, 1, 2, 3].map(|lane| frame[lane].to_bits()));
            }
        }
        out
    }
    let ticked = ring_frames(true);
    let quiet = ring_frames(false);
    assert_eq!(ticked.len(), 512);
    assert!(
        ticked.iter().zip(&quiet).any(|(t, q)| t[1] != q[1]),
        "the played lane should carry the tick"
    );
    for (ticked, quiet) in ticked.iter().zip(&quiet) {
        assert_eq!(
            ticked[2..],
            quiet[..2],
            "the click-free lanes are the music"
        );
        assert_eq!(quiet[2..], quiet[..2]);
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn each_paths_gate_reduction_is_published_in_the_snapshot() {
    use super::super::gate::GateSettings;
    use super::super::path::MAX_PATHS;
    // −60 dBFS, under the default −48 dB threshold: the gate stays closed.
    let (mut mixer, shared) = steady_mixer((0.001, 0.001));
    let gate = GateSettings {
        enabled: true,
        ..GateSettings::default()
    };
    shared.set_gate(gate);
    assert_eq!(shared.snapshot().gate_reduction_db, [0.0; MAX_PATHS]);
    render(&mut mixer, &shared, 256);
    render(&mut mixer, &shared, 256);
    let reduction = shared.snapshot().gate_reduction_db;
    assert!(
        (reduction[0] + gate.range_db).abs() < 0.5,
        "path 0: {reduction:?}"
    );
    assert_eq!(reduction[1..], [0.0; MAX_PATHS - 1]);
    shared.set_gate(GateSettings {
        enabled: false,
        ..gate
    });
    render(&mut mixer, &shared, 256);
    assert_eq!(shared.snapshot().gate_reduction_db[0], 0.0);
    // Closed again, then a reset: the reading starts at 0.
    shared.set_gate(gate);
    render(&mut mixer, &shared, 256);
    assert!(shared.snapshot().gate_reduction_db[0] > 0.0);
    shared.reset();
    assert_eq!(shared.snapshot().gate_reduction_db[0], 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_switch_to_the_input_gate_key_keeps_its_history() {
    use super::super::gate::{GateKey, GateSettings};
    use super::super::path::MAX_PATHS;
    // Just above the -48 dB threshold, and a chain 50 ms deep: the key tap
    // reads that far back, so an empty key history would read silence long
    // enough for the envelope to fall under the close threshold.
    let (mut mixer, shared) = steady_mixer((0.0045, 0.0045));
    shared.paths[0].edit_chain(|chain| chain.insert_delay_for_test(2_400));
    let gate = GateSettings {
        enabled: true,
        release_ms: 20.0,
        hold_ms: 0.0,
        ..GateSettings::default()
    };
    shared.set_gate(gate);
    // The POST gate hears the chain's output, 2 400 frames late: warm up
    // past the delay before the gate's state matters.
    for _ in 0..16 {
        render(&mut mixer, &shared, 256);
    }
    assert_eq!(
        shared.snapshot().gate_reduction_db[0],
        0.0,
        "the gate is open on the signal key"
    );
    shared.set_gate(GateSettings {
        key: GateKey::Input,
        ..gate
    });
    // 1 536 of the 2 400 frames the key history would be missing for.
    for _ in 0..6 {
        render(&mut mixer, &shared, 256);
    }
    let reduction = shared.snapshot().gate_reduction_db;
    assert_eq!(
        reduction[0], 0.0,
        "the input key has history: {reduction:?}"
    );
    assert_eq!(reduction[1..], [0.0; MAX_PATHS - 1]);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_compressor_runs_at_each_placement() {
    use super::super::compressor::CompressorSettings;
    use super::super::placement::StagePlacement;
    for slot in [
        StagePlacement::Input,
        StagePlacement::AfterEffects,
        StagePlacement::Output,
    ] {
        let (mut mixer, shared) = steady_mixer((0.9, 0.9));
        shared.path(0).set_compressor(CompressorSettings {
            enabled: true,
            slot,
            ..CompressorSettings::default()
        });
        assert_eq!(shared.snapshot().compressor_reduction_db[0], 0.0);
        for _ in 0..4 {
            render(&mut mixer, &shared, 256);
        }
        let reduction = shared.snapshot().compressor_reduction_db[0];
        assert!(reduction > 1.0, "{slot:?}: {reduction}");
    }
    // Off, the same signal passes and reports nothing.
    let (mut mixer, shared) = steady_mixer((0.9, 0.9));
    for _ in 0..4 {
        render(&mut mixer, &shared, 256);
    }
    assert_eq!(shared.snapshot().compressor_reduction_db[0], 0.0);
}

/// Pinned against the EQs and the gate on either side of each placement.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_compressor_sits_where_its_placement_says() {
    use super::super::compressor::CompressorSettings;
    use super::super::gate::GateSettings;
    use super::super::placement::StagePlacement::{AfterEffects, BeforeEffects, Input, Output};

    fn settle(signal: f32, setup: impl Fn(&Shared)) -> f32 {
        let (mut mixer, shared) = steady_mixer((signal, signal));
        setup(&shared);
        let mut out = Vec::new();
        for _ in 0..80 {
            for _ in 0..256 {
                shared.push_frame(signal, signal);
            }
            out = render(&mut mixer, &shared, 256);
        }
        out[255][0]
    }

    // A +12 dB shelf is +12 dB at DC.  At -30 dBFS the compressor is 10 dB
    // under its threshold before the boost and 2 dB over after it.
    let mut boost = EqSettings::default();
    boost.bands[0].gain_db = 12.0;
    let squeeze = |slot| CompressorSettings {
        enabled: true,
        slot,
        threshold_db: -20.0,
        ratio: 20.0,
        attack_ms: 1.0,
        release_ms: 50.0,
        knee_db: 0.0,
        ..CompressorSettings::default()
    };
    let squeezed = -18.0 - 2.0 * (1.0 - 1.0 / 20.0);
    for (eq, slot, expected) in [
        (EqSlot::Pre, Input, -18.0),
        (EqSlot::Pre, AfterEffects, squeezed),
        (EqSlot::Pre, Output, squeezed),
        (EqSlot::Post, Input, -18.0),
        (EqSlot::Post, AfterEffects, -18.0),
        (EqSlot::Post, Output, -18.0),
    ] {
        let out = settle(10.0f32.powf(-30.0 / 20.0), |shared| {
            shared.set_eq(eq, boost);
            shared.path(0).set_compressor(squeeze(slot));
        });
        let level = 20.0 * out.log10();
        assert!(
            (level - expected).abs() < 0.01,
            "{eq:?} EQ, {slot:?}: {level} dB, not {expected}"
        );
    }

    // Ratio 1 is a plain 20 dB lift, which opens a -30 dB gate on a
    // -40 dBFS signal only from before it.
    let lift = |slot| CompressorSettings {
        enabled: true,
        slot,
        ratio: 1.0,
        makeup_db: 20.0,
        ..CompressorSettings::default()
    };
    let open = 0.1;
    let shut = 0.01 * 0.001 * 10.0;
    for (gate, slot, expected) in [
        (BeforeEffects, Input, open),
        (BeforeEffects, AfterEffects, shut),
        (BeforeEffects, Output, shut),
        (Output, Input, open),
        (Output, AfterEffects, open),
        (Output, Output, open),
    ] {
        let out = settle(0.01, |shared| {
            shared.set_gate(GateSettings {
                enabled: true,
                slot: gate,
                threshold_db: -30.0,
                range_db: -60.0,
                release_ms: 10.0,
                hold_ms: 0.0,
                ..GateSettings::default()
            });
            shared.path(0).set_compressor(lift(slot));
        });
        assert!(
            (out / expected - 1.0).abs() < 1.0e-3,
            "{gate:?} gate, {slot:?}: {out}, not {expected}"
        );
    }
}

/// The plan keeps the compressor running until its fade out lands.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn turning_the_compressor_off_fades_out() {
    use super::super::compressor::CompressorSettings;
    let (mut mixer, shared) = steady_mixer((0.9, 0.9));
    let on = CompressorSettings {
        enabled: true,
        ..CompressorSettings::default()
    };
    shared.path(0).set_compressor(on);
    let mut out = Vec::new();
    for _ in 0..4 {
        out = render(&mut mixer, &shared, 256);
    }
    let held = out[255][0];
    assert!(held < 0.5, "held {held}");
    shared.path(0).set_compressor(CompressorSettings {
        enabled: false,
        ..on
    });
    let mut previous = held;
    let mut largest = 0.0f32;
    for _ in 0..3 {
        for frame in render(&mut mixer, &shared, 256) {
            largest = largest.max((frame[0] - previous).abs());
            previous = frame[0];
        }
    }
    assert!(largest < 0.01, "a step of {largest}");
    assert!((previous - 0.9).abs() < 1.0e-6, "settled at {previous}");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_busy_compressor_lock_keeps_the_last_settings() {
    use super::super::compressor::CompressorSettings;
    let (mut mixer, shared) = steady_mixer((0.9, 0.9));
    let path = shared.path(0);
    let on = CompressorSettings {
        enabled: true,
        ..CompressorSettings::default()
    };
    path.set_compressor(on);
    render(&mut mixer, &shared, 256);
    assert!(shared.snapshot().compressor_reduction_db[0] > 0.0);

    path.set_compressor(CompressorSettings {
        enabled: false,
        ..on
    });
    let held = path.hold_compressor();
    render(&mut mixer, &shared, 256);
    assert!(
        shared.snapshot().compressor_reduction_db[0] > 0.0,
        "the busy lock kept the compressor on"
    );
    drop(held);
    render(&mut mixer, &shared, 256);
    assert_eq!(shared.snapshot().compressor_reduction_db[0], 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_paused_effect_is_republished_into_and_out_of_its_pause() {
    use super::super::clap::tests::{
        fake_plugin_with_latency_for_test, restart_fake_with_latency_for_test,
    };
    let _main = super::super::shared::claim_main_thread();
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    shared.paths[0]
        .edit_chain(|chain| chain.insert_clap_for_test(fake_plugin_with_latency_for_test(16)));
    render(&mut mixer, &shared, 64);
    shared.service_plugins();
    assert!(!shared.plugin_views()[0].paused);

    restart_fake_with_latency_for_test(32);
    let version = shared.plugin_views_version();
    shared.service_plugins();
    assert!(shared.plugin_views()[0].paused, "the pause was asked for");
    assert!(shared.plugin_views_version() > version);
    render(&mut mixer, &shared, 64);
    shared.service_plugins();
    let view = &shared.plugin_views()[0];
    assert!(!view.paused, "restarted and resumed");
    assert_eq!(view.latency, 32);
    // Once the audio side has picked up the new latency, nothing moves:
    // no republish.
    render(&mut mixer, &shared, 64);
    shared.service_plugins();
    render(&mut mixer, &shared, 64);
    let version = shared.plugin_views_version();
    shared.service_plugins();
    assert_eq!(shared.plugin_views_version(), version);
}

/// Renders one block into a buffer the test owns and asserts the callback
/// allocated and freed nothing.  The scratch is grown before the guard, as a
/// backend does.
pub fn guarded_render(mixer: &mut OutputMixer, shared: &Shared, frames: usize) -> Vec<[f32; 4]> {
    mixer.prepare(frames);
    let mut out = vec![[0.0f32; 4]; frames];
    let guard = RtGuard::enter();
    mixer.render_taps(shared, frames, |index, frame| out[index] = frame);
    assert_eq!(guard.allocations(), 0, "the block allocated");
    assert_eq!(guard.frees(), 0, "the block freed a table");
    drop(guard);
    out
}

/// A rate change whose kernel never reached the mixers keeps the old pair and
/// keeps playing; the callback must not build one.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_source_rate_change_without_a_kernel_keeps_playing_and_builds_nothing() {
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    let _ = guarded_render(&mut mixer, &shared, 64);
    assert_eq!(mixer.resampler_pair(), (48_000, 48_000));
    let built = mixer.configure_calls();

    // The publisher's table was lost: post one, then drop it through the
    // test accessor, and change the published rate without posting another.
    shared.set_output_rate(48_000);
    assert!(
        shared.clock_kernel.take_pending().is_some(),
        "the publisher posted a table to drop"
    );
    shared.source_rate.store(44_100, Ordering::Relaxed);
    assert!(shared.clock_kernel.take_pending().is_none());

    for _ in 0..4 {
        let out = guarded_render(&mut mixer, &shared, 64);
        assert!(
            out.iter().all(|frame| frame[0].is_finite()),
            "the old table still produced finite output"
        );
        assert!(
            out.iter().any(|frame| frame[0].abs() > 0.1),
            "the old table kept playing"
        );
    }
    assert_eq!(mixer.resampler_pair(), (48_000, 48_000));
    assert_eq!(
        mixer.configure_calls(),
        built,
        "the callback built a kernel"
    );
}

/// A table the publisher planned is adopted on the next block, and the rows
/// the callback replaced are left in the handoff for the poster.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_posted_kernel_is_adopted_on_the_next_block() {
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    let _ = guarded_render(&mut mixer, &shared, 64);
    let built = mixer.configure_calls();

    shared.set_output_rate(48_000);
    shared.set_source_rate(44_100);
    assert_eq!(
        shared.clock_kernel.pending_pair(),
        Some((44_100, 48_000)),
        "the publisher posted the pair it just completed"
    );

    let out = guarded_render(&mut mixer, &shared, 64);
    assert_eq!(mixer.resampler_pair(), (44_100, 48_000));
    assert_eq!(
        mixer.configure_calls(),
        built,
        "the callback built a kernel"
    );
    assert!(out.iter().any(|frame| frame[0].abs() > 0.1));
    assert!(
        shared.clock_kernel.retired_len().is_some(),
        "the callback left the replaced rows for the poster"
    );
}

/// A busy handoff lock leaves the block on the old table; the block after the
/// lock is free adopts the posted one.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_busy_handoff_lock_plays_the_old_table_until_the_next_block() {
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    let _ = guarded_render(&mut mixer, &shared, 64);
    let built = mixer.configure_calls();

    shared.set_output_rate(48_000);
    shared.set_source_rate(44_100);
    let held = shared.clock_kernel.hold_for_test();
    let out = guarded_render(&mut mixer, &shared, 64);
    assert_eq!(mixer.resampler_pair(), (48_000, 48_000));
    assert_eq!(
        mixer.configure_calls(),
        built,
        "the callback built a kernel"
    );
    assert!(out.iter().any(|frame| frame[0].abs() > 0.1));
    drop(held);

    let out = guarded_render(&mut mixer, &shared, 64);
    assert_eq!(mixer.resampler_pair(), (44_100, 48_000));
    assert_eq!(
        mixer.configure_calls(),
        built,
        "the callback built a kernel"
    );
    assert!(out.iter().any(|frame| frame[0].abs() > 0.1));
}

/// A kernel planned for a different device rate (the output renegotiated
/// while the source changed) is not adopted: the mixer keeps its own output
/// rate, and a later correct table still is.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_kernel_for_another_output_rate_is_not_adopted() {
    let (mut mixer, shared) = steady_mixer((0.5, -0.25));
    let _ = guarded_render(&mut mixer, &shared, 64);
    let built = mixer.configure_calls();

    shared
        .clock_kernel
        .post(super::super::resampler::FrameResampler::<(f32, f32)>::plan(
            44_100, 96_000,
        ));
    shared.source_rate.store(44_100, Ordering::Relaxed);

    let out = guarded_render(&mut mixer, &shared, 64);
    assert_eq!(mixer.resampler_pair(), (48_000, 48_000));
    assert_eq!(
        mixer.configure_calls(),
        built,
        "the callback built a kernel"
    );
    assert!(out.iter().any(|frame| frame[0].abs() > 0.1));
    assert_eq!(
        shared.clock_kernel.pending_pair(),
        None,
        "the foreign table is retired, not retried every block"
    );
    assert!(
        shared.clock_kernel.retired_len().is_some(),
        "the foreign table waits for the next post to be dropped"
    );

    // The publisher's next table is for this device's rate and is adopted.
    shared.set_output_rate(48_000);
    shared.set_source_rate(44_100);
    let out = guarded_render(&mut mixer, &shared, 64);
    assert_eq!(mixer.resampler_pair(), (44_100, 48_000));
    assert_eq!(
        mixer.configure_calls(),
        built,
        "the callback built a kernel"
    );
    assert!(out.iter().any(|frame| frame[0].abs() > 0.1));
}

/// How the file reaches the clock mixer in [`file_take`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FileBridge {
    /// One cycle: the input stage feeds `render_direct`.
    Direct,
    /// The bridge ring, 1:1 (drift steering off, one rate).
    Ring,
    /// The bridge ring through the drift resampler.
    Resampled,
}

/// The file [`file_take`] plays: [`pulse_input`]'s pulses, `-x` on In 2.
pub fn pulse_file(frames: usize) -> (std::path::PathBuf, Vec<f32>) {
    let path = recording_file("pulse-file");
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 48_000,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(&path, spec).expect("wav");
    let mut left = Vec::with_capacity(frames);
    for index in 0..frames {
        let sample = if index % 50 == 7 {
            0.001 * (index / 50 + 1) as f32
        } else {
            0.0
        };
        writer.write_sample(sample).expect("left");
        writer.write_sample(-sample).expect("right");
        left.push(sample);
    }
    writer.finalize().expect("close");
    (path, left)
}

/// A take armed with [`TakeStart::WithFile`] on a parked file input, the
/// way the bridge runs it: an input stage per block, then the clock mixer.
/// Returns the take, its dry take (both stereo) and the file's In 1.
pub fn file_take(bridge: FileBridge) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    use super::super::file_input::WavSource;
    use super::super::input::InputStage;
    use super::super::record::{DryInput, DryTake};

    let (mut mixer, shared) = steady_mixer((0.0, 0.0));
    shared.set_output(48_000, 64, crate::OutputMode::Standard, "test");
    shared
        .drift_enabled
        .store(bridge == FileBridge::Resampled, Ordering::Relaxed);
    shared
        .direct
        .store(bridge == FileBridge::Direct, Ordering::Relaxed);
    mixer.publish_device_channels(&shared);
    let frames = 64;
    mixer.prepare(frames);
    let (file, left) = pulse_file(6_000);
    shared
        .file_feed
        .load(WavSource::open(&file).expect("open"), 0)
        .expect("reader");
    shared.file_feed.set_active(true);

    let mut input_l = vec![0.0f32; frames];
    let mut input_r = vec![0.0f32; frames];
    let mut block = |mixer: &mut OutputMixer| {
        let mut stage = InputStage::new(&shared);
        for index in 0..frames {
            // The device hears a steady tone the file must replace.
            let (l, r) = stage.frame(&shared, 0.5, 0.5);
            if bridge == FileBridge::Direct {
                input_l[index] = l;
                input_r[index] = r;
            } else {
                shared.push_frame(l, r);
            }
        }
        stage.publish(&shared);
        let write = |_: usize, mapped: &DeviceFrame| {
            push_device_frame(&shared.recorder, RecordSource::Clock, mapped, 2);
        };
        if bridge == FileBridge::Direct {
            mixer.render_direct(&shared, &input_l, &input_r, write);
        } else {
            mixer.render(&shared, frames, write);
        }
    };
    let started = std::time::Instant::now();
    while !shared.file_feed.status(None, 48_000).ready {
        assert!(started.elapsed().as_secs() < 5, "the file never queued");
        block(&mut mixer);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    // Long enough that the ring holds only the paused file's silence.
    for _ in 0..100 {
        block(&mut mixer);
    }

    let path = recording_file("file-take");
    let dry_path = recording_file("file-take dry");
    let dry = DryTake {
        path: dry_path.clone(),
        input: DryInput::Both,
    };
    assert!(shared.recorder.arm(
        path.clone(),
        48_000,
        2,
        RecordSource::Clock,
        Some(dry),
        TakeStart::WithFile
    ));
    shared.file_feed.set_start_with_take(true);
    wait_until_recording(&shared.recorder);
    for _ in 0..250 {
        block(&mut mixer);
    }
    shared.recorder.disarm();
    let _status = wait_until_idle(&shared.recorder);
    let take = read_f32_wav(&path);
    let dry = read_f32_wav(&dry_path);
    for file in [&path, &dry_path, &file] {
        let _ = std::fs::remove_file(file);
    }
    (take, dry, left)
}

/// Rec on a parked file: the take's first frame carries the file's first
/// sample, and the dry take is the file, frame for frame.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_take_started_with_the_file_lines_up_with_it() {
    for bridge in [FileBridge::Direct, FileBridge::Ring] {
        let (take, dry, file) = file_take(bridge);
        assert_eq!(take.len(), dry.len(), "the same number of frames");
        assert!(dry.len() / 2 > file.len(), "the whole file was taken");
        let heard: Vec<f32> = dry.chunks_exact(2).map(|frame| frame[0]).collect();
        assert_eq!(sample_bits(&heard[..file.len()]), sample_bits(&file));
        assert!(heard[file.len()..].iter().all(|sample| *sample == 0.0));
        let expected: Vec<usize> = pulses(&file, 1, 0).iter().map(|p| p.0).collect();
        let played: Vec<usize> = pulses(&take, 2, 0).iter().map(|p| p.0).collect();
        assert_eq!(played, expected);
    }
}

/// Through the drift resampler the take starts on the output frame read
/// nearest the file's first sample.  The steering then moves the file by
/// its ppm (here it drains the pre-roll's excess fill), so only the first
/// pulses must peak on their own frames.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_resampled_take_started_with_the_file_peaks_on_its_frames() {
    let (take, dry, file) = file_take(FileBridge::Resampled);
    assert_eq!(take.len(), dry.len());
    let heard: Vec<f32> = take.chunks_exact(2).map(|frame| frame[0].abs()).collect();
    let expected = pulses(&file[..1_000], 1, 0);
    assert_eq!(expected.len(), 20);
    for (frame, _) in expected {
        let window = &heard[frame.saturating_sub(3)..frame + 4];
        let peak = window
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(index, _)| frame.saturating_sub(3) + index);
        assert_eq!(peak, Some(frame), "pulse at {frame}");
    }
}

#[test]
fn bridge_fades_across_blocks_and_acknowledges_after_silence() {
    let (mut mixer, shared) = steady_mixer((0.4, -0.2));
    shared.bridge_started.store(true, Ordering::Relaxed);
    shared.direct.store(true, Ordering::Relaxed);
    mixer.prepare(64);
    let mut samples = [0.0; 320];
    for (block, chunk) in samples.chunks_mut(64).enumerate() {
        if block == 2 {
            shared.fading_out.store(true, Ordering::Relaxed);
        }
        mixer.render_direct(&shared, &[0.4; 64], &[-0.2; 64], |index, frame| {
            chunk[index] = frame.sample(0);
        });
        assert_eq!(shared.faded_out.load(Ordering::Relaxed), block == 4);
    }
    assert!(samples[127] > 0.1);
    assert!(samples[0] < samples[127] * 0.01);
    assert!(samples[..128].windows(2).all(|pair| pair[1] >= pair[0]));
    assert!(samples[127..].windows(2).all(|pair| pair[1] <= pair[0]));
    assert!(samples[240] > 0.0);
    assert!(samples[247..].iter().all(|sample| *sample == 0.0));
}

use super::{db_to_amp, gain_computer_db, Compressor, CompressorSettings};
use crate::mixer::ramp::CONTROL_RAMP_SECONDS;

const RATE: u32 = 48_000;

fn loud_compressor() -> Compressor {
    let mut compressor = Compressor::new(RATE);
    compressor.update(
        CompressorSettings {
            enabled: true,
            slot: crate::placement::StagePlacement::Input,
            threshold_db: -20.0,
            ratio: 4.0,
            attack_ms: 10.0,
            release_ms: 200.0,
            knee_db: 6.0,
            makeup_db: 0.0,
        },
        RATE,
    );
    compressor
}

fn run(compressor: &mut Compressor, amp: f32, samples: usize) {
    for _ in 0..samples {
        let _ = compressor.process(amp, amp);
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_signal_below_the_threshold_passes_unchanged() {
    let mut compressor = loud_compressor();
    run(&mut compressor, 0.01, RATE as usize / 10);
    let (l, r) = compressor.process(0.01, -0.01);
    assert_eq!((l, r), (0.01, -0.01));
    assert_eq!(compressor.reduction_db(), 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_steady_signal_settles_at_the_ratio() {
    let mut compressor = loud_compressor();
    // 0 dBFS is 20 dB over the threshold; at 4:1 that is 15 dB of reduction.
    run(&mut compressor, 1.0, RATE as usize / 2);
    assert!(
        (compressor.reduction_db() - 15.0).abs() < 0.05,
        "reduction {}",
        compressor.reduction_db()
    );
    let (l, _) = compressor.process(1.0, 1.0);
    assert!((l - db_to_amp(-15.0)).abs() < 1.0e-3, "output {l}");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_knee_meets_the_hard_slope_at_both_edges() {
    let slope = 0.75;
    let knee = 6.0;
    assert_eq!(gain_computer_db(-3.0, knee, slope), 0.0);
    let upper = gain_computer_db(3.0, knee, slope);
    assert!((upper - 3.0 * slope).abs() < 1.0e-6);
    // Just inside either edge stays on the outside curve.
    assert!(gain_computer_db(-2.999, knee, slope).abs() < 1.0e-6);
    assert!((gain_computer_db(2.999, knee, slope) - 2.999 * slope).abs() < 1.0e-6);
    // At the threshold the quadratic gives `slope * knee / 8`.
    let midpoint = slope * knee / 8.0;
    assert!((gain_computer_db(0.0, knee, slope) - midpoint).abs() < 1.0e-6);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_zero_knee_is_the_hard_knee() {
    let slope = 0.75;
    assert_eq!(gain_computer_db(-0.001, 0.0, slope), 0.0);
    assert!((gain_computer_db(0.001, 0.0, slope) - 0.00075).abs() < 1.0e-7);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn attack_covers_the_target_in_one_time_constant() {
    let mut compressor = loud_compressor();
    run(&mut compressor, 1.0, (0.010 * RATE as f32) as usize);
    let expected = 15.0 * (1.0 - 1.0 / std::f32::consts::E);
    assert!(
        (compressor.reduction_db() - expected).abs() < 0.2,
        "after one attack τ reduction {} vs ~{expected}",
        compressor.reduction_db()
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn release_falls_by_one_time_constant() {
    let mut compressor = loud_compressor();
    run(&mut compressor, 1.0, RATE as usize / 2);
    let settled = compressor.reduction_db();
    assert!((settled - 15.0).abs() < 0.05);
    run(&mut compressor, 0.0, (0.200 * RATE as f32) as usize);
    let expected = settled / std::f32::consts::E;
    assert!(
        (compressor.reduction_db() - expected).abs() < 0.2,
        "after one release τ reduction {} vs ~{expected}",
        compressor.reduction_db()
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn makeup_applies_with_the_ratio_at_one() {
    let mut compressor = Compressor::new(RATE);
    compressor.update(
        CompressorSettings {
            enabled: true,
            ratio: 1.0,
            makeup_db: 6.0,
            ..CompressorSettings::default()
        },
        RATE,
    );
    let gain = db_to_amp(6.0);
    let (l, r) = compressor.process(0.5, -0.25);
    assert!((l - 0.5 * gain).abs() < 1.0e-6);
    assert!((r + 0.25 * gain).abs() < 1.0e-6);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn stereo_link_applies_one_gain_to_both_channels() {
    let mut compressor = loud_compressor();
    run(&mut compressor, 1.0, RATE as usize / 2);
    let (l, r) = compressor.process(1.0, 0.1);
    assert!(l < 0.2, "the loud channel should be pulled down, got {l}");
    assert!((l - r / 0.1).abs() < 1.0e-5, "l {l} r {r}");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_reduction_is_reported_then_cleared() {
    let mut compressor = loud_compressor();
    run(&mut compressor, 1.0, RATE as usize / 2);
    let reported = compressor.take_reduction_db();
    assert!((reported - 15.0).abs() < 0.05, "reported {reported}");
    assert_eq!(compressor.take_reduction_db(), 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_ratio_of_one_never_reduces() {
    let mut compressor = Compressor::new(RATE);
    compressor.update(
        CompressorSettings {
            enabled: true,
            ratio: 1.0,
            ..CompressorSettings::default()
        },
        RATE,
    );
    run(&mut compressor, 0.9, RATE as usize / 10);
    let (l, r) = compressor.process(0.9, -0.9);
    assert_eq!((l, r), (0.9, -0.9));
    assert_eq!(compressor.take_reduction_db(), 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn sanitized_clamps_out_of_range_knobs() {
    let s = CompressorSettings {
        threshold_db: -200.0,
        ratio: 100.0,
        attack_ms: 0.0,
        release_ms: 1.0,
        knee_db: -5.0,
        makeup_db: 99.0,
        ..CompressorSettings::default()
    }
    .sanitized();
    assert_eq!(s.threshold_db, super::MIN_THRESHOLD_DB);
    assert_eq!(s.ratio, super::MAX_RATIO);
    assert_eq!(s.attack_ms, super::MIN_ATTACK_MS);
    assert_eq!(s.release_ms, super::MIN_RELEASE_MS);
    assert_eq!(s.knee_db, super::MIN_KNEE_DB);
    assert_eq!(s.makeup_db, super::MAX_MAKEUP_DB);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_saved_short_release_sanitizes_to_50_ms() {
    for release_ms in [20.0, 49.0] {
        let s = CompressorSettings {
            release_ms,
            ..CompressorSettings::default()
        }
        .sanitized();
        assert_eq!(s.release_ms, 50.0);
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn sanitized_replaces_non_finite_knobs() {
    let defaults = CompressorSettings::default();
    let s = CompressorSettings {
        threshold_db: f32::NAN,
        ratio: f32::INFINITY,
        attack_ms: f32::NEG_INFINITY,
        release_ms: f32::NAN,
        knee_db: f32::INFINITY,
        makeup_db: f32::NAN,
        ..defaults
    }
    .sanitized();
    assert_eq!(s.threshold_db, defaults.threshold_db);
    assert_eq!(s.ratio, defaults.ratio);
    assert_eq!(s.attack_ms, defaults.attack_ms);
    assert_eq!(s.release_ms, defaults.release_ms);
    assert_eq!(s.knee_db, defaults.knee_db);
    assert_eq!(s.makeup_db, defaults.makeup_db);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_disabled_compressor_copies_its_input() {
    let mut compressor = Compressor::new(RATE);
    let (l, r) = compressor.process(0.8, -0.3);
    assert_eq!((l, r), (0.8, -0.3));
    assert!(!compressor.active());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn disabling_forgets_the_reduction_and_the_makeup() {
    let mut compressor = loud_compressor();
    run(&mut compressor, 1.0, RATE as usize / 10);
    compressor.update(
        CompressorSettings {
            enabled: false,
            makeup_db: 12.0,
            ..compressor.settings()
        },
        RATE,
    );
    assert!(compressor.running(), "off fades out first");
    run(&mut compressor, 1.0, ramp_samples() + 1);
    assert!(!compressor.running());
    assert_eq!(compressor.reduction_db(), 0.0);
    let (l, r) = compressor.process(0.8, -0.3);
    assert_eq!((l, r), (0.8, -0.3));
    assert_eq!(compressor.take_reduction_db(), 0.0);
}

fn ramp_samples() -> usize {
    (CONTROL_RAMP_SECONDS * RATE as f32).ceil() as usize
}

/// Largest sample-to-sample step of a steady `amp`, and the last output.
fn steps(compressor: &mut Compressor, amp: f32, samples: usize, first: f32) -> (f32, f32) {
    let mut previous = first;
    let mut largest = 0.0f32;
    for _ in 0..samples {
        let (l, _) = compressor.process(amp, amp);
        largest = largest.max((l - previous).abs());
        previous = l;
    }
    (largest, previous)
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_makeup_change_ramps() {
    let mut compressor = Compressor::new(RATE);
    let settings = CompressorSettings {
        enabled: true,
        ratio: 1.0,
        ..CompressorSettings::default()
    };
    compressor.update(settings, RATE);
    let amp = 0.5;
    let (before, _) = compressor.process(amp, amp);
    assert_eq!(before, amp);
    compressor.update(
        CompressorSettings {
            makeup_db: 24.0,
            ..settings
        },
        RATE,
    );
    let end = amp * db_to_amp(24.0);
    let step = (end - amp) / (CONTROL_RAMP_SECONDS * RATE as f32);
    let (largest, last) = steps(&mut compressor, amp, ramp_samples() + 1, before);
    assert!(largest <= step * 1.001, "step {largest} vs ramp {step}");
    assert!((last - end).abs() < 1.0e-5, "settled at {last}, not {end}");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn turning_off_while_reducing_fades_to_the_dry_signal() {
    let mut compressor = loud_compressor();
    run(&mut compressor, 1.0, RATE as usize / 2);
    let (held, _) = compressor.process(1.0, 1.0);
    assert!(held < 0.2, "held {held}");
    compressor.update(
        CompressorSettings {
            enabled: false,
            ..compressor.settings()
        },
        RATE,
    );
    let step = (1.0 - held) / (CONTROL_RAMP_SECONDS * RATE as f32);
    let (largest, last) = steps(&mut compressor, 1.0, ramp_samples() + 1, held);
    assert!(largest <= step * 1.01, "step {largest} vs ramp {step}");
    assert_eq!(last, 1.0);
    assert!(!compressor.running());
    for amp in [0.8f32, -0.3, 1.7, 1.0e-30] {
        let (l, r) = compressor.process(amp, -amp);
        assert_eq!(
            (l.to_bits(), r.to_bits()),
            (amp.to_bits(), (-amp).to_bits())
        );
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn turning_on_with_makeup_fades_in() {
    let mut compressor = loud_compressor();
    let on = CompressorSettings {
        makeup_db: 12.0,
        ..compressor.settings()
    };
    compressor.update(
        CompressorSettings {
            enabled: false,
            ..on
        },
        RATE,
    );
    run(&mut compressor, 0.05, ramp_samples() + 1);
    assert!(!compressor.running());
    // Below the threshold, so only the makeup moves.
    let amp = 0.05;
    compressor.update(on, RATE);
    let end = amp * db_to_amp(12.0);
    let step = (end - amp) / (CONTROL_RAMP_SECONDS * RATE as f32);
    let (largest, last) = steps(&mut compressor, amp, ramp_samples() + 1, amp);
    assert!(largest <= step * 1.001, "step {largest} vs ramp {step}");
    assert!((last - end).abs() < 1.0e-6, "settled at {last}, not {end}");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn turning_back_on_mid_fade_keeps_the_reduction() {
    let mut compressor = loud_compressor();
    run(&mut compressor, 1.0, RATE as usize / 2);
    let on = compressor.settings();
    compressor.update(
        CompressorSettings {
            enabled: false,
            ..on
        },
        RATE,
    );
    run(&mut compressor, 1.0, ramp_samples() / 2);
    let (mid, _) = compressor.process(1.0, 1.0);
    compressor.update(on, RATE);
    let (largest, last) = steps(&mut compressor, 1.0, ramp_samples() + 1, mid);
    let step = (1.0 - db_to_amp(-15.0)) / (CONTROL_RAMP_SECONDS * RATE as f32);
    assert!(largest <= step * 1.01, "step {largest} vs ramp {step}");
    assert!(
        (last - db_to_amp(-15.0)).abs() < 1.0e-3,
        "settled at {last}"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_rate_change_keeps_the_reduction() {
    let mut compressor = loud_compressor();
    run(&mut compressor, 1.0, RATE as usize / 2);
    let held = compressor.reduction_db();
    assert!(held > 14.0, "held {held}");
    compressor.update(compressor.settings(), RATE * 2);
    assert_eq!(compressor.reduction_db(), held);
    // A live tweak keeps it as well.
    compressor.update(
        CompressorSettings {
            threshold_db: -21.0,
            ..compressor.settings()
        },
        RATE * 2,
    );
    assert_eq!(compressor.reduction_db(), held);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_placement_outside_the_set_clamps_to_the_input() {
    use crate::placement::StagePlacement;
    let defaults = CompressorSettings::default();
    assert_eq!(defaults.slot, StagePlacement::Input);
    for (slot, expected) in [
        (StagePlacement::Input, StagePlacement::Input),
        (StagePlacement::AfterEffects, StagePlacement::AfterEffects),
        (StagePlacement::Output, StagePlacement::Output),
        (StagePlacement::BeforeEffects, StagePlacement::Input),
    ] {
        let settings = CompressorSettings {
            enabled: true,
            slot,
            ..defaults
        }
        .sanitized();
        assert_eq!(settings.slot, expected, "{slot:?}");
        assert!(settings.enabled, "on/off is kept");
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_default_settings_are_off_and_unset() {
    let defaults = CompressorSettings::default();
    assert!(!defaults.is_active());
    assert!(defaults.is_unset());
    assert!(!CompressorSettings {
        enabled: true,
        ..defaults
    }
    .is_unset());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_non_finite_level_gets_no_reduction() {
    let mut compressor = loud_compressor();
    run(&mut compressor, 1.0, RATE as usize / 10);
    let before = compressor.reduction_db();
    let (l, r) = compressor.process(f32::NAN, f32::NAN);
    assert!(l.is_nan() && r.is_nan());
    run(&mut compressor, 0.0, RATE as usize / 10);
    assert!(compressor.reduction_db() < before);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_zero_rate_stays_finite() {
    let mut compressor = Compressor::new(0);
    compressor.update(
        CompressorSettings {
            enabled: true,
            ..CompressorSettings::default()
        },
        0,
    );
    let (l, r) = compressor.process(1.0, -1.0);
    assert!(l.is_finite() && r.is_finite());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_reported_reduction_is_the_block_peak() {
    let mut compressor = loud_compressor();
    // Half an attack τ, then a release inside the same block.
    run(&mut compressor, 1.0, RATE as usize / 200);
    run(&mut compressor, 0.0, RATE as usize / 100);
    let current = compressor.reduction_db();
    assert!(current > 0.0);
    let reported = compressor.take_reduction_db();
    assert!(reported > current, "peak {reported} current {current}");
}

use super::{
    DoubleSettings, Doubler, DOUBLE_MAX_DELAY_MS, DOUBLE_MAX_DRIFT_MS, DOUBLE_MIN_DELAY_MS,
};
use crate::rt_guard::RtGuard;

const RATE: u32 = 48_000;

pub fn on(delay_ms: f32, drift_ms: f32) -> DoubleSettings {
    DoubleSettings {
        enabled: true,
        delay_ms,
        drift_ms,
    }
}

pub fn sine(n: usize) -> f32 {
    tone(n, 440.0)
}

pub fn tone(n: usize, hz: f32) -> f32 {
    (n as f32 * std::f32::consts::TAU * hz / RATE as f32).sin() * 0.5
}

pub fn ring(n: usize) -> f32 {
    (n as f32 * std::f32::consts::TAU * 110.0 / RATE as f32).sin() * 0.45
}

pub fn pick(n: usize) -> f32 {
    (n as f32 * std::f32::consts::TAU * 3_000.0 / RATE as f32).sin() * 0.35
}

/// One impulse, then quiet long enough for the hold-off to end.  Returns
/// the settled target.
pub fn attack(doubler: &mut Doubler) -> f32 {
    let gap = RATE as usize / 8;
    let mut landed = 0.0;
    for i in 0..gap {
        let x = if i == 0 { 1.0 } else { 0.0 };
        doubler.process([x, x]);
        if i == 0 {
            landed = doubler.delay_samples();
        }
    }
    landed
}

pub fn largest_step(out: &[[f32; 2]]) -> f32 {
    out.windows(2)
        .map(|pair| (pair[1][0] - pair[0][0]).abs())
        .fold(0.0, f32::max)
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn without_drift_an_impulse_comes_out_the_delay_later() {
    let mut doubler = Doubler::new(RATE, 0);
    doubler.update(on(20.0, 0.0), RATE);
    let out: Vec<[f32; 2]> = (0..2_000)
        .map(|n| {
            let x = if n == 0 { 1.0 } else { 0.0 };
            doubler.process([x, -x])
        })
        .collect();
    let peak = out
        .iter()
        .enumerate()
        .max_by(|a, b| a.1[0].abs().total_cmp(&b.1[0].abs()))
        .map(|(n, _)| n)
        .unwrap();
    assert_eq!(peak, 960, "20 ms at 48 kHz");
    assert_eq!(out[960], [1.0, -1.0]);
    let rest: f32 = out
        .iter()
        .enumerate()
        .filter(|(n, _)| *n != 960)
        .map(|(_, frame)| frame[0].abs())
        .sum();
    assert_eq!(rest, 0.0, "a whole-sample delay is exact");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_fractional_delay_reads_between_the_samples() {
    // 20.01 ms is 960.48 samples.
    let mut doubler = Doubler::new(RATE, 0);
    doubler.update(on(20.01, 0.0), RATE);
    let delay = 20.01 * RATE as f32 / 1000.0;
    let mut worst = 0.0f32;
    for n in 0..4_000 {
        let [left, _] = doubler.process([sine(n), sine(n)]);
        if n > 1_000 {
            let phase = (n as f32 - delay) * std::f32::consts::TAU * 440.0 / RATE as f32;
            worst = worst.max((left - phase.sin() * 0.5).abs());
        }
    }
    assert!(worst < 1e-3, "{worst}");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn off_leaves_the_signal_bit_for_bit() {
    let mut doubler = Doubler::new(RATE, 2);
    doubler.update(DoubleSettings::default(), RATE);
    for n in 0..5_000 {
        let frame = [sine(n) * 1.37, -sine(n * 3) + 1e-30];
        let out = doubler.process(frame);
        assert_eq!(out[0].to_bits(), frame[0].to_bits(), "{n}");
        assert_eq!(out[1].to_bits(), frame[1].to_bits(), "{n}");
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn switching_on_and_off_does_not_click() {
    let mut doubler = Doubler::new(RATE, 1);
    doubler.update(DoubleSettings::default(), RATE);
    let mut out = Vec::new();
    let mut n = 0;
    for settings in [
        DoubleSettings::default(),
        on(20.0, 2.0),
        DoubleSettings::default(),
        on(35.0, 5.0),
        DoubleSettings::default(),
    ] {
        doubler.update(settings, RATE);
        for _ in 0..9_600 {
            out.push(doubler.process([sine(n), sine(n)]));
            n += 1;
        }
    }
    let sine_step = 0.5 * std::f32::consts::TAU * 440.0 / RATE as f32;
    let step = largest_step(&out);
    assert!(step < sine_step * 1.15, "{step} against {sine_step}");
    // Off again: the dry signal, exactly.
    assert_eq!(out.last().unwrap()[0], sine(n - 1));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_steady_signal_stays_steady_through_on_and_off() {
    // The line was fed while off, so switching on has history to play.
    let mut doubler = Doubler::new(RATE, 0);
    doubler.update(DoubleSettings::default(), RATE);
    for _ in 0..4_800 {
        doubler.process([0.5, 0.25]);
    }
    for settings in [on(60.0, 5.0), DoubleSettings::default(), on(5.0, 0.0)] {
        doubler.update(settings, RATE);
        for _ in 0..4_800 {
            let [left, right] = doubler.process([0.5, 0.25]);
            assert!((left - 0.5).abs() < 1e-6 && (right - 0.25).abs() < 1e-6);
        }
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_restart_forgets_the_history() {
    let mut doubler = Doubler::new(RATE, 0);
    doubler.update(on(10.0, 0.0), RATE);
    for _ in 0..4_800 {
        doubler.process([0.5, 0.5]);
    }
    doubler.restart();
    doubler.update(on(10.0, 0.0), RATE);
    assert_eq!(doubler.process([0.5, 0.5]), [0.0, 0.0]);
}

/// `delay_samples` is the settled target.  It does not move while a tone
/// has no onset, drift or not.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_steady_tone_does_not_move_the_delay() {
    for hz in [90.0, 440.0] {
        let mut doubler = Doubler::new(RATE, 0);
        doubler.update(DoubleSettings::default(), RATE);
        for n in 0..RATE as usize {
            let x = tone(n, hz);
            doubler.process([x, x]);
        }
        doubler.update(on(20.0, 2.0), RATE);
        let centre = 20.0 * RATE as f32 / 1000.0;
        assert_eq!(doubler.delay_samples(), centre, "{hz} Hz");
        for n in 0..2 * RATE as usize {
            let x = tone(RATE as usize + n, hz);
            doubler.process([x, x]);
            assert_eq!(doubler.delay_samples(), centre, "{hz} Hz at {n}");
        }
    }
}

/// `delay_samples` is the settled target, already the new delay on the
/// attack sample.  The output is still crossfading.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn attacks_land_within_the_drift_and_are_not_all_alike() {
    let mut doubler = Doubler::new(RATE, 0);
    doubler.update(on(20.0, 2.0), RATE);
    let centre = 20.0 * RATE as f32 / 1000.0;
    let drift = 2.0 * RATE as f32 / 1000.0;
    let mut landed = Vec::new();
    for _ in 0..8 {
        landed.push(attack(&mut doubler));
    }
    for delay in &landed {
        assert!(
            (delay - centre).abs() <= drift + 1e-3,
            "{delay} outside {centre} ± {drift}"
        );
    }
    assert!(
        landed
            .windows(2)
            .any(|pair| (pair[0] - pair[1]).abs() > 0.5),
        "every attack landed on {landed:?}"
    );
}

/// A low ring holds still.  A bright note on top of it is an onset.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_pick_on_a_ring_moves_the_delay() {
    let mut doubler = Doubler::new(RATE, 1);
    doubler.update(on(20.0, 2.0), RATE);
    let mut n = 0usize;
    for _ in 0..RATE as usize {
        doubler.process([ring(n), ring(n)]);
        n += 1;
    }
    let held = doubler.delay_samples();
    for _ in 0..RATE as usize {
        doubler.process([ring(n), ring(n)]);
        n += 1;
        assert_eq!(doubler.delay_samples(), held);
    }
    let mut moved = false;
    for _ in 0..RATE as usize / 5 {
        let x = ring(n) + pick(n);
        doubler.process([x, x]);
        n += 1;
        if (doubler.delay_samples() - held).abs() > 0.5 {
            moved = true;
        }
    }
    assert!(moved, "a pick on the ring did not count");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_crossfade_stays_finite_and_does_not_click() {
    // `delay_samples` is the settled target: the new delay at once, while
    // the output is still a mix of the two reads.
    let mut doubler = Doubler::new(RATE, 0);
    doubler.update(on(20.0, 0.0), RATE);
    let mut n = 0;
    for _ in 0..4_800 {
        doubler.process([sine(n), sine(n)]);
        n += 1;
    }
    doubler.update(on(35.0, 0.0), RATE);
    let target = 35.0 * RATE as f32 / 1000.0;
    assert_eq!(doubler.delay_samples(), target);
    let mut out = Vec::new();
    for _ in 0..2_000 {
        let frame = doubler.process([sine(n), sine(n)]);
        assert!(frame[0].is_finite() && frame[1].is_finite());
        out.push(frame);
        n += 1;
    }
    let sine_step = 0.5 * std::f32::consts::TAU * 440.0 / RATE as f32;
    let step = largest_step(&out);
    assert!(step < sine_step * 2.0, "{step} against {sine_step}");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_delay_change_keeps_the_offset_and_lands() {
    // The knob keeps the attack's offset.  `delay_samples` is that
    // settled target, not the crossfade.
    let mut doubler = Doubler::new(RATE, 4);
    doubler.update(on(20.0, 2.0), RATE);
    let landed = attack(&mut doubler);
    let per_ms = RATE as f32 / 1000.0;
    let offset = landed - 20.0 * per_ms;
    doubler.update(on(40.0, 2.0), RATE);
    let moved = doubler.delay_samples() - 40.0 * per_ms;
    assert!(
        (offset - moved).abs() < 1e-2,
        "offset {offset} became {moved}"
    );
    doubler.update(on(40.0, 0.0), RATE);
    assert!((doubler.delay_samples() - 40.0 * per_ms).abs() < 1e-2);
    // After the fade, an impulse is a whole-sample read at the new time.
    let fade = (0.004 * RATE as f32) as usize + 16;
    for _ in 0..fade {
        doubler.process([0.0, 0.0]);
    }
    let mut peak_at = 0;
    let mut peak = 0.0f32;
    for n in 0..4_000 {
        let x = if n == 0 { 1.0 } else { 0.0 };
        let y = doubler.process([x, x])[0];
        if y.abs() > peak {
            peak = y.abs();
            peak_at = n;
        }
    }
    assert_eq!(peak_at, (40.0 * per_ms).round() as usize);
    assert!((peak - 1.0).abs() < 1e-4, "{peak}");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_second_change_during_the_fade_lands_on_the_later_time() {
    let mut doubler = Doubler::new(RATE, 0);
    doubler.update(on(20.0, 0.0), RATE);
    for n in 0..2_000 {
        doubler.process([sine(n), sine(n)]);
    }
    doubler.update(on(30.0, 0.0), RATE);
    let mut out = Vec::new();
    for n in 0..48 {
        out.push(doubler.process([sine(2_000 + n), sine(2_000 + n)]));
    }
    doubler.update(on(40.0, 0.0), RATE);
    let target = 40.0 * RATE as f32 / 1000.0;
    assert_eq!(doubler.delay_samples(), target);
    for n in 0..1_000 {
        let frame = doubler.process([sine(2_048 + n), sine(2_048 + n)]);
        assert!(frame[0].is_finite() && frame[1].is_finite());
        out.push(frame);
    }
    let sine_step = 0.5 * std::f32::consts::TAU * 440.0 / RATE as f32;
    let step = largest_step(&out);
    assert!(step < sine_step * 2.0, "{step} against {sine_step}");
    assert_eq!(doubler.delay_samples(), target);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn two_slots_do_not_pick_the_same_times() {
    let mut first = Doubler::new(RATE, 0);
    let mut second = Doubler::new(RATE, 1);
    first.update(on(20.0, 2.0), RATE);
    second.update(on(20.0, 2.0), RATE);
    let mut a = Vec::new();
    let mut b = Vec::new();
    for _ in 0..6 {
        a.push(attack(&mut first));
        // The same impulses, so only the seed can separate them.
        b.push(attack(&mut second));
    }
    assert_ne!(a, b, "two slots picked the same times");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_delay_at_the_floor_has_no_drift() {
    let mut doubler = Doubler::new(RATE, 3);
    doubler.update(on(DOUBLE_MIN_DELAY_MS, DOUBLE_MAX_DRIFT_MS), RATE);
    let floor = DOUBLE_MIN_DELAY_MS * RATE as f32 / 1000.0;
    for _ in 0..12 {
        let delay = attack(&mut doubler);
        assert!((delay - floor).abs() < 0.01, "{delay}");
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn twenty_milliseconds_of_delay_allows_fifteen_of_drift() {
    let settings = on(20.0, DOUBLE_MAX_DRIFT_MS).sanitized();
    assert_eq!(settings.drift_ms, 15.0);
    let mut doubler = Doubler::new(RATE, 1);
    doubler.update(settings, RATE);
    let per_ms = RATE as f32 / 1000.0;
    for _ in 0..12 {
        let delay = attack(&mut doubler);
        assert!(delay >= 5.0 * per_ms - 0.01, "{delay}");
        assert!(delay <= 35.0 * per_ms + 0.01, "{delay}");
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_longest_delay_fits_at_the_highest_rate() {
    let rate = 192_000;
    let mut doubler = Doubler::new(RATE, 0);
    doubler.update(on(DOUBLE_MAX_DELAY_MS, DOUBLE_MAX_DRIFT_MS), rate);
    let most = (DOUBLE_MAX_DELAY_MS + DOUBLE_MAX_DRIFT_MS) * rate as f32 / 1000.0 + 0.5;
    for _ in 0..rate as usize {
        let out = doubler.process([0.25, 0.25]);
        assert!(out[0].is_finite());
        assert!(doubler.delay_samples() < most);
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn settings_are_sanitized() {
    let defaults = DoubleSettings::default();
    assert_eq!((defaults.delay_ms, defaults.drift_ms), (20.0, 2.0));
    assert!(!defaults.enabled);
    let nan = DoubleSettings {
        enabled: true,
        delay_ms: f32::NAN,
        drift_ms: f32::INFINITY,
    }
    .sanitized();
    assert_eq!(nan, on(20.0, 2.0));
    let wide = DoubleSettings {
        enabled: false,
        delay_ms: 500.0,
        drift_ms: 50.0,
    }
    .sanitized();
    assert_eq!((wide.delay_ms, wide.drift_ms), (60.0, 25.0));
    let narrow = on(-3.0, -1.0).sanitized();
    assert_eq!((narrow.delay_ms, narrow.drift_ms), (5.0, 0.0));
    let short = on(5.0, 5.0).sanitized();
    assert_eq!((short.delay_ms, short.drift_ms), (5.0, 0.0));
    let centre = on(20.0, 25.0).sanitized();
    assert_eq!((centre.delay_ms, centre.drift_ms), (20.0, 15.0));
    let long = on(60.0, 5.0).sanitized();
    assert_eq!((long.delay_ms, long.drift_ms), (60.0, 5.0));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn processing_and_changes_allocate_and_free_nothing() {
    let mut doubler = Doubler::new(RATE, 0);
    doubler.update(DoubleSettings::default(), RATE);
    let changes = [
        on(20.0, 2.0),
        on(60.0, 5.0),
        DoubleSettings::default(),
        on(5.0, 0.0),
    ];
    for (index, settings) in changes.into_iter().enumerate() {
        let guard = RtGuard::enter();
        let rate = if index == 2 { 192_000 } else { RATE };
        doubler.update(settings, rate);
        for n in 0..4_800 {
            doubler.process([sine(n), sine(n)]);
        }
        doubler.restart();
        assert_eq!(guard.allocations(), 0);
        assert_eq!(guard.frees(), 0);
        drop(guard);
    }
}

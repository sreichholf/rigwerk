use super::{
    db_to_amp, pole_coeff, GateKey, GatePhase, GateSettings, NoiseGate, DETECTOR_ATTACK_MS,
    DETECTOR_RELEASE_MS,
};
use crate::placement::StagePlacement;

const RATE: u32 = 48_000;

pub fn loud_gate() -> NoiseGate {
    let mut gate = NoiseGate::new(RATE);
    gate.update(
        GateSettings {
            enabled: true,
            threshold_db: -40.0,
            range_db: -60.0,
            hysteresis_db: 6.0,
            attack_ms: 1.0,
            release_ms: 50.0,
            hold_ms: 20.0,
            slot: StagePlacement::Output,
            key: GateKey::Signal,
        },
        RATE,
    );
    gate
}

pub fn run(gate: &mut NoiseGate, amp: f32, samples: usize) {
    for _ in 0..samples {
        let _ = gate.process(amp, amp);
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn db_conversion_matches_amplitude() {
    assert!((db_to_amp(0.0) - 1.0).abs() < 1.0e-6);
    assert!((db_to_amp(-20.0) - 0.1).abs() < 1.0e-6);
    assert!((db_to_amp(-40.0) - 0.01).abs() < 1.0e-6);
    assert!((db_to_amp(-60.0) - 0.001).abs() < 1.0e-6);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn pole_coeff_is_one_at_zero_time_and_decays() {
    let c = pole_coeff(1.0 / RATE as f32, RATE);
    assert!((c - (-1.0f32).exp()).abs() < 1.0e-5);
    assert!(pole_coeff(0.1, RATE) > pole_coeff(0.01, RATE));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn disabled_gate_is_unity() {
    let mut gate = NoiseGate::new(RATE);
    let (l, r) = gate.process(0.5, -0.25);
    assert_eq!((l, r), (0.5, -0.25));
    assert!(!gate.active());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn silence_stays_at_the_range_floor() {
    let mut gate = loud_gate();
    run(&mut gate, 0.0, RATE as usize / 10);
    assert_eq!(gate.phase(), GatePhase::Closed);
    let floor = db_to_amp(-60.0);
    assert!(
        (gate.gain() - floor).abs() < 1.0e-4,
        "gain {} vs floor {}",
        gate.gain(),
        floor
    );
    let (l, _) = gate.process(0.0, 0.0);
    assert!(l.abs() < 1.0e-9);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_loud_signal_opens_toward_unity() {
    let mut gate = loud_gate();
    // 0.25 is well above the -40 dBFS (0.01) open threshold.
    run(&mut gate, 0.25, RATE as usize / 50);
    assert_eq!(gate.phase(), GatePhase::Open);
    assert!(gate.gain() > 0.95, "gain {}", gate.gain());
    let (l, r) = gate.process(0.25, 0.25);
    assert!((l - 0.25 * gate.gain()).abs() < 1.0e-6);
    assert!((r - 0.25 * gate.gain()).abs() < 1.0e-6);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn hysteresis_keeps_a_closed_gate_closed_between_thresholds() {
    let mut gate = loud_gate();
    // -43 dB sits between open (-40) and close (-46).
    let mid = db_to_amp(-43.0);
    run(&mut gate, mid, RATE as usize / 10);
    assert_eq!(gate.phase(), GatePhase::Closed);
    assert!(gate.gain() < 0.05);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn hysteresis_keeps_an_open_gate_open_between_thresholds() {
    let mut gate = loud_gate();
    run(&mut gate, 0.25, RATE as usize / 50);
    assert_eq!(gate.phase(), GatePhase::Open);
    let mid = db_to_amp(-43.0);
    // Long enough that a gate without hysteresis would have closed.  Mid
    // stays above the close threshold, so this must remain Open.
    run(&mut gate, mid, RATE as usize / 10);
    assert_eq!(gate.phase(), GatePhase::Open);
    assert!(gate.gain() > 0.9);
}

/// Silence until the 20 ms detector falls below close (-46 dB from 0.25).
pub fn wait_until_holding(gate: &mut NoiseGate) {
    for _ in 0..(RATE as usize / 10) {
        let _ = gate.process(0.0, 0.0);
        if gate.phase() == GatePhase::Holding || gate.phase() == GatePhase::Closed {
            break;
        }
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn hold_delays_the_close_after_the_signal_drops() {
    let mut gate = loud_gate();
    run(&mut gate, 0.25, RATE as usize / 50);
    assert_eq!(gate.phase(), GatePhase::Open);
    wait_until_holding(&mut gate);
    assert_eq!(gate.phase(), GatePhase::Holding);
    // 20 ms hold is 960 samples; 1200 finishes it.
    run(&mut gate, 0.0, 1_200);
    assert_eq!(gate.phase(), GatePhase::Closed);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn signal_returning_during_hold_reopens() {
    let mut gate = loud_gate();
    run(&mut gate, 0.25, RATE as usize / 50);
    wait_until_holding(&mut gate);
    assert_eq!(gate.phase(), GatePhase::Holding);
    run(&mut gate, 0.25, 50);
    assert_eq!(gate.phase(), GatePhase::Open);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn gain_release_follows_the_time_constant_once_closed() {
    let mut gate = NoiseGate::new(RATE);
    gate.update(
        GateSettings {
            enabled: true,
            hold_ms: 0.0,
            release_ms: 50.0,
            attack_ms: 1.0,
            threshold_db: -40.0,
            range_db: -60.0,
            hysteresis_db: 6.0,
            slot: StagePlacement::Output,
            key: GateKey::Signal,
        },
        RATE,
    );
    run(&mut gate, 0.5, RATE as usize / 20);
    assert_eq!(gate.phase(), GatePhase::Open);
    let open_gain = gate.gain();
    assert!(open_gain > 0.95);

    wait_until_holding(&mut gate);
    // hold_ms is 0, so the phase is Closed once the envelope drops.
    assert_eq!(gate.phase(), GatePhase::Closed);
    // Measure release from a known gain; the envelope is already below close.
    gate.gain = open_gain;
    let release_samples = (0.050 * RATE as f32).round() as usize;
    run(&mut gate, 0.0, release_samples);
    let after_release = gate.gain();
    let floor = db_to_amp(-60.0);
    let expected = floor + (open_gain - floor) / std::f32::consts::E;
    assert!(
        (after_release - expected).abs() < 0.05,
        "release {after_release} vs ~{expected}"
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn attack_rises_most_of_the_way_in_one_time_constant() {
    let mut gate = loud_gate();
    let attack_samples = (0.001 * RATE as f32).round() as usize;
    run(&mut gate, 0.5, attack_samples);
    // One τ from the floor covers ~63% of the gap to unity.
    assert!(
        gate.gain() > 0.55,
        "after one attack τ gain should be well up, got {}",
        gate.gain()
    );
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn stereo_link_uses_the_louder_channel() {
    let mut gate = loud_gate();
    for _ in 0..RATE as usize / 50 {
        let _ = gate.process(0.0, 0.25);
    }
    assert_eq!(gate.phase(), GatePhase::Open);
    assert!(gate.envelope() > db_to_amp(-40.0));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn default_slot_is_output() {
    assert_eq!(GateSettings::default().slot, StagePlacement::Output);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_slot_keeps_the_pre_and_post_tokens() {
    let before = GateSettings {
        slot: StagePlacement::BeforeEffects,
        ..GateSettings::default()
    };
    let after = GateSettings {
        slot: StagePlacement::Output,
        ..GateSettings::default()
    };
    let before = ron::to_string(&before).expect("save");
    let after = ron::to_string(&after).expect("save");
    assert!(before.contains("slot:pre,"), "{before}");
    assert!(after.contains("slot:post,"), "{after}");

    let read: GateSettings = ron::from_str(&before).expect("load");
    assert_eq!(read.slot, StagePlacement::BeforeEffects);
    let read: GateSettings = ron::from_str(r#"(slot:before_effects)"#).expect("load");
    assert_eq!(read.slot, StagePlacement::BeforeEffects);
    let read: GateSettings = ron::from_str(r#"(slot:after_effects)"#).expect("load");
    assert_eq!(read.slot, StagePlacement::AfterEffects);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_unallowed_slot_sanitizes_to_output() {
    for slot in [StagePlacement::Input, StagePlacement::AfterEffects] {
        let gate = GateSettings {
            slot,
            ..GateSettings::default()
        }
        .sanitized();
        assert_eq!(gate.slot, StagePlacement::Output);
    }
    let stray: GateSettings = ron::from_str("(slot:input)").expect("load");
    let saved = ron::to_string(&stray.sanitized()).expect("save");
    assert!(saved.contains("slot:post,"), "{saved}");
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn sanitized_clamps_out_of_range_knobs() {
    let s = GateSettings {
        threshold_db: -200.0,
        range_db: 10.0,
        hysteresis_db: 100.0,
        attack_ms: 0.0,
        release_ms: 9_999.0,
        hold_ms: -5.0,
        ..GateSettings::default()
    }
    .sanitized();
    assert_eq!(s.threshold_db, super::MIN_THRESHOLD_DB);
    assert_eq!(s.range_db, super::MAX_RANGE_DB);
    assert_eq!(s.hysteresis_db, super::MAX_HYSTERESIS_DB);
    assert_eq!(s.attack_ms, super::MIN_ATTACK_MS);
    assert_eq!(s.release_ms, super::MAX_RELEASE_MS);
    assert_eq!(s.hold_ms, super::MIN_HOLD_MS);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn sanitized_replaces_non_finite_knobs() {
    let defaults = GateSettings::default();
    let s = GateSettings {
        threshold_db: f32::NAN,
        range_db: f32::INFINITY,
        hysteresis_db: f32::NEG_INFINITY,
        attack_ms: f32::NAN,
        release_ms: f32::INFINITY,
        hold_ms: f32::NAN,
        ..defaults
    }
    .sanitized();
    assert_eq!(s.threshold_db, defaults.threshold_db);
    assert_eq!(s.range_db, defaults.range_db);
    assert_eq!(s.hysteresis_db, defaults.hysteresis_db);
    assert_eq!(s.attack_ms, defaults.attack_ms);
    assert_eq!(s.release_ms, defaults.release_ms);
    assert_eq!(s.hold_ms, defaults.hold_ms);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
#[allow(clippy::assertions_on_constants)]
pub fn detector_constants_are_sensible() {
    assert!(DETECTOR_ATTACK_MS < DETECTOR_RELEASE_MS);
    assert!(DETECTOR_ATTACK_MS <= 1.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_reduction_is_the_deepest_gain_since_it_was_last_taken() {
    let mut gate = loud_gate();
    run(&mut gate, 0.0, RATE as usize / 10);
    let closed = gate.take_reduction_db();
    assert!((closed - 60.0).abs() < 0.1, "closed {closed}");
    // The opening block still counts the gain it left the floor from.
    run(&mut gate, 0.25, RATE as usize / 50);
    let opening = gate.take_reduction_db();
    assert!(opening > 20.0 && opening < closed, "opening {opening}");
    run(&mut gate, 0.25, RATE as usize / 50);
    let open = gate.take_reduction_db();
    assert!((0.0..0.5).contains(&open), "open {open}");
    assert_eq!(gate.take_reduction_db(), 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_disabled_gate_reduces_nothing() {
    let mut gate = loud_gate();
    run(&mut gate, 0.0, RATE as usize / 10);
    gate.update(
        GateSettings {
            enabled: false,
            ..gate.settings()
        },
        RATE,
    );
    run(&mut gate, 0.0, RATE as usize / 10);
    assert_eq!(gate.take_reduction_db(), 0.0);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_keyed_gate_follows_its_key_not_its_signal() {
    let mut gate = loud_gate();
    gate.update(
        GateSettings {
            key: GateKey::Input,
            ..gate.settings()
        },
        RATE,
    );
    for _ in 0..RATE as usize / 10 {
        let _ = gate.process_keyed(0.25, 0.25, 0.0);
    }
    assert_eq!(gate.phase(), GatePhase::Closed);
    assert!(gate.gain() < 0.01, "gain {}", gate.gain());
    for _ in 0..RATE as usize / 50 {
        let _ = gate.process_keyed(0.0, 0.0, 0.25);
    }
    assert_eq!(gate.phase(), GatePhase::Open);
    assert!(gate.gain() > 0.95, "gain {}", gate.gain());
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_key_that_is_not_a_number_reads_as_silence() {
    let mut gate = loud_gate();
    for _ in 0..RATE as usize / 10 {
        let (left, _) = gate.process_keyed(0.25, 0.25, f32::NAN);
        assert!(left.is_finite());
    }
    assert_eq!(gate.phase(), GatePhase::Closed);
    assert!(gate.envelope().is_finite());
}

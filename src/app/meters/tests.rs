use std::time::{Duration, Instant};

use super::Meters;

/// Two ticks in the same frame hit the floor, so the smoothing never runs
/// against an empty interval.
#[test]
fn two_ticks_in_a_row_report_the_floor() {
    let mut meters = Meters::new();
    meters.tick();
    let dt = meters.tick();
    assert!((dt - 0.001).abs() < 1e-6, "{dt}");
}

/// A stalled frame is capped, so one pass moves the meters by at most a tenth
/// of a second.
#[test]
fn a_long_gap_is_capped() {
    let mut meters = Meters::new();
    meters.last_tick = Instant::now() - Duration::from_secs(1);
    let dt = meters.tick();
    assert!((dt - 0.1).abs() < 1e-6, "{dt}");
}

/// Runs `seconds` of frames at 10 Hz with the input peaking at `peak`.
fn play(meters: &mut Meters, peak: f32, seconds: f32) {
    meters.scope_in.fill(0.0);
    meters.scope_in[0] = peak;
    for _ in 0..(seconds * 10.0).round() as usize {
        meters.update_scope_zoom(0.1);
    }
}

#[test]
fn a_quiet_input_is_zoomed_up_to_the_cap() {
    let mut meters = Meters::new();
    play(&mut meters, 0.01, 6.0);
    assert_eq!(meters.scope_zoom_db, super::SCOPE_ZOOM_MAX_DB);
    assert_eq!(meters.scope_zoom_label(), Some(32));
}

#[test]
fn a_loud_peak_drops_the_zoom_in_one_frame() {
    let mut meters = Meters::new();
    play(&mut meters, 0.05, 6.0);
    play(&mut meters, 0.8, 0.1);
    assert_eq!(meters.scope_zoom_db, 0.0);
    assert_eq!(meters.scope_zoom_label(), None);
}

#[test]
fn a_negative_peak_counts_as_much_as_a_positive_one() {
    let mut meters = Meters::new();
    play(&mut meters, 0.05, 6.0);
    play(&mut meters, -0.8, 0.1);
    assert_eq!(meters.scope_zoom_db, 0.0);
}

/// A pause between notes shorter than the hold leaves the zoom alone.
#[test]
fn the_zoom_holds_for_a_second_and_then_rises_at_the_release_rate() {
    let mut meters = Meters::new();
    play(&mut meters, 0.8, 0.1);
    play(&mut meters, 0.05, 0.9);
    assert_eq!(meters.scope_zoom_db, 0.0, "rose inside the hold");
    play(&mut meters, 0.05, 1.1);
    let zoom = meters.scope_zoom_db;
    assert!(
        (5.0..=7.0).contains(&zoom),
        "{zoom} dB a second after the hold"
    );
}

/// Strums near the fill keep re-arming the hold, so the zoom does not
/// creep up between them.
#[test]
fn steady_strums_keep_the_zoom() {
    let mut meters = Meters::new();
    play(&mut meters, 0.1, 6.0);
    let settled = meters.scope_zoom_db;
    for _ in 0..10 {
        play(&mut meters, 0.1, 0.1);
        play(&mut meters, 0.02, 0.7);
    }
    assert_eq!(meters.scope_zoom_db, settled);
}

/// The zoomed peak sits below full scale, so the trace does not clip.
#[test]
fn the_zoomed_input_keeps_headroom() {
    let mut meters = Meters::new();
    play(&mut meters, 0.1, 6.0);
    let height = 0.1 * meters.scope_zoom();
    assert!((0.75..=0.85).contains(&height), "{height}");
    assert_eq!(meters.scope_zoom_label(), Some(8));
}

#[test]
fn a_reset_returns_to_true_scale() {
    let mut meters = Meters::new();
    play(&mut meters, 0.05, 6.0);
    meters.reset_scope_zoom();
    assert_eq!(meters.scope_zoom(), 1.0);
}

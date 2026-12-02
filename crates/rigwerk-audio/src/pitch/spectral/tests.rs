use super::*;

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn any_sequence_of_the_two_windows_overlap_adds_to_one_at_the_hop() {
    // Which window each frame uses: bit `frame` of the pattern.
    let patterns: [u64; 4] = [0, u64::MAX, 0x5555_5555_5555_5555, 0x0f0f_3c3c_00ff_0f0f];
    for mode in PitchMode::ALL {
        for rate in [48_000, 96_000, 192_000] {
            let windows = windows_for(mode, rate);
            let Spec { na, ns, hop, .. } = windows[0].spec;
            for pattern in patterns {
                let mut sum = vec![0.0f64; ns + hop];
                // A frame's synthesis window covers its samples na − ns … na − 1.
                for frame in 0..ns / hop + 1 {
                    let w = &windows[((pattern >> (frame % 64)) & 1) as usize];
                    for j in 0..ns {
                        let product = w.wa[na - ns + j] as f64 * w.ws[j] as f64;
                        if let Some(slot) = sum.get_mut(frame * hop + j) {
                            *slot += product;
                        }
                    }
                }
                for (i, value) in sum[ns - hop..ns].iter().enumerate() {
                    assert!(
                        (value - 1.0).abs() < 1e-5,
                        "{mode:?} @{rate} {pattern:x}: wa·ws sums to {value} at {i}"
                    );
                }
            }
        }
    }
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_short_window_is_zero_before_its_support() {
    for mode in PitchMode::ALL {
        let [long, short] = windows_for(mode, 48_000);
        let Spec { na, .. } = long.spec;
        assert_eq!(long.support, na);
        assert!(short.wa[..na - short.support].iter().all(|&w| w == 0.0));
        assert!(short.wa[na - short.support] > 0.0);
    }
}

/// `late` as `track_peaks` computes it for the last frame's strongest
/// peak (a frame falls on the last sample), and whether that frame took
/// the short window.
pub fn late_of_strongest_peak(mode: PitchMode, input: &[f32]) -> (f32, bool) {
    let mut states = SpectralStates::new(48_000);
    let state = &mut states.modes[mode.index()];
    let hop = state.spec.hop;
    assert_eq!(input.len() % hop, 0);
    for (i, &x) in input.iter().enumerate() {
        state.tick(x, (i + 1) % hop == 0, &mut states.scratch);
    }
    let peak = state.prev_peaks[..state.n_prev]
        .iter()
        .max_by(|a, b| state.power[a.bin as usize].total_cmp(&state.power[b.bin as usize]))
        .expect("a peak");
    let centre = state.centre(peak.lo as usize, peak.hi as usize);
    let late = (centre - state.window().cog) * state.spec.na as f32;
    (late, state.short)
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_steady_sinusoid_sits_at_its_windows_energy_centre_and_a_burst_is_late() {
    let tone = |len: usize| -> Vec<f32> {
        (0..len)
            .map(|i| 0.5 * (TAU * 440.0 * i as f64 / 48_000.0).sin() as f32)
            .collect()
    };
    for mode in PitchMode::ALL {
        let Spec {
            na, short, ns, hop, ..
        } = mode.spec(48_000);
        let (late, was_short) = late_of_strongest_peak(mode, &tone(8 * na));
        assert!(!was_short, "{mode:?}: a steady tone took the short window");
        assert!(late.abs() < 0.01 * ns as f32, "{mode:?} long: {late:.1}");
        // Steady over the short window's whole support, still on it.
        let mut input = vec![0.0f32; 4 * na];
        input.extend(tone(short + 2 * hop));
        let (late, was_short) = late_of_strongest_peak(mode, &input);
        assert!(was_short, "{mode:?}: a new tone kept the long window");
        assert!(late.abs() < 0.01 * ns as f32, "{mode:?} short: {late:.1}");
        // A tone in the newest half `Ns` only.
        let mut input = vec![0.0f32; 4 * na];
        input.extend(tone(ns / 2));
        let (late, _) = late_of_strongest_peak(mode, &input);
        assert!(late > ATTACK_LATE * ns as f32, "{mode:?} burst: {late:.1}");
    }
}

/// A glide that lands on unison slews the level trim back to 1.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_glide_back_to_unison_does_not_step_the_trim() {
    let rate = 48_000;
    let chord = |t: usize| {
        let s = t as f64 / rate as f64;
        let partial = |freq: f64, amp: f64| amp * (std::f64::consts::TAU * freq * s).sin();
        (partial(82.4, 0.2) + partial(123.5, 0.15) + partial(164.8, 0.1)) as f32
    };
    for mode in PitchMode::ALL {
        let mut states = SpectralStates::new(rate);
        let state = &mut states.modes[mode.index()];
        let hop = state.spec.hop;
        state.set_octaves(-7.0 / 12.0, true);
        let mut t = 0;
        let mut tick = |state: &mut ModeState| {
            state.tick(chord(t), (t + 1) % hop == 0, &mut states.scratch);
            t += 1;
        };
        for _ in 0..rate {
            tick(state);
        }
        state.set_octaves(0.0, false);
        let mut before = state.trim;
        while state.octaves != 0.0 {
            before = state.trim;
            tick(state);
        }
        assert!(
            (state.trim - before).abs() < 1e-3,
            "{mode:?}: {before} to {}",
            state.trim
        );
    }
}

/// A lobe past the fit's span: the nearest probe is the answer, not the
/// neighbour a parabola through the inner three falls back to.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_lobe_past_the_fit_span_lands_on_the_nearest_probe() {
    for mode in PitchMode::ALL {
        for windows in windows_for(mode, 48_000) {
            let width = (windows.spec.n / windows.support).max(1);
            let (k, lo) = (40usize, 40 - width);
            for truth in [-2.5f64, -1.5, 1.5, 2.5] {
                let bins: Vec<Complex32> = (lo..=k + width)
                    .map(|j| Complex32::new(0.3, 0.4) * windows.lobe(j as f64 - k as f64 - truth))
                    .collect();
                let (k0, _) = windows.fit(&bins, lo, k as f64, 1.0, FIT_GRID);
                assert!(
                    (k0 - k as f64 - truth.signum()).abs() < 1e-9,
                    "{mode:?} support {}: a lobe at {truth:+} fits at {:+.3}",
                    windows.support,
                    k0 - k as f64
                );
            }
        }
    }
}

use super::{db_to_amp, pole_coeff};

const RATE: u32 = 48_000;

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

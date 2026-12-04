//! Level and time-constant maths the gate and the compressor share.

pub(crate) fn finite_or(value: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

#[inline]
pub(crate) fn db_to_amp(db: f32) -> f32 {
    10.0f32.powf(db / 20.0)
}

/// `exp(-1 / (τ · fs))`.  Knobs are that time constant, not a 10-90% rise.
#[inline]
pub(crate) fn pole_coeff(seconds: f32, sample_rate: u32) -> f32 {
    let samples = (seconds * sample_rate as f32).max(1.0e-6);
    (-1.0 / samples).exp()
}

#[cfg(test)]
pub mod tests;

use super::{QuantumInfo, PIPEWIRE_LOW_QUANTUM};

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_equal_period_and_quantum_fit() {
    let info = QuantumInfo::assess(true, 64, 48_000, 64);
    assert!(info.low_latency);
    assert!(info.fits);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_alsa_period_that_divides_the_quantum_fits() {
    let info = QuantumInfo::assess(true, PIPEWIRE_LOW_QUANTUM, 48_000, 32);
    assert!(info.fits);
    assert!(info.note.contains("fits 2"));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_coarser_alsa_period_is_reported_as_a_collision() {
    let info = QuantumInfo::assess(true, 64, 48_000, 128);
    assert!(!info.fits);
    assert!(info.note.contains("larger than the PipeWire graph buffer"));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_period_that_does_not_divide_the_quantum_is_reported() {
    let info = QuantumInfo::assess(true, 64, 48_000, 48);
    assert!(!info.fits);
    assert!(info.note.contains("does not divide"));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_large_quantum_is_marked_as_shared_not_low_latency() {
    let info = QuantumInfo::assess(true, 1024, 48_000, 64);
    assert!(!info.low_latency);
    assert!(info.note.contains("shared desktop size"));
    assert!(info.note.contains("not the clock output"));
    assert!(info.note.contains("shared"));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn an_unreadable_quantum_says_so_instead_of_pretending() {
    let info = QuantumInfo::assess(false, 0, 0, 128);
    assert!(!info.available);
    assert!(!info.fits);
    assert!(info.note.contains("could not be read"));
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_reported_step_replaces_the_request_and_keeps_the_node_rate() {
    let info = QuantumInfo::assess(true, 1024, 48_000, 64);
    assert!(!info.low_latency);
    let actual = info.with_quantum(128, 96_000);
    assert_eq!(actual.quantum, 128);
    assert_eq!(actual.rate, 96_000);
    assert!(actual.low_latency, "128 at 96 kHz is a low-latency graph");
    assert_eq!(
        info.with_quantum(0, 96_000).quantum,
        1024,
        "an absent step is not a reading"
    );
}

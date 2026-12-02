use super::contain;

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_body_that_returns_is_not_a_failure() {
    let mut ran = false;

    assert!(!contain(|| ran = true));
    assert!(ran);
}

#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn a_panicking_body_is_caught() {
    assert!(contain(|| panic!("a plugin failed inside the callback")));
}

/// The caller's next statements still run: that is the silence-and-flag path.
#[cfg_attr(not(all(feature = "test-support", not(test))), test)]
pub fn the_caller_continues_after_a_caught_panic() {
    let mut silenced = false;

    if contain(|| panic!("a plugin failed inside the callback")) {
        silenced = true;
    }

    assert!(silenced);
}

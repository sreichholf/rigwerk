//! A chain skip is a busy lock; an effect skip is a pause.  The audio
//! thread writes these and never reads them back.

/// The lock skips one path or effect saw.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LockStats {
    pub attempts: u64,
    pub skips: u64,
}

impl LockStats {
    /// The skips, never more than the attempts: a reset racing the audio
    /// thread can zero the attempts after a skip was counted.
    pub fn skipped(&self) -> u64 {
        self.skips.min(self.attempts)
    }

    /// The skips as a share of the attempts (0 before any attempt).
    pub fn share(&self) -> f32 {
        if self.attempts == 0 {
            0.0
        } else {
            self.skipped() as f32 / self.attempts as f32
        }
    }
}

//! The power envelope an onset is decided on.
//!
//! A fast envelope has to clear a slow one and the loudest 1 ms block in
//! a recent window.  A low note's own peaks, once a period down to about
//! 22 Hz, sit in that window and never count.  The newest blocks are left
//! out, so the jump is not the reference it has to beat.

/// Fast envelope, slow envelope, and the hold-off.  The floor inside
/// [`Envelope::onset`] is about −80 dBFS.
pub(crate) const FAST_SECONDS: f32 = 0.001;
pub(crate) const SLOW_SECONDS: f32 = 0.020;
pub(crate) const HOLDOFF_SECONDS: f32 = 0.030;

const ONSET_RATIO: f32 = 4.0;
const ONSET_FLOOR: f32 = 1e-8;
const PEAK_RATIO: f32 = 2.0;
/// Still ahead of the slow envelope.  Tight will not start a periodic
/// splice while this holds: a nearer head would read the attack early.
const RISING_RATIO: f32 = 2.0;
const PEAK_WINDOW: usize = 45;
const PEAK_SKIP: usize = 2;
const PEAK_BLOCKS: usize = 64;

const _: () = assert!(PEAK_BLOCKS >= PEAK_WINDOW);

/// One band: the fast and the slow power envelope, each 1 ms block's
/// loudest fast envelope (a ring), the running block and its position,
/// and the loudest of the window.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Envelope {
    fast: f32,
    slow: f32,
    peaks: [f32; PEAK_BLOCKS],
    block: f32,
    pos: usize,
    count: usize,
    held: f32,
}

impl Default for Envelope {
    fn default() -> Self {
        Self {
            fast: 0.0,
            slow: 0.0,
            peaks: [0.0; PEAK_BLOCKS],
            block: 0.0,
            pos: 0,
            count: 0,
            held: 0.0,
        }
    }
}

impl Envelope {
    pub(crate) fn slow(&self) -> f32 {
        self.slow
    }

    /// One sample's power `p`; `len` samples make a block.
    #[inline]
    pub(crate) fn feed(&mut self, p: f32, fast: f32, slow: f32, len: usize) {
        self.fast += (p - self.fast) * fast;
        self.slow += (p - self.slow) * slow;
        self.block = self.block.max(self.fast);
        self.pos += 1;
        if self.pos >= len {
            self.push();
        }
    }

    /// Closes a block and takes the window's loudest, the newest
    /// [`PEAK_SKIP`] blocks left out.
    fn push(&mut self) {
        self.peaks[self.count % PEAK_BLOCKS] = self.block;
        self.count += 1;
        self.block = 0.0;
        self.pos = 0;
        let from = self.count.saturating_sub(PEAK_WINDOW);
        let to = self.count.saturating_sub(PEAK_SKIP);
        self.held = (from..to)
            .map(|i| self.peaks[i % PEAK_BLOCKS])
            .fold(0.0, f32::max);
    }

    #[inline]
    pub(crate) fn onset(&self) -> bool {
        self.fast > ONSET_RATIO * self.slow + ONSET_FLOOR && self.fast > PEAK_RATIO * self.held
    }

    #[inline]
    pub(crate) fn rising(&self) -> bool {
        self.fast > RISING_RATIO * self.slow + ONSET_FLOOR && self.fast > self.held
    }
}

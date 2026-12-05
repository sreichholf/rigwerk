//! File input: a WAV the paths hear in place of the input device, which
//! stays open as the clock.  The `rigwerk-file` thread decodes into the
//! feed's SPSC ring; the input callback only pops.
//!
//! A seek, a new file or a new run rate is a generation handshake.  The
//! reader seeks and publishes the generation, the callback drops what is
//! queued and acknowledges, and only then does the reader push again.  No
//! frame from before a seek plays after it, and none after it is dropped.
//! The reader stores `adopted` and `out_rate` after `pushing` and the
//! callback loads them before it, so a value it sees is never older than
//! the queue it acknowledges.
//!
//! A file at another rate is resampled on the reader to the run rate.  The
//! ring then holds run-rate frames; positions stay in the file's frames,
//! mapped through the ratio.  A loop wrap feeds the same resampler.
//!
//! The reader runs up to the ring's length ahead, so it always queues the
//! next pass at the end and the callback decides Loop when playback gets
//! there: with Loop off it stops on the ring frame where the file ends.
//!
//! The reader holds a `Weak` feed, so it ends with the run that owns it.

use std::collections::VecDeque;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread;
use std::time::Duration;

use super::resampler::FrameResampler;

/// About 1.4 s at 48 kHz.
pub const FILE_RING_FRAMES: usize = 1 << 16;
const CHUNK_FRAMES: usize = 4096;
const READER_POLL: Duration = Duration::from_millis(2);
/// `end_after` while the reader may push more.
const OPEN_ENDED: u64 = u64::MAX;
/// Queued frames before a parked file counts as ready to start.
const READY_FRAMES: u64 = 8192;
/// `start_mark` while no take start is waiting for the mixer.
const NO_MARK: u64 = u64::MAX;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputFileInfo {
    pub path: PathBuf,
    pub rate: u32,
    pub channels: u16,
    pub frames: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputFileStatus {
    pub file: Option<InputFileInfo>,
    /// While a seek is pending, its target.
    pub position: u64,
    pub playing: bool,
    pub ended: bool,
    /// Settled and queued deep enough that a start plays from the first
    /// block.
    pub ready: bool,
    /// The rate the paths run at.  A file at another rate is resampled to it.
    pub run_rate: u32,
}

/// A WAV opened for the reader.  Opened on the UI thread, so a bad file
/// is refused before anything is queued.
pub struct WavSource {
    reader: hound::WavReader<BufReader<File>>,
    info: InputFileInfo,
    float: bool,
    int_scale: f32,
    raw: Vec<f32>,
}

impl WavSource {
    pub fn open(path: &Path) -> Result<Self, String> {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let reader = hound::WavReader::open(path).map_err(|error| match error {
            hound::Error::IoError(error) => format!("Cannot open {name}: {error}"),
            other => format!("{name} is not a WAV file RigWerk can play: {other}"),
        })?;
        let spec = reader.spec();
        if spec.channels == 0 || spec.sample_rate == 0 {
            return Err(format!("{name} has no audio"));
        }
        let float = spec.sample_format == hound::SampleFormat::Float;
        let int_scale = if float {
            1.0
        } else {
            1.0 / (1u64 << (spec.bits_per_sample.clamp(1, 32) - 1)) as f32
        };
        Ok(Self {
            info: InputFileInfo {
                path: path.to_path_buf(),
                rate: spec.sample_rate,
                channels: spec.channels,
                frames: u64::from(reader.duration()),
            },
            reader,
            float,
            int_scale,
            raw: Vec::new(),
        })
    }

    pub fn info(&self) -> &InputFileInfo {
        &self.info
    }

    fn seek(&mut self, frame: u64) -> bool {
        let frame = u32::try_from(frame).unwrap_or(u32::MAX);
        self.reader.seek(frame).is_ok()
    }

    /// Up to `frames` stereo pairs into `out`.  A mono file is In 1 only.
    /// Short on a read error or a truncated file.
    fn read(&mut self, out: &mut Vec<f32>, frames: usize) -> usize {
        let channels = usize::from(self.info.channels);
        let wanted = frames * channels;
        self.raw.clear();
        if self.float {
            for sample in self.reader.samples::<f32>().take(wanted) {
                match sample {
                    Ok(sample) => self.raw.push(sample),
                    Err(_) => break,
                }
            }
        } else {
            for sample in self.reader.samples::<i32>().take(wanted) {
                match sample {
                    Ok(sample) => self.raw.push(sample as f32 * self.int_scale),
                    Err(_) => break,
                }
            }
        }
        out.clear();
        for frame in self.raw.chunks_exact(channels) {
            out.push(frame[0]);
            out.push(if channels > 1 { frame[1] } else { 0.0 });
        }
        out.len() / 2
    }
}

pub struct FileFeed {
    /// Interleaved pairs.  The reader writes `head`, the callback `tail`.
    ring: Box<[AtomicU32]>,
    head: AtomicU64,
    tail: AtomicU64,
    /// File mode: the paths get this feed, never the device.
    active: AtomicBool,
    playing: AtomicBool,
    looping: AtomicBool,
    seek_to: AtomicU64,
    requested: AtomicU64,
    /// The reader's generation.  `rate`, `frames`, `start` and `end_after`
    /// are stored before it.
    pushing: AtomicU64,
    /// The `requested` this generation answers.
    adopted: AtomicU64,
    /// The rate this generation's frames play at.
    out_rate: AtomicU32,
    /// The callback's rate, for the reader.  0 until a block has run.
    run_rate: AtomicU32,
    /// The file's own.  0 while no file is loaded.
    rate: AtomicU32,
    frames: AtomicU64,
    start: AtomicU64,
    /// Ring frames of this generation the reader will push in all, short
    /// of the file's end on a truncated file.
    end_after: AtomicU64,
    /// The callback's generation.
    acked: AtomicU64,
    popped: AtomicU64,
    position: AtomicU64,
    ended: AtomicBool,
    /// Start in the first block a take records, from where the file stands.
    start_with_take: AtomicBool,
    /// The bridge ring's head when that block began, for the clock mixer.
    start_mark: AtomicU64,
    /// The UI thread hands a new file over here.  The callback never
    /// touches it.
    pending: Mutex<Option<WavSource>>,
    reader_started: AtomicBool,
}

impl Default for FileFeed {
    fn default() -> Self {
        Self::new()
    }
}

impl FileFeed {
    pub fn new() -> Self {
        Self {
            ring: (0..FILE_RING_FRAMES * 2)
                .map(|_| AtomicU32::new(0))
                .collect(),
            head: AtomicU64::new(0),
            tail: AtomicU64::new(0),
            active: AtomicBool::new(false),
            playing: AtomicBool::new(false),
            looping: AtomicBool::new(false),
            seek_to: AtomicU64::new(0),
            requested: AtomicU64::new(0),
            pushing: AtomicU64::new(0),
            adopted: AtomicU64::new(0),
            out_rate: AtomicU32::new(0),
            run_rate: AtomicU32::new(0),
            rate: AtomicU32::new(0),
            frames: AtomicU64::new(0),
            start: AtomicU64::new(0),
            end_after: AtomicU64::new(0),
            acked: AtomicU64::new(0),
            popped: AtomicU64::new(0),
            position: AtomicU64::new(0),
            ended: AtomicBool::new(false),
            start_with_take: AtomicBool::new(false),
            start_mark: AtomicU64::new(NO_MARK),
            pending: Mutex::new(None),
            reader_started: AtomicBool::new(false),
        }
    }

    /// Parks at `start`, paused, and starts the reader the first time.
    pub fn load(self: &Arc<Self>, source: WavSource, start: u64) -> Result<(), String> {
        self.playing.store(false, Ordering::Relaxed);
        // Blocks only on the reader's brief take, and recovers a poisoned
        // lock, so the file is never dropped.
        *self.pending.lock().unwrap_or_else(PoisonError::into_inner) = Some(source);
        self.seek(start);
        if !self.reader_started.swap(true, Ordering::AcqRel) {
            let feed = Arc::downgrade(self);
            if let Err(error) = thread::Builder::new()
                .name("rigwerk-file".to_owned())
                .spawn(move || run_reader(feed))
            {
                self.reader_started.store(false, Ordering::Release);
                return Err(format!("Could not start the file reader: {error}"));
            }
        }
        Ok(())
    }

    pub fn seek(&self, frame: u64) {
        self.seek_to.store(frame, Ordering::Relaxed);
        self.requested.fetch_add(1, Ordering::Release);
    }

    pub fn set_active(&self, on: bool) {
        self.active.store(on, Ordering::Relaxed);
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    pub fn set_playing(&self, playing: bool) {
        self.playing.store(playing, Ordering::Release);
    }

    pub fn set_start_with_take(&self, on: bool) {
        self.start_with_take.store(on, Ordering::Release);
    }

    /// Clears a pending start and says whether one was waiting.  If the
    /// callback already fired it, the mixer releases the take at the mark.
    pub fn cancel_start_with_take(&self) -> bool {
        self.start_with_take.swap(false, Ordering::AcqRel)
    }

    /// Clock mixer side.  The ring index of the frame a held take starts
    /// on, once.
    pub fn take_start_mark(&self) -> Option<u64> {
        match self.start_mark.swap(NO_MARK, Ordering::AcqRel) {
            NO_MARK => None,
            mark => Some(mark),
        }
    }

    pub fn set_looping(&self, looping: bool) {
        self.looping.store(looping, Ordering::Relaxed);
    }

    pub fn is_looping(&self) -> bool {
        self.looping.load(Ordering::Relaxed)
    }

    fn settled(&self) -> bool {
        self.requested.load(Ordering::Acquire) == self.adopted.load(Ordering::Acquire)
            && self.pushing.load(Ordering::Acquire) == self.acked.load(Ordering::Acquire)
    }

    /// The queue is at `run_rate`, or the callback has not said its rate.
    fn plays_at(&self, out_rate: u32, run_rate: u32) -> bool {
        self.rate.load(Ordering::Relaxed) != 0 && (run_rate == 0 || out_rate == run_rate)
    }

    /// The pending seek's target, or where the callback is.
    pub fn shown_position(&self) -> u64 {
        if self.settled() {
            self.position.load(Ordering::Relaxed)
        } else {
            self.seek_to.load(Ordering::Relaxed)
        }
    }

    pub fn status(&self, file: Option<InputFileInfo>, run_rate: u32) -> InputFileStatus {
        let settled = self.settled();
        let queued = self
            .head
            .load(Ordering::Acquire)
            .wrapping_sub(self.tail.load(Ordering::Acquire));
        let reached_end = self.reached_end();
        let current = self.plays_at(
            self.out_rate.load(Ordering::Acquire),
            self.run_rate.load(Ordering::Relaxed),
        );
        let position = self.shown_position();
        let frames = self.frames.load(Ordering::Relaxed);
        // Parked at the end by a seek or a reload, so Play and a take start
        // from 0:00.  A looping file wraps there unless its reader is done.
        let parked_at_end = frames > 0
            && position >= frames
            && (!self.looping.load(Ordering::Relaxed) || reached_end);
        InputFileStatus {
            file,
            position,
            playing: self.playing.load(Ordering::Relaxed),
            ended: settled && (self.ended.load(Ordering::Relaxed) || parked_at_end),
            ready: settled && current && (queued >= READY_FRAMES || reached_end),
            run_rate,
        }
    }

    /// Callback side, once per block.  `None` in Device mode.  Until the
    /// reader has rebuilt for a new `run_rate`, the file plays silence.
    ///
    /// A waiting take start fires only on a settled, queued file, so the
    /// block it marks holds the file's frames from its first sample on.
    pub fn begin_block(
        &self,
        run_rate: u32,
        take_recording: bool,
        ring_head: u64,
    ) -> Option<FileBlock> {
        if run_rate != 0 && self.run_rate.load(Ordering::Relaxed) != run_rate {
            self.run_rate.store(run_rate, Ordering::Relaxed);
        }
        let adopted = self.adopted.load(Ordering::Acquire);
        let out_rate = self.out_rate.load(Ordering::Acquire);
        let pushing = self.pushing.load(Ordering::Acquire);
        if pushing != self.acked.load(Ordering::Relaxed) {
            // Everything still queued is from an older generation.
            self.tail
                .store(self.head.load(Ordering::Acquire), Ordering::Release);
            self.popped.store(0, Ordering::Relaxed);
            self.ended.store(false, Ordering::Relaxed);
            self.position
                .store(self.start.load(Ordering::Relaxed), Ordering::Relaxed);
            self.acked.store(pushing, Ordering::Release);
        }
        if !self.active.load(Ordering::Relaxed) {
            return None;
        }
        // Read before `requested`: a play pressed after a seek then sees
        // that seek pending.
        let mut wanted = self.playing.load(Ordering::Acquire);
        let tail = self.tail.load(Ordering::Relaxed);
        let current = self.plays_at(out_rate, run_rate);
        let settled = self.requested.load(Ordering::Acquire) == adopted;
        let queued = self.head.load(Ordering::Acquire).wrapping_sub(tail);
        let looping = self.looping.load(Ordering::Relaxed);
        if take_recording
            && settled
            && current
            && self.start_with_take.load(Ordering::Acquire)
            && (wanted || queued >= READY_FRAMES || self.reached_end())
        {
            let frames = self.frames.load(Ordering::Relaxed);
            if !looping && frames > 0 && self.start.load(Ordering::Relaxed) >= frames {
                // Rec pressed while a seek to the end is still settling:
                // start the take from 0:00, as a settled park does.
                self.seek(0);
            } else {
                self.start_with_take.store(false, Ordering::Relaxed);
                self.playing.store(true, Ordering::Relaxed);
                self.start_mark.store(ring_head, Ordering::Release);
                wanted = true;
            }
        }
        let playing = settled && current && wanted;
        let limit = self.limit(looping);
        let popped = self.popped.load(Ordering::Relaxed);
        let available = if playing {
            queued.min(limit.saturating_sub(popped))
        } else {
            0
        };
        Some(FileBlock {
            tail,
            available,
            taken: 0,
            playing,
            limit,
        })
    }

    pub fn end_block(&self, block: FileBlock) {
        if !block.playing {
            return;
        }
        if block.taken > 0 {
            self.tail
                .store(block.tail.wrapping_add(block.taken), Ordering::Release);
        }
        let popped = self.popped.load(Ordering::Relaxed) + block.taken;
        self.popped.store(popped, Ordering::Relaxed);
        let ended = popped >= block.limit.min(self.end_after.load(Ordering::Acquire));
        if ended {
            self.playing.store(false, Ordering::Relaxed);
            self.ended.store(true, Ordering::Relaxed);
        }
        let frames = self.frames.load(Ordering::Relaxed);
        let at = self.start.load(Ordering::Relaxed) + self.file_frames(popped);
        let position = if ended || frames == 0 {
            at.min(frames)
        } else {
            at % frames
        };
        self.position.store(position, Ordering::Relaxed);
    }

    /// Ring frames of this generation as file frames.
    fn file_frames(&self, ring_frames: u64) -> u64 {
        let rate = self.rate.load(Ordering::Relaxed);
        let out_rate = self.out_rate.load(Ordering::Relaxed);
        if rate == out_rate || out_rate == 0 {
            return ring_frames;
        }
        (u128::from(ring_frames) * u128::from(rate) / u128::from(out_rate)) as u64
    }

    /// The ring frames of this generation playback may reach.  Without a
    /// loop, the end of the pass it is in; an end it reached while looping
    /// already wrapped.
    fn limit(&self, looping: bool) -> u64 {
        let end_after = self.end_after.load(Ordering::Acquire);
        let frames = self.frames.load(Ordering::Relaxed);
        if looping || frames == 0 {
            return end_after;
        }
        let popped = self.popped.load(Ordering::Relaxed);
        let start = self.start.load(Ordering::Relaxed);
        let end = if popped == 0 {
            frames
        } else {
            ((start + self.file_frames(popped)) / frames + 1) * frames
        };
        end_after.min(self.ring_frames(end.saturating_sub(start)))
    }

    /// File frames from `start` as the ring frames that read before them.
    fn ring_frames(&self, file_frames: u64) -> u64 {
        let rate = self.rate.load(Ordering::Relaxed);
        let out_rate = self.out_rate.load(Ordering::Relaxed);
        if rate == out_rate || out_rate == 0 || rate == 0 {
            return file_frames;
        }
        (u128::from(file_frames) * u128::from(out_rate)).div_ceil(u128::from(rate)) as u64
    }

    fn reached_end(&self) -> bool {
        self.end_after.load(Ordering::Acquire) != OPEN_ENDED
    }

    fn free_frames(&self) -> usize {
        let queued = self
            .head
            .load(Ordering::Relaxed)
            .wrapping_sub(self.tail.load(Ordering::Acquire));
        FILE_RING_FRAMES.saturating_sub(queued as usize)
    }

    fn push(&self, pairs: &[f32]) {
        let mut head = self.head.load(Ordering::Relaxed);
        for pair in pairs.chunks_exact(2) {
            let index = (head % FILE_RING_FRAMES as u64) as usize * 2;
            self.ring[index].store(pair[0].to_bits(), Ordering::Relaxed);
            self.ring[index + 1].store(pair[1].to_bits(), Ordering::Relaxed);
            head = head.wrapping_add(1);
        }
        self.head.store(head, Ordering::Release);
    }
}

/// One callback block's view of the ring.  No allocation, no lock.
pub struct FileBlock {
    tail: u64,
    available: u64,
    taken: u64,
    playing: bool,
    /// [`FileFeed::limit`] under the Loop flag this block began with.
    limit: u64,
}

impl FileBlock {
    /// Silence once the queue runs dry.
    pub fn next(&mut self, feed: &FileFeed) -> (f32, f32) {
        if self.taken >= self.available {
            return (0.0, 0.0);
        }
        let index = (self.tail.wrapping_add(self.taken) % FILE_RING_FRAMES as u64) as usize * 2;
        self.taken += 1;
        (
            f32::from_bits(feed.ring[index].load(Ordering::Relaxed)),
            f32::from_bits(feed.ring[index + 1].load(Ordering::Relaxed)),
        )
    }
}

fn run_reader(feed: Weak<FileFeed>) {
    let mut reader = FileReader::default();
    loop {
        let Some(feed) = feed.upgrade() else {
            return;
        };
        let worked = reader.step(&feed);
        drop(feed);
        if !worked {
            thread::sleep(READER_POLL);
        }
    }
}

/// The reader thread's state.  Tests drive [`Self::step`] directly.
#[derive(Default)]
pub struct FileReader {
    source: Option<WavSource>,
    /// The `requested` adopted last.
    request: u64,
    generation: u64,
    /// The file frame the next read starts at.
    at: u64,
    pushed: u64,
    done: bool,
    out_rate: u32,
    /// `None` while the file plays at its own rate, bit for bit.
    resampler: Option<FrameResampler>,
    /// Decoded file frames the resampler has not fetched.
    queue: VecDeque<(f32, f32)>,
    /// File frames decoded in this generation.
    decoded: u64,
    /// `decoded` once the file has no more for this generation.
    decode_end: Option<u64>,
    pairs: Vec<f32>,
    scratch: Vec<f32>,
}

impl FileReader {
    /// False when there was nothing to do.
    pub fn step(&mut self, feed: &FileFeed) -> bool {
        let requested = feed.requested.load(Ordering::Acquire);
        if requested != self.request {
            self.adopt(feed, requested, feed.seek_to.load(Ordering::Relaxed));
            return true;
        }
        if self.source.is_some() && self.wanted_rate(feed) != self.out_rate {
            // Picks up where the callback stands.
            let target = if feed.acked.load(Ordering::Acquire) == self.generation {
                feed.position.load(Ordering::Relaxed)
            } else {
                feed.start.load(Ordering::Relaxed)
            };
            self.adopt(feed, requested, target);
            return true;
        }
        if self.done || feed.acked.load(Ordering::Acquire) != self.generation {
            return false;
        }
        let free = feed.free_frames();
        if free == 0 {
            return false;
        }
        if self.resampler.is_some() {
            self.resample(feed, free.min(CHUNK_FRAMES));
            return true;
        }
        let Some(source) = self.source.as_mut() else {
            return false;
        };
        let frames = source.info.frames;
        if self.at >= frames {
            if frames > 0 && source.seek(0) {
                self.at = 0;
            } else {
                self.finish(feed);
                return true;
            }
        }
        let count = free.min(CHUNK_FRAMES).min((frames - self.at) as usize);
        let read = source.read(&mut self.scratch, count);
        feed.push(&self.scratch[..read * 2]);
        self.pushed += read as u64;
        self.at += read as u64;
        if read < count {
            // A truncated file ends where its data does.
            self.finish(feed);
        }
        true
    }

    /// The callback's rate, or the file's until a block has run.
    fn wanted_rate(&self, feed: &FileFeed) -> u32 {
        match feed.run_rate.load(Ordering::Relaxed) {
            0 => self.source.as_ref().map_or(0, |source| source.info.rate),
            rate => rate,
        }
    }

    fn adopt(&mut self, feed: &FileFeed, requested: u64, target: u64) {
        if let Some(next) = feed
            .pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            self.source = Some(next);
        }
        self.request = requested;
        self.generation = self.generation.wrapping_add(1);
        self.pushed = 0;
        self.done = false;
        let (rate, frames) = self
            .source
            .as_ref()
            .map_or((0, 0), |source| (source.info.rate, source.info.frames));
        self.out_rate = if rate == 0 { 0 } else { self.wanted_rate(feed) };
        self.resampler = if rate == self.out_rate {
            None
        } else {
            // A seek keeps the table and forgets the history.
            match self.resampler.take() {
                Some(mut resampler) if resampler.pair() == (rate, self.out_rate) => {
                    resampler.reset();
                    Some(resampler)
                }
                _ => Some(FrameResampler::new(rate, self.out_rate)),
            }
        };
        self.queue.clear();
        self.decoded = 0;
        self.decode_end = None;
        let target = target.min(frames);
        let sought = self
            .source
            .as_mut()
            .is_some_and(|source| source.seek(target));
        self.at = target;
        feed.rate.store(rate, Ordering::Relaxed);
        feed.frames.store(frames, Ordering::Relaxed);
        feed.start.store(target, Ordering::Relaxed);
        if sought {
            feed.end_after.store(OPEN_ENDED, Ordering::Relaxed);
        } else {
            self.done = true;
            feed.end_after.store(0, Ordering::Relaxed);
        }
        feed.pushing.store(self.generation, Ordering::Release);
        feed.adopted.store(requested, Ordering::Release);
        feed.out_rate.store(self.out_rate, Ordering::Release);
    }

    /// Up to `budget` ring frames.  Past a truncated file's end the resampler
    /// reads silence, and the generation ends on the first frame read beyond
    /// it.
    fn resample(&mut self, feed: &FileFeed, budget: usize) {
        self.scratch.clear();
        let mut finished = false;
        for _ in 0..budget {
            let Some(resampler) = self.resampler.as_ref() else {
                return;
            };
            if self
                .decode_end
                .is_some_and(|end| resampler.read_position() >= end as f64)
            {
                finished = true;
                break;
            }
            let wanted = resampler.wanted();
            self.decode(wanted);
            let queue = &mut self.queue;
            let Some(resampler) = self.resampler.as_mut() else {
                return;
            };
            let (left, right) = resampler.next(|| queue.pop_front().unwrap_or((0.0, 0.0)));
            self.scratch.push(left);
            self.scratch.push(right);
        }
        feed.push(&self.scratch);
        self.pushed += (self.scratch.len() / 2) as u64;
        if finished {
            self.finish(feed);
        }
    }

    /// Queues at least `wanted` file frames, wrapping at the end.
    fn decode(&mut self, wanted: usize) {
        let Some(source) = self.source.as_mut() else {
            self.decode_end = Some(self.decoded);
            return;
        };
        let frames = source.info.frames;
        while self.queue.len() < wanted && self.decode_end.is_none() {
            if self.at >= frames {
                if frames > 0 && source.seek(0) {
                    self.at = 0;
                } else {
                    self.decode_end = Some(self.decoded);
                    break;
                }
            }
            let count = CHUNK_FRAMES.min((frames - self.at) as usize);
            let read = source.read(&mut self.pairs, count);
            self.queue.extend(
                self.pairs[..read * 2]
                    .chunks_exact(2)
                    .map(|pair| (pair[0], pair[1])),
            );
            self.decoded += read as u64;
            self.at += read as u64;
            if read < count {
                self.decode_end = Some(self.decoded);
            }
        }
    }

    fn finish(&mut self, feed: &FileFeed) {
        self.done = true;
        feed.end_after.store(self.pushed, Ordering::Release);
    }
}

#[cfg(test)]
mod tests;

//! The `rigwerk-record` thread is the only disk I/O, and the only place
//! that allocates the ring.  The callback copies one frame and returns:
//! it never locks or writes.  [`Recorder::arm`] and [`Recorder::disarm`]
//! only publish a request and do not join.  Drop only asks the thread to
//! finish; its `Arc` keeps the ring and the file alive.
//!
//! The ring holds [`RECORD_SECONDS`].  Past that, a frame is counted and
//! dropped.  It is allocated when the file opens, and freed only after the
//! phase has left [`RecordPhase::Recording`] and every in-flight
//! [`Recorder::push`] has dropped its hold.  The WAV sizes are patched
//! about once a second, so a crash leaves a readable file.
//!
//! A dry take rides in the same ring as the take, each frame beside the
//! device frame it was staged into, so both files start on the same frame
//! and end on the same one.  A full ring drops both.
//!
//! A take omits the metronome and the calibration click unless
//! [`Recorder::set_with_click`] is set.  The flag is read per frame.  A
//! generic extra output past eight channels shares one lane for the rest,
//! so its take keeps the click (`extra_output::bus`).

use std::fs::{self, File};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{
    AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering,
};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use super::output_map::{DeviceFrame, INPUT_LANES, SLOTS};

/// Ring depth at the armed rate.
pub const RECORD_SECONDS: u32 = 5;

/// The take's lanes, then the dry take's.
const RECORD_LANES: usize = SLOTS + INPUT_LANES;

/// The input sides a dry take writes.  One side is a mono file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DryInput {
    In1,
    In2,
    Both,
}

impl DryInput {
    /// `None` when both inputs are off: there is nothing to write.
    pub fn from_enabled(in1: bool, in2: bool) -> Option<Self> {
        match (in1, in2) {
            (true, true) => Some(Self::Both),
            (true, false) => Some(Self::In1),
            (false, true) => Some(Self::In2),
            (false, false) => None,
        }
    }

    pub fn channels(self) -> usize {
        match self {
            Self::Both => 2,
            Self::In1 | Self::In2 => 1,
        }
    }

    #[inline]
    fn write(self, input: [f32; INPUT_LANES], out: &mut [f32]) {
        match self {
            Self::In1 => out[0] = input[0],
            Self::In2 => out[0] = input[1],
            Self::Both => out[..2].copy_from_slice(&input),
        }
    }
}

/// A second file beside the take, at its rate and on its frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DryTake {
    pub path: PathBuf,
    pub input: DryInput,
}

pub fn dry_take_path(take: &Path) -> PathBuf {
    let mut name = take.file_stem().unwrap_or_default().to_os_string();
    name.push(" dry.wav");
    take.with_file_name(name)
}

/// When an armed take writes its first frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TakeStart {
    Now,
    /// Held until the clock mixer reaches the frame that carries the file
    /// input's first sample ([`Recorder::release_hold`]), or at once when
    /// the input leaves File mode first.
    WithFile,
}

/// Which callback may feed the armed take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordSource {
    Clock,
    ExtraOutput(usize),
}

/// The audio thread may read this.  It never waits on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum RecordPhase {
    Idle = 0,
    Arming = 1,
    Recording = 2,
    Finishing = 3,
    Failed = 4,
}

const PHASE_IDLE: u8 = RecordPhase::Idle as u8;
const PHASE_ARMING: u8 = RecordPhase::Arming as u8;
const PHASE_RECORDING: u8 = RecordPhase::Recording as u8;
const PHASE_FINISHING: u8 = RecordPhase::Finishing as u8;
const PHASE_FAILED: u8 = RecordPhase::Failed as u8;

/// `frames` is what the callback pushed.  It runs ahead of the file until
/// the writer drains.
#[derive(Clone, Debug)]
pub struct RecordStatus {
    pub phase: RecordPhase,
    pub overruns: u64,
    pub frames: u64,
    pub rate: u32,
    #[cfg(any(test, feature = "test-support"))]
    pub channels: usize,
    pub error: Option<String>,
    pub path: Option<String>,
    pub dry_path: Option<String>,
}

pub enum RecordEvent {
    Opened {
        path: String,
        dry_path: Option<String>,
    },
    Finished {
        dry_path: Option<PathBuf>,
    },
    Failed(String),
    SourceChanged,
}

/// Float WAVEFORMATEXTENSIBLE header, through the data-size field.
const HEADER_LEN: u64 = 68;
const RIFF_SIZE_OFFSET: u64 = 4;
const DATA_SIZE_OFFSET: u64 = 64;
/// `ChunkSize` counts everything after itself.  Header is 68 bytes, so an
/// empty file is `68 - 8`.
const RIFF_BODY: u64 = HEADER_LEN - 8;

/// KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, mixed-endian WAV GUID layout.
const IEEE_FLOAT_GUID: [u8; 16] = [
    0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71,
];

/// Clock is 0.  An extra output is `index + 1`, so the two never share a
/// value.
const SOURCE_CLOCK: u64 = 0;

/// How often the WAV sizes are patched.  Samples drain every pass.
const HEADER_INTERVAL: Duration = Duration::from_secs(1);
/// Writer sleep when the queue is empty.  The audio thread never sleeps.
const IDLE_POLL: Duration = Duration::from_millis(5);
const PENDING_BYTES: usize = 16 * 1024;

/// Copied out of the mutex before any file call.
struct TakeRequest {
    path: PathBuf,
    rate: u32,
    channels: usize,
    dry: Option<DryTake>,
}

/// The audio thread never locks this.  The writer holds it only to move
/// the fields.
struct Meta {
    request: Option<TakeRequest>,
    error: Option<String>,
    path: Option<String>,
    dry_path: Option<String>,
    events: Vec<RecordEvent>,
}

struct Inner {
    phase: AtomicU8,
    /// Pushes between their phase check and their last use of the ring.
    /// The writer spins on this after leaving `Recording`, then frees it.
    inflight: AtomicUsize,
    /// Writer threads still running.  `Failed` is published before the ring
    /// is freed, so phase alone would let a new arm start too soon.
    writers: AtomicUsize,
    overruns: AtomicU64,
    frames: AtomicU64,
    rate: AtomicU32,
    channels: AtomicUsize,
    source: AtomicU64,
    /// Pushes are dropped while set.  Stored before the writer starts.
    held: AtomicBool,
    stop: AtomicBool,
    ring: AtomicPtr<RecordRing>,
    meta: Mutex<Meta>,
}

impl Inner {
    fn new() -> Self {
        Self {
            phase: AtomicU8::new(PHASE_IDLE),
            inflight: AtomicUsize::new(0),
            writers: AtomicUsize::new(0),
            overruns: AtomicU64::new(0),
            frames: AtomicU64::new(0),
            rate: AtomicU32::new(0),
            channels: AtomicUsize::new(0),
            source: AtomicU64::new(SOURCE_CLOCK),
            held: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            ring: AtomicPtr::new(std::ptr::null_mut()),
            meta: Mutex::new(Meta {
                request: None,
                error: None,
                path: None,
                dry_path: None,
                events: Vec::new(),
            }),
        }
    }
}

/// SPSC: the armed callback writes a frame, then release-stores `head`.
/// The writer acquire-loads `head`, reads, then release-stores `tail`.
/// Slots are `f32` bits.  A slot holds the take's channels, then the dry
/// take's.
struct RecordRing {
    slots: Vec<AtomicU32>,
    capacity: u64,
    /// The take's channels.
    take: usize,
    dry: Option<DryInput>,
    /// Both files' channels together.
    channels: usize,
    head: AtomicU64,
    tail: AtomicU64,
}

impl RecordRing {
    fn new(rate: u32, take: usize, dry: Option<DryInput>) -> Self {
        let take = take.clamp(1, SLOTS);
        let channels = take + dry.map_or(0, DryInput::channels);
        let capacity = (rate as usize)
            .saturating_mul(RECORD_SECONDS as usize)
            .max(1);
        Self {
            slots: (0..capacity.saturating_mul(channels))
                .map(|_| AtomicU32::new(0))
                .collect(),
            capacity: capacity as u64,
            take,
            dry,
            channels,
            head: AtomicU64::new(0),
            tail: AtomicU64::new(0),
        }
    }

    /// `false` when full: the caller counts an overrun and drops the frame.
    /// Never blocks.
    fn push(&self, frame: &[f32], input: [f32; INPUT_LANES]) -> bool {
        let capacity = self.capacity;
        let head = self.head.load(Ordering::Relaxed);
        let tail = self.tail.load(Ordering::Acquire);
        if head.wrapping_sub(tail) >= capacity {
            return false;
        }
        let mut lanes = [0.0f32; RECORD_LANES];
        let take = self.take.min(frame.len());
        lanes[..take].copy_from_slice(&frame[..take]);
        if let Some(dry) = self.dry {
            dry.write(input, &mut lanes[self.take..self.channels]);
        }
        let index = (head % capacity) as usize * self.channels;
        for (sample, slot) in lanes.iter().zip(&self.slots[index..index + self.channels]) {
            slot.store(sample.to_bits(), Ordering::Relaxed);
        }
        self.head.store(head.wrapping_add(1), Ordering::Release);
        true
    }

    /// `false` when empty.  `frame` is one sample per armed channel.
    fn pop(&self, frame: &mut [f32]) -> bool {
        let capacity = self.capacity;
        let tail = self.tail.load(Ordering::Relaxed);
        let head = self.head.load(Ordering::Acquire);
        if tail == head {
            return false;
        }
        let index = (tail % capacity) as usize * self.channels;
        for (sample, slot) in frame
            .iter_mut()
            .zip(&self.slots[index..index + self.channels])
        {
            *sample = f32::from_bits(slot.load(Ordering::Relaxed));
        }
        self.tail.store(tail.wrapping_add(1), Ordering::Release);
        true
    }
}

/// Frees the ring unless [`Self::release`] did.  A panic still waits out
/// in-flight pushes before the free.
struct RingGuard<'a> {
    inner: &'a Inner,
    live: bool,
}

impl<'a> RingGuard<'a> {
    fn publish(inner: &'a Inner, rate: u32, take: usize, dry: Option<DryInput>) -> Self {
        let ptr = Box::into_raw(Box::new(RecordRing::new(rate, take, dry)));
        inner.ring.store(ptr, Ordering::Release);
        Self { inner, live: true }
    }

    /// Phase has already left `Recording` and the caller has drained.
    fn release(&mut self) {
        if !self.live {
            return;
        }
        while self.inner.inflight.load(Ordering::SeqCst) != 0 {
            std::hint::spin_loop();
        }
        free_ring(self.inner);
        self.live = false;
    }
}

impl Drop for RingGuard<'_> {
    fn drop(&mut self) {
        if !self.live {
            return;
        }
        // `Finishing`, not `Failed`.  `Failed` is published only after
        // `writers` hits zero, so a caller that sees it can arm again.
        // `Finishing` stops pushes before the free.
        if self.inner.phase.load(Ordering::SeqCst) == PHASE_RECORDING {
            self.inner.phase.store(PHASE_FINISHING, Ordering::SeqCst);
        }
        while self.inner.inflight.load(Ordering::SeqCst) != 0 {
            std::hint::spin_loop();
        }
        free_ring(self.inner);
        self.live = false;
    }
}

/// Not a real phase.  Left in place when the writer panics before deciding.
const PHASE_UNSET: u8 = 255;

/// Publishes `Idle` or `Failed` only after `writers` is dropped, so a
/// caller that sees either can arm again.
struct Publish<'a> {
    inner: &'a Inner,
    terminal: u8,
}

impl Drop for Publish<'_> {
    fn drop(&mut self) {
        let mut terminal = self.terminal;
        if terminal != PHASE_IDLE && terminal != PHASE_FAILED {
            if self.inner.phase.load(Ordering::SeqCst) == PHASE_RECORDING {
                self.inner.phase.store(PHASE_FINISHING, Ordering::SeqCst);
            }
            while self.inner.inflight.load(Ordering::SeqCst) != 0 {
                std::hint::spin_loop();
            }
            free_ring(self.inner);
            let mut meta = lock_meta(&self.inner.meta);
            if meta.error.is_none() {
                let message = "recording stopped unexpectedly".to_owned();
                meta.error = Some(message.clone());
                meta.events.push(RecordEvent::Failed(message));
            }
            terminal = PHASE_FAILED;
        }
        self.inner.writers.fetch_sub(1, Ordering::Release);
        self.inner.phase.store(terminal, Ordering::SeqCst);
    }
}

/// Drop decrements, so a panic cannot leave the writer's spin waiting.
struct Inflight<'a>(&'a AtomicUsize);

impl Drop for Inflight<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Cheap to create: no thread, no ring, no file.
pub struct Recorder {
    inner: Arc<Inner>,
    /// Metronome and calibration click ("Record the click").  Read per
    /// frame, so a change applies on the next frame, mid-take too.
    with_click: AtomicBool,
}

impl Recorder {
    pub(crate) fn new() -> Self {
        Self {
            inner: Arc::new(Inner::new()),
            with_click: AtomicBool::new(false),
        }
    }

    pub fn set_with_click(&self, with_click: bool) {
        self.with_click.store(with_click, Ordering::Relaxed);
    }

    pub fn with_click(&self) -> bool {
        self.with_click.load(Ordering::Relaxed)
    }

    /// Audio thread.  Wait-free: never allocates, locks, or writes.
    /// `input` is the frame `frame` was rendered from; it is written only
    /// when the take was armed with a dry take.
    #[inline]
    pub fn push(&self, source: RecordSource, frame: &[f32], input: [f32; INPUT_LANES]) {
        let inner = &self.inner;
        // A stale "not recording" only drops a frame.  The slow path
        // re-checks under `inflight` before it touches the pointer.
        if inner.phase.load(Ordering::Relaxed) != PHASE_RECORDING {
            return;
        }
        // SeqCst pairs with the writer's phase store and inflight spin.  If
        // this load still observes `Recording`, the increment is visible to
        // that spin, so the free cannot run until this push has returned.
        inner.inflight.fetch_add(1, Ordering::SeqCst);
        let _hold = Inflight(&inner.inflight);
        // After the SeqCst load, so this take's `held` is visible.
        if inner.phase.load(Ordering::SeqCst) != PHASE_RECORDING
            || inner.stop.load(Ordering::Acquire)
            || inner.held.load(Ordering::Relaxed)
        {
            return;
        }
        if inner.source.load(Ordering::Acquire) != encode_source(source) {
            return;
        }
        let ptr = inner.ring.load(Ordering::Acquire);
        if ptr.is_null() {
            return;
        }
        // SAFETY: the writer release-stores this pointer before the SeqCst
        // store of `Recording`, and it does not free it until after a SeqCst
        // store that leaves `Recording` and a spin until `inflight` is 0.
        // This push observed `Recording` while holding `inflight`.
        let ring = unsafe { &*ptr };
        if ring.push(frame, input) {
            inner.frames.fetch_add(1, Ordering::Relaxed);
        } else {
            inner.overruns.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Returns immediately: no file, no ring, no join.  `false` only when a
    /// take is in progress or the previous writer has not exited.  A `rate`
    /// of 0 fails on the writer without blocking; this still returns true.
    pub fn arm(
        &self,
        path: PathBuf,
        rate: u32,
        channels: usize,
        source: RecordSource,
        dry: Option<DryTake>,
        start: TakeStart,
    ) -> bool {
        if !self.try_begin() {
            return false;
        }
        self.inner
            .held
            .store(start == TakeStart::WithFile, Ordering::Relaxed);
        let channels = channels.clamp(1, SLOTS);
        // A disarm from the previous take must not stick.  Anything set
        // after this store belongs to the take we just accepted.
        self.inner.stop.store(false, Ordering::Release);
        self.inner
            .source
            .store(encode_source(source), Ordering::Release);
        self.inner.frames.store(0, Ordering::Relaxed);
        self.inner.overruns.store(0, Ordering::Relaxed);
        self.inner.rate.store(rate, Ordering::Relaxed);
        self.inner.channels.store(channels, Ordering::Relaxed);
        {
            let mut meta = lock_meta(&self.inner.meta);
            meta.error = None;
            meta.path = None;
            meta.dry_path = None;
            meta.request = Some(TakeRequest {
                path,
                rate,
                channels,
                dry,
            });
        }
        self.inner.writers.fetch_add(1, Ordering::AcqRel);
        let inner = Arc::clone(&self.inner);
        let spawned = thread::Builder::new()
            .name("rigwerk-record".to_owned())
            .spawn(move || {
                let mut publish = Publish {
                    inner: &inner,
                    terminal: PHASE_UNSET,
                };
                record_take(&inner, &mut publish);
            });
        if let Err(err) = spawned {
            // The closure never ran, so `Publish` will not drop.
            self.inner.writers.fetch_sub(1, Ordering::Release);
            fail_take(
                &self.inner,
                &format!("failed to start the recording thread: {err}"),
            );
        }
        true
    }

    /// The next push is the take's first frame.
    #[inline]
    pub fn release_hold(&self) {
        self.inner.held.store(false, Ordering::Relaxed);
    }

    /// Audio thread.
    #[inline]
    pub fn is_recording(&self) -> bool {
        self.inner.phase.load(Ordering::Relaxed) == PHASE_RECORDING
            && !self.inner.stop.load(Ordering::Acquire)
    }

    /// Returns immediately.  Does not join and does not write.
    pub fn disarm(&self) {
        self.inner.stop.store(true, Ordering::Release);
    }

    /// Called before a slot changes identity or stops serving its device.
    pub(crate) fn disarm_extra_output(&self, slot: usize) -> bool {
        if self.writer_pending()
            && self.inner.source.load(Ordering::Acquire)
                == encode_source(RecordSource::ExtraOutput(slot))
            && !self.inner.stop.swap(true, Ordering::AcqRel)
        {
            lock_meta(&self.inner.meta)
                .events
                .push(RecordEvent::SourceChanged);
            return true;
        }
        false
    }

    pub(crate) fn writer_pending(&self) -> bool {
        matches!(
            self.inner.phase.load(Ordering::Acquire),
            PHASE_ARMING | PHASE_RECORDING | PHASE_FINISHING
        )
    }

    pub(crate) fn take_events(&self) -> Vec<RecordEvent> {
        std::mem::take(&mut lock_meta(&self.inner.meta).events)
    }

    pub fn status(&self) -> RecordStatus {
        let (error, path, dry_path) = {
            let meta = lock_meta(&self.inner.meta);
            (meta.error.clone(), meta.path.clone(), meta.dry_path.clone())
        };
        RecordStatus {
            phase: phase_from_u8(self.inner.phase.load(Ordering::Acquire)),
            overruns: self.inner.overruns.load(Ordering::Relaxed),
            frames: self.inner.frames.load(Ordering::Relaxed),
            rate: self.inner.rate.load(Ordering::Relaxed),
            #[cfg(any(test, feature = "test-support"))]
            channels: self.inner.channels.load(Ordering::Relaxed),
            error,
            path,
            dry_path,
        }
    }

    fn try_begin(&self) -> bool {
        if self.inner.writers.load(Ordering::Acquire) != 0 {
            return false;
        }
        let mut phase = self.inner.phase.load(Ordering::Acquire);
        loop {
            if phase != PHASE_IDLE && phase != PHASE_FAILED {
                return false;
            }
            match self.inner.phase.compare_exchange(
                phase,
                PHASE_ARMING,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return true,
                Err(seen) => phase = seen,
            }
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        // Do not join.  The writer owns an `Arc<Inner>` and finishes alone.
        self.disarm();
    }
}

/// Audio thread.  Stack buffer only.  Past [`SLOTS`] there is no
/// distinct slot, and a take never arms more than that, so the copy stops.
#[inline]
pub fn push_device_frame(
    recorder: &Recorder,
    source: RecordSource,
    mapped: &DeviceFrame,
    channels: usize,
) {
    let count = channels.min(SLOTS);
    let mut frame = [0.0f32; SLOTS];
    let with_click = recorder.with_click();
    for (channel, slot) in frame.iter_mut().enumerate().take(count) {
        *slot = if with_click {
            mapped.sample(channel)
        } else {
            mapped.record_sample(channel)
        };
    }
    recorder.push(source, &frame[..count], mapped.input());
}

fn encode_source(source: RecordSource) -> u64 {
    match source {
        RecordSource::Clock => SOURCE_CLOCK,
        RecordSource::ExtraOutput(index) => (index as u64).saturating_add(1),
    }
}

fn phase_from_u8(value: u8) -> RecordPhase {
    match value {
        PHASE_ARMING => RecordPhase::Arming,
        PHASE_RECORDING => RecordPhase::Recording,
        PHASE_FINISHING => RecordPhase::Finishing,
        PHASE_FAILED => RecordPhase::Failed,
        _ => RecordPhase::Idle,
    }
}

fn lock_meta(meta: &Mutex<Meta>) -> MutexGuard<'_, Meta> {
    meta.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn note_error(inner: &Inner, message: &str) {
    let mut meta = lock_meta(&inner.meta);
    meta.error = Some(message.to_owned());
    meta.events.push(RecordEvent::Failed(message.to_owned()));
}

/// Spawn failed on the caller: no writer will publish the phase.
/// `writers` is already decremented.
fn fail_take(inner: &Inner, message: &str) {
    note_error(inner, message);
    inner.phase.store(PHASE_FAILED, Ordering::SeqCst);
}

/// Pushes stop now (`Finishing`).  `Failed` is stored when the thread exits.
fn fail_writer(inner: &Inner, publish: &mut Publish<'_>, message: &str) {
    note_error(inner, message);
    if inner.phase.load(Ordering::SeqCst) == PHASE_RECORDING {
        inner.phase.store(PHASE_FINISHING, Ordering::SeqCst);
    }
    publish.terminal = PHASE_FAILED;
}

fn take_request(inner: &Inner) -> Option<TakeRequest> {
    let mut meta = lock_meta(&inner.meta);
    meta.request.take()
}

fn record_take(inner: &Inner, publish: &mut Publish<'_>) {
    let Some(mut request) = take_request(inner) else {
        publish.terminal = PHASE_IDLE;
        return;
    };
    if request.rate == 0 {
        fail_writer(inner, publish, "sample rate is zero");
        return;
    }
    if inner.stop.load(Ordering::Acquire) {
        publish.terminal = PHASE_IDLE;
        return;
    }
    let (mut take, mut dry) = match open_take_files(&mut request) {
        Ok(files) => files,
        Err(err) => {
            fail_writer(inner, publish, &err.to_string());
            return;
        }
    };
    let dry_input = request.dry.as_ref().map(|dry| dry.input);
    if inner.stop.load(Ordering::Acquire) {
        drop(take);
        drop(dry);
        let _ = fs::remove_file(&request.path);
        if let Some(dry) = &request.dry {
            let _ = fs::remove_file(&dry.path);
        }
        publish.terminal = PHASE_IDLE;
        return;
    }

    {
        let path = request.path.display().to_string();
        let dry_path = request
            .dry
            .as_ref()
            .map(|dry| dry.path.display().to_string());
        let mut meta = lock_meta(&inner.meta);
        meta.path = Some(path.clone());
        meta.dry_path = dry_path.clone();
        meta.events.push(RecordEvent::Opened { path, dry_path });
    }
    let mut guard = RingGuard::publish(inner, request.rate, request.channels, dry_input);
    inner.rate.store(request.rate, Ordering::Relaxed);
    inner.channels.store(request.channels, Ordering::Relaxed);
    inner.frames.store(0, Ordering::Relaxed);
    inner.overruns.store(0, Ordering::Relaxed);
    // The pointer and the source are published before this store.  A push
    // that acquire/SeqCst-loads `Recording` therefore sees both.
    inner.phase.store(PHASE_RECORDING, Ordering::SeqCst);

    let mut next_header = Instant::now() + HEADER_INTERVAL;
    let mut failed: Option<String> = None;
    loop {
        if inner.stop.load(Ordering::Acquire) {
            break;
        }
        if let Err(err) = drain_ring(inner, &mut take, dry.as_mut()) {
            failed = Some(err.to_string());
            break;
        }
        if Instant::now() >= next_header {
            if let Err(err) = patch_both(&mut take, dry.as_mut()) {
                failed = Some(err.to_string());
                break;
            }
            next_header = Instant::now() + HEADER_INTERVAL;
        }
        thread::sleep(IDLE_POLL);
    }

    if let Some(message) = failed {
        // Queued samples are dropped.  The header covers bytes already
        // written.  `Failed` is published when this thread exits.
        fail_writer(inner, publish, &message);
        let _ = patch_both(&mut take, dry.as_mut());
        return;
    }

    // Leave `Recording` before the final drain, then wait out pushes that
    // already observed it.
    inner.phase.store(PHASE_FINISHING, Ordering::SeqCst);
    while inner.inflight.load(Ordering::SeqCst) != 0 {
        std::hint::spin_loop();
    }
    if let Err(err) = drain_ring(inner, &mut take, dry.as_mut()) {
        fail_writer(inner, publish, &err.to_string());
        let _ = patch_both(&mut take, dry.as_mut());
        return;
    }
    guard.release();
    if let Err(err) = patch_both(&mut take, dry.as_mut()) {
        fail_writer(inner, publish, &err.to_string());
        return;
    }
    drop(take);
    drop(dry);
    lock_meta(&inner.meta).events.push(RecordEvent::Finished {
        dry_path: request.dry.map(|dry| dry.path),
    });
    publish.terminal = PHASE_IDLE;
}

/// Writer thread only.  One open WAV and its unwritten bytes.
struct WavOut {
    file: File,
    pending: Vec<u8>,
    data_bytes: u64,
}

impl WavOut {
    fn new(file: File) -> Self {
        Self {
            file,
            pending: Vec::with_capacity(PENDING_BYTES),
            data_bytes: 0,
        }
    }

    fn put(&mut self, samples: &[f32]) -> io::Result<()> {
        for sample in samples {
            self.pending.extend_from_slice(&sample.to_le_bytes());
        }
        if self.pending.len() >= PENDING_BYTES {
            self.flush()?;
        }
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        self.file.write_all(&self.pending)?;
        self.data_bytes += self.pending.len() as u64;
        self.pending.clear();
        Ok(())
    }

    fn patch(&mut self) -> io::Result<()> {
        patch_sizes(&mut self.file, self.data_bytes)
    }
}

fn take_with_suffix(path: &Path, suffix: u32) -> PathBuf {
    if suffix == 1 {
        return path.to_owned();
    }
    let mut name = path.file_stem().unwrap_or_default().to_os_string();
    name.push(format!("-{suffix}"));
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    path.with_file_name(name)
}

fn open_take_files(request: &mut TakeRequest) -> io::Result<(WavOut, Option<WavOut>)> {
    let wet_header = wav_header(request.rate, request.channels)?;
    let dry_header = request
        .dry
        .as_ref()
        .map(|dry| wav_header(request.rate, dry.input.channels()))
        .transpose()?;
    let original_companion = dry_take_path(&request.path);
    ensure_parent(&request.path)?;
    if let Some(dry) = &request.dry {
        if dry.path == request.path {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the take and dry take need separate paths",
            ));
        }
        ensure_parent(&dry.path)?;
    }
    for suffix in 1..=u32::MAX {
        let path = take_with_suffix(&request.path, suffix);
        let companion = dry_take_path(&path);
        let dry_path = request.dry.as_ref().map(|dry| {
            if dry.path == original_companion {
                companion.clone()
            } else {
                take_with_suffix(&dry.path, suffix)
            }
        });
        if dry_path.is_none() {
            match fs::symlink_metadata(&companion) {
                Ok(_) => continue,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        let mut wet = match File::create_new(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        let mut dry = match dry_path.as_ref().map(File::create_new).transpose() {
            Ok(file) => file,
            Err(error) => {
                drop(wet);
                fs::remove_file(&path)?;
                if error.kind() == io::ErrorKind::AlreadyExists {
                    continue;
                }
                return Err(error);
            }
        };
        let written = wet.write_all(&wet_header).and_then(|()| {
            if let Some((file, header)) = dry.as_mut().zip(dry_header.as_ref()) {
                file.write_all(header)?;
            }
            Ok(())
        });
        if let Err(error) = written {
            drop(wet);
            drop(dry);
            let _ = fs::remove_file(&path);
            if let Some(dry_path) = dry_path {
                let _ = fs::remove_file(dry_path);
            }
            return Err(error);
        }
        request.path = path;
        if let Some((request, path)) = request.dry.as_mut().zip(dry_path) {
            request.path = path;
        }
        return Ok((WavOut::new(wet), dry.map(WavOut::new)));
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not find an available take name",
    ))
}

/// The dry take's sizes are patched even when the take's patch fails.
fn patch_both(take: &mut WavOut, dry: Option<&mut WavOut>) -> io::Result<()> {
    let result = take.patch();
    match dry {
        Some(dry) => result.and(dry.patch()),
        None => result,
    }
}

fn ensure_parent(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}

fn channel_mask(channels: usize) -> u32 {
    match channels {
        1 => 0x1,
        2 => 0x3,
        _ => 0,
    }
}

fn wav_header(rate: u32, channels: usize) -> io::Result<[u8; HEADER_LEN as usize]> {
    let channels_u16 = u16::try_from(channels).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "too many channels for a WAV file",
        )
    })?;
    let block_align = u32::from(channels_u16)
        .checked_mul(4)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "WAV block align overflows"))?;
    let byte_rate = rate
        .checked_mul(block_align)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "WAV byte rate overflows"))?;
    let mut header = [0u8; HEADER_LEN as usize];
    header[0..4].copy_from_slice(b"RIFF");
    header[4..8].copy_from_slice(&(RIFF_BODY as u32).to_le_bytes());
    header[8..12].copy_from_slice(b"WAVE");
    header[12..16].copy_from_slice(b"fmt ");
    header[16..20].copy_from_slice(&40u32.to_le_bytes());
    header[20..22].copy_from_slice(&0xFFFEu16.to_le_bytes());
    header[22..24].copy_from_slice(&channels_u16.to_le_bytes());
    header[24..28].copy_from_slice(&rate.to_le_bytes());
    header[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    header[32..34].copy_from_slice(&(block_align as u16).to_le_bytes());
    header[34..36].copy_from_slice(&32u16.to_le_bytes());
    header[36..38].copy_from_slice(&22u16.to_le_bytes());
    header[38..40].copy_from_slice(&32u16.to_le_bytes());
    header[40..44].copy_from_slice(&channel_mask(channels).to_le_bytes());
    header[44..60].copy_from_slice(&IEEE_FLOAT_GUID);
    header[60..64].copy_from_slice(b"data");
    header[64..68].copy_from_slice(&0u32.to_le_bytes());
    Ok(header)
}

fn patch_sizes(file: &mut File, data_bytes: u64) -> io::Result<()> {
    if data_bytes > u64::from(u32::MAX) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "recording is larger than a WAV file can hold",
        ));
    }
    let riff_size = RIFF_BODY + data_bytes;
    if riff_size > u64::from(u32::MAX) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "recording is larger than a WAV file can hold",
        ));
    }
    file.seek(SeekFrom::Start(RIFF_SIZE_OFFSET))?;
    file.write_all(&(riff_size as u32).to_le_bytes())?;
    file.seek(SeekFrom::Start(DATA_SIZE_OFFSET))?;
    file.write_all(&(data_bytes as u32).to_le_bytes())?;
    file.seek(SeekFrom::Start(HEADER_LEN + data_bytes))?;
    Ok(())
}

/// Writer thread only.  This is the disk write.
fn drain_ring(inner: &Inner, take: &mut WavOut, mut dry: Option<&mut WavOut>) -> io::Result<()> {
    let ptr = inner.ring.load(Ordering::Acquire);
    if ptr.is_null() {
        return Ok(());
    }
    // SAFETY: this thread published the pointer and has not freed it yet.
    // Pushes may run alongside this drain only while the phase is still
    // `Recording`; the final drain runs after `inflight` has hit 0.
    let ring = unsafe { &*ptr };
    let mut frame = [0.0f32; RECORD_LANES];
    while ring.pop(&mut frame[..ring.channels]) {
        take.put(&frame[..ring.take])?;
        if let Some(dry) = dry.as_deref_mut() {
            dry.put(&frame[ring.take..ring.channels])?;
        }
    }
    take.flush()?;
    if let Some(dry) = dry {
        dry.flush()?;
    }
    Ok(())
}

fn free_ring(inner: &Inner) {
    let ptr = inner.ring.swap(std::ptr::null_mut(), Ordering::AcqRel);
    if ptr.is_null() {
        return;
    }
    // SAFETY: `inflight` is 0 and the phase is no longer `Recording`, so no
    // push is dereferencing this pointer.  This thread is the sole owner.
    drop(unsafe { Box::from_raw(ptr) });
}

#[cfg(test)]
pub mod tests;

//! An error means the audio is about to break.  A warning only colours
//! the sound.  Dismissals and latches reset when the bridge run or the
//! extra-output slot changes.

use crate::app::LogTone;
use std::borrow::Cow;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub(crate) use silence::{SilenceInput, SilenceWatch};

use crate::app::alignment::RoutingWarningKind;
use crate::app::output_devices::OutputDeviceRow;
use crate::app::paths::PathInfo;
use crate::app::settings::{bridge_buffer_from_pref, BUFFERS};
use crate::app::RigWerkApp;
#[cfg(target_os = "linux")]
use rigwerk_audio::QuantumInfo;
use rigwerk_audio::{
    BufferMode, CallbackFailure, EngineState, EXTRA_OUTPUT_DRIFT_LIMIT_PPM, MAX_ALIGN,
    MAX_EXTRA_OUTPUTS, SAFETY_CEILING_DB, SAFETY_GR_DB,
};
pub(crate) const DSP_WARN_SHARE: f32 = 0.70;
pub(crate) const DSP_WARN_CLEAR: f32 = 0.60;
pub(crate) const DSP_ERROR_SHARE: f32 = 0.95;
pub(crate) const DSP_ERROR_CLEAR: f32 = 0.85;

pub(crate) const DROPOUT_QUIET: Duration = Duration::from_secs(10);
/// This many within [`DROPOUT_BURST_WINDOW`] turn the warning into an error.
pub(crate) const DROPOUT_BURST: usize = 3;
pub(crate) const DROPOUT_BURST_WINDOW: Duration = Duration::from_secs(5);

pub(crate) const DRIFT_RAISE_AFTER: Duration = Duration::from_secs(1);
pub(crate) const DRIFT_CLEAR_AFTER: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum IssueSeverity {
    Error,
    Warning,
}

/// Latches between frames.  The share has to fall before one clears.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DspAlarm {
    pub(crate) warning: bool,
    pub(crate) error: bool,
}

impl DspAlarm {
    pub(crate) fn next(self, avg: f32, peak: f32) -> Self {
        Self {
            warning: if self.warning {
                avg >= DSP_WARN_CLEAR
            } else {
                avg >= DSP_WARN_SHARE
            },
            error: if self.error {
                peak >= DSP_ERROR_CLEAR
            } else {
                peak >= DSP_ERROR_SHARE
            },
        }
    }

    pub(crate) fn severity(self) -> Option<IssueSeverity> {
        if self.error {
            Some(IssueSeverity::Error)
        } else if self.warning {
            Some(IssueSeverity::Warning)
        } else {
            None
        }
    }
}

/// A run that has not yet gone quiet for [`DROPOUT_QUIET`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DropoutEpisode {
    pub(crate) count: u64,
    pub(crate) since_last: Duration,
    /// Held until the run ends.
    pub(crate) burst: bool,
    last: Instant,
}

/// Time is passed in, so a test can move the quiet period and the burst.
#[derive(Clone, Debug, Default)]
pub(crate) struct DropoutWatch {
    seen: u64,
    /// Oldest first, at most [`DROPOUT_BURST`].
    recent: VecDeque<Instant>,
    episode: Option<DropoutEpisode>,
}

impl DropoutWatch {
    /// A count lower than the last one is a new run and starts over.
    pub(crate) fn update(&mut self, count: u64, now: Instant) {
        if count < self.seen {
            *self = Self::default();
        }
        let new = count - self.seen;
        self.seen = count;
        if new > 0 {
            for _ in 0..new.min(DROPOUT_BURST as u64) {
                if self.recent.len() == DROPOUT_BURST {
                    self.recent.pop_front();
                }
                self.recent.push_back(now);
            }
            let burst = self.recent.len() == DROPOUT_BURST
                && self.recent.front().is_some_and(|first| {
                    now.saturating_duration_since(*first) <= DROPOUT_BURST_WINDOW
                });
            let episode = self.episode.get_or_insert(DropoutEpisode {
                count: 0,
                since_last: Duration::ZERO,
                burst: false,
                last: now,
            });
            episode.count += new;
            episode.last = now;
            episode.burst |= burst;
        }
        if let Some(episode) = &mut self.episode {
            episode.since_last = now.saturating_duration_since(episode.last);
            if episode.since_last >= DROPOUT_QUIET {
                self.episode = None;
                self.recent.clear();
            }
        }
    }

    /// `count` is already seen, so it starts no episode.
    pub(crate) fn starting_at(count: u64) -> Self {
        Self {
            seen: count,
            ..Self::default()
        }
    }

    pub(crate) fn episode(&self) -> Option<&DropoutEpisode> {
        self.episode.as_ref()
    }

    /// Dropouts in this bridge run, or since an extra output's stream opened.
    pub(crate) fn run_count(&self) -> u64 {
        self.seen
    }
}

/// Raises after the input stays set for `raise_after` and clears after it
/// stays clear for `clear_after`.  A flip back restarts the wait.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HeldFlag {
    raised: bool,
    /// Since the input last disagreed with `raised`.
    pending: Option<Instant>,
}

impl HeldFlag {
    pub(crate) fn update(
        &mut self,
        input: bool,
        now: Instant,
        raise_after: Duration,
        clear_after: Duration,
    ) -> bool {
        if input == self.raised {
            self.pending = None;
            return self.raised;
        }
        let since = *self.pending.get_or_insert(now);
        let wait = if input { raise_after } else { clear_after };
        if now.saturating_duration_since(since) >= wait {
            self.raised = input;
            self.pending = None;
        }
        self.raised
    }

    pub(crate) fn raised(self) -> bool {
        self.raised
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum IssueFilter {
    #[default]
    All,
    Warnings,
    Errors,
}

impl IssueFilter {
    pub(crate) const ALL: [IssueFilter; 3] =
        [IssueFilter::All, IssueFilter::Warnings, IssueFilter::Errors];

    pub(crate) fn label(self) -> Cow<'static, str> {
        match self {
            IssueFilter::All => t!("common.all"),
            IssueFilter::Warnings => t!("issues.filter.warnings"),
            IssueFilter::Errors => t!("issues.filter.errors"),
        }
    }

    pub(crate) fn admits(self, severity: IssueSeverity) -> bool {
        match self {
            IssueFilter::All => true,
            IssueFilter::Warnings => severity == IssueSeverity::Warning,
            IssueFilter::Errors => severity == IssueSeverity::Error,
        }
    }

    /// One sentence per filter: a note plus a fixed suffix would not agree
    /// across languages.
    pub(crate) fn empty_note(self) -> Cow<'static, str> {
        match self {
            IssueFilter::All => t!("issues.empty.all"),
            IssueFilter::Warnings => t!("issues.empty.warnings"),
            IssueFilter::Errors => t!("issues.empty.errors"),
        }
    }
}

/// Dismissing goes by this.  Titles carry counts and names that change
/// while the problem stays.  One row that can say different things gets
/// a key for each, so dismissing one does not hide another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IssueKey {
    /// A run the engine ended: a lost device, a caught callback failure, or
    /// another engine error.
    BridgeStopped,
    /// A bridge that never became live.
    BridgeStartFailed,
    UnalignedSum(usize),
    PastAlignment(usize),
    RoutedNowhere(usize),
    Dsp,
    QuantumNotTaken,
    #[cfg(target_os = "linux")]
    QuantumUnknown,
    #[cfg(target_os = "linux")]
    QuantumMisfit,
    #[cfg(target_os = "linux")]
    QuantumNotLow,
    Driver,
    Dropouts,
    ExtraOutputRetrying(usize),
    ExtraOutputNotListed(usize),
    ExtraOutputDropouts(usize),
    ExtraOutputDrift(usize),
    SinkSilent,
    /// One row: the device with the most reduction.
    SafetyCeiling,
}

impl IssueKey {
    /// The banner is for a DSP overload.  A bridge that did not start or
    /// stopped has the alert window instead.
    pub(crate) fn raises_banner(self) -> bool {
        matches!(self, IssueKey::Dsp)
    }

    pub(crate) fn extra_output_slot(self) -> Option<usize> {
        match self {
            IssueKey::ExtraOutputRetrying(slot)
            | IssueKey::ExtraOutputNotListed(slot)
            | IssueKey::ExtraOutputDropouts(slot)
            | IssueKey::ExtraOutputDrift(slot) => Some(slot),
            _ => None,
        }
    }
}

/// `Output(0)` is the clock output, then the extra outputs, the same
/// index as [`crate::app::screen::Sheet::Output`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Anchor {
    Input,
    Path(usize),
    Master,
    Output(usize),
    Setup(crate::app::screen::SetupSection),
}

/// Every issue except dismissed warnings.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct IssueView {
    /// Errors first.
    pub(crate) visible: Vec<LiveIssue>,
    pub(crate) hidden: usize,
}

impl IssueView {
    pub(crate) fn is_empty(&self) -> bool {
        self.visible.is_empty() && self.hidden == 0
    }

    pub(crate) fn filtered(&self, filter: IssueFilter) -> impl Iterator<Item = &LiveIssue> {
        self.visible
            .iter()
            .filter(move |issue| filter.admits(issue.severity))
    }

    pub(crate) fn count(&self, filter: IssueFilter) -> usize {
        self.filtered(filter).count()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StopReason {
    DeviceLost,
    Callback(CallbackFailure),
    /// The engine reported an error, not a lost device or a caught callback.
    Error,
}

/// An alert body, or an issue row's detail, apart from its words.
///
/// The alert stays on screen across a language change, so the sentence is
/// chosen when it is drawn.  A detail the engine wrote stays English.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum AlertBody {
    Unplugged {
        names: Vec<String>,
        /// The alert reports that the bridge stopped.
        stopped: bool,
    },
    /// A start while the previous run still owns its device.
    Releasing,
    /// A caught callback failure, after the engine's detail if it gave one.
    CallbackStopped(Option<String>),
    /// A device lost under a running bridge, after the engine's detail.
    DeviceStopped(Option<String>),
    Engine(String),
}

impl AlertBody {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Unplugged { names, stopped } => {
                let many = names.len() > 1;
                let names = names.join(&t!("issues.list.and"));
                match (stopped, many) {
                    (true, true) => t!("alerts.device.stopped_many", names = names).into_owned(),
                    (true, false) => t!("alerts.device.stopped_one", name = names).into_owned(),
                    (false, true) => t!("alerts.device.unplugged_many", names = names).into_owned(),
                    (false, false) => t!("alerts.device.unplugged_one", name = names).into_owned(),
                }
            }
            Self::Releasing => t!("alerts.start.releasing").into_owned(),
            Self::CallbackStopped(detail) => t!(
                "alerts.device.callback_stopped",
                reason = reason_or_default(detail)
            )
            .into_owned(),
            Self::DeviceStopped(detail) => t!(
                "alerts.device.lost_stopped",
                reason = reason_or_default(detail)
            )
            .into_owned(),
            Self::Engine(detail) => detail.clone(),
        }
    }
}

fn reason_or_default(detail: &Option<String>) -> Cow<'_, str> {
    match detail {
        Some(detail) => Cow::Borrowed(detail.as_str()),
        None => t!("alerts.device.default_reason"),
    }
}

impl StopReason {
    fn title(self) -> Cow<'static, str> {
        match self {
            Self::DeviceLost => t!("issues.stop.device_lost"),
            Self::Callback(_) => t!("issues.stop.callback"),
            Self::Error => t!("issues.stop.error"),
        }
    }

    /// A lost device's alert already ends with its reconnect step.  A
    /// malformed block is not a plugin's fault, so it must not blame one.
    fn next_step(self) -> Option<Cow<'static, str>> {
        match self {
            Self::DeviceLost | Self::Error => None,
            Self::Callback(CallbackFailure::Panic) => Some(t!("issues.stop.callback_next_step")),
            Self::Callback(CallbackFailure::BadBlock) => {
                Some(t!("issues.stop.bad_block_next_step"))
            }
        }
    }
}

/// Not persisted.  The drawer shows the last tick instead of judging
/// again per frame.
#[derive(Debug, Default)]
pub(crate) struct IssueState {
    pub(crate) dsp: DspAlarm,
    /// The DSP restart window was declined for this run.
    pub(crate) dsp_restart_declined: bool,
    pub(crate) dropouts: DropoutWatch,
    /// That extra output's own ring.
    pub(crate) extra_output_dropouts: [DropoutWatch; MAX_EXTRA_OUTPUTS],
    pub(crate) extra_output_drift: [HeldFlag; MAX_EXTRA_OUTPUTS],
    /// `None` until the first tick adopts the slots as they are.
    extra_output_ids: Option<[String; MAX_EXTRA_OUTPUTS]>,
    pub(crate) silence: SilenceWatch,
    /// Until the next bridge start.
    pub(crate) stopped: Option<(StopReason, AlertBody)>,
    /// The engine error of a start that never became live, until the next
    /// start.
    pub(crate) start_failed: Option<AlertBody>,
    /// The error the alert window was raised for, so dismissing it does not
    /// bring it back while the engine stays in `Error`.
    pub(crate) bridge_error: Option<String>,
    /// Titles from the last tick, so a new error is distinct from one
    /// already announced.  The key, not the text: a language change must not
    /// announce every open error again.
    seen_errors: Vec<IssueKey>,
    pub(crate) filter: IssueFilter,
    /// Until they clear or the run ends.
    dismissed: Vec<IssueKey>,
    /// Errors first.
    current: Vec<LiveIssue>,
}

impl IssueState {
    /// The latches, dropout count and dismissals belong to the run that ended.
    pub(crate) fn new_run(&mut self) {
        self.dsp = DspAlarm::default();
        self.dsp_restart_declined = false;
        self.dropouts = DropoutWatch::default();
        self.extra_output_dropouts = Default::default();
        self.extra_output_drift = Default::default();
        self.silence = SilenceWatch::default();
        self.start_failed = None;
        self.bridge_error = None;
        self.dismissed.clear();
    }

    /// Its watches and dismissals were about the old device.  The dropout
    /// watch takes `count` as already seen.
    fn forget_extra_output(&mut self, slot: usize, count: u64) {
        self.extra_output_dropouts[slot] = DropoutWatch::starting_at(count);
        self.extra_output_drift[slot] = HeldFlag::default();
        self.dismissed
            .retain(|key| key.extra_output_slot() != Some(slot));
    }

    /// Errors always show.
    pub(crate) fn hides(&self, issue: &LiveIssue) -> bool {
        issue.severity == IssueSeverity::Warning && self.dismissed.contains(&issue.key)
    }

    /// A dismissal whose warning cleared, or became an error, comes back.
    /// The filter returns to All when nothing is left to show.
    fn settle(&mut self, issues: &[LiveIssue]) {
        self.dismissed.retain(|key| {
            issues
                .iter()
                .any(|issue| issue.key == *key && issue.severity == IssueSeverity::Warning)
        });
        if issues.iter().all(|issue| self.hides(issue)) {
            self.filter = IssueFilter::All;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IssueAction {
    AlignDevice(usize),
    ShowRouting(usize),
    OpenRouting,
    OpenDiagnostics,
    OpenDevices,
    CheckDriver,
    SetOutputBuffer(usize),
    LowLatencyOff,
    SharedOutput,
    AutoBridgeBuffer,
    ShowExtraOutput(usize),
    ExtraOutputAutoBridgeBuffer(usize),
    /// The graph buffer is fixed until the bridge restarts.
    RestartForDsp(u32),
    /// The safety ceiling has no control of its own.  The index matches
    /// [`Anchor::Output`].
    ShowOutput(usize),
}

impl IssueAction {
    pub(crate) fn label(self) -> String {
        match self {
            IssueAction::AlignDevice(_) => t!("issues.action.align_paths").into_owned(),
            IssueAction::ShowRouting(_) | IssueAction::OpenRouting => {
                t!("issues.action.show_output").into_owned()
            }
            IssueAction::OpenDiagnostics => t!("common.open_diagnostics").into_owned(),
            IssueAction::OpenDevices => t!("common.open_setup").into_owned(),
            IssueAction::CheckDriver => t!("common.check_driver").into_owned(),
            IssueAction::SetOutputBuffer(frames) => {
                t!("issues.action.set_buffer", frames = frames).into_owned()
            }
            IssueAction::LowLatencyOff => t!("issues.action.low_latency_off").into_owned(),
            IssueAction::SharedOutput => t!("issues.action.shared_output").into_owned(),
            IssueAction::AutoBridgeBuffer | IssueAction::ExtraOutputAutoBridgeBuffer(_) => {
                t!("issues.action.auto_bridge_buffer").into_owned()
            }
            IssueAction::RestartForDsp(frames) => {
                t!("issues.action.restart_for_dsp", frames = frames).into_owned()
            }
            IssueAction::ShowExtraOutput(_) | IssueAction::ShowOutput(_) => {
                t!("issues.action.show_output").into_owned()
            }
        }
    }
}

/// Why a DSP overload needs a restart: the graph buffer cannot change under
/// a running node.  The window asks before the bridge is torn down.
#[derive(Clone, Debug)]
pub(crate) struct DspRestartPrompt {
    pub(crate) current_frames: u32,
    pub(crate) target_frames: u32,
    pub(crate) rate: u32,
    pub(crate) avg_share: f32,
    pub(crate) peak_share: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LiveIssue {
    pub(crate) key: IssueKey,
    pub(crate) severity: IssueSeverity,
    pub(crate) title: String,
    pub(crate) detail: String,
    /// Sentence case: a path name, the clock output, an extra output,
    /// master or setup, in the interface language.
    pub(crate) place: String,
    pub(crate) anchor: Anchor,
    pub(crate) action: IssueAction,
    body: IssueBody,
    place_kind: IssuePlace,
}

impl LiveIssue {
    fn new(
        key: IssueKey,
        severity: IssueSeverity,
        body: IssueBody,
        place: IssuePlace,
        anchor: Anchor,
        action: IssueAction,
    ) -> Self {
        let mut issue = Self {
            key,
            severity,
            title: String::new(),
            detail: String::new(),
            place: String::new(),
            anchor,
            action,
            body,
            place_kind: place,
        };
        issue.retranslate();
        issue
    }

    /// A row outlives a language change; the stored text is only the last
    /// render of `body`.
    fn retranslate(&mut self) {
        self.place = self.place_kind.word();
        let (title, detail) = self.body.render(&self.place);
        self.title = title;
        self.detail = detail;
    }

    pub(crate) fn action_name(&self) -> String {
        t!(
            "issues.name.action",
            action = self.action.label(),
            title = self.title
        )
        .into_owned()
    }

    /// The safety ceiling stays while a device is still against it.
    pub(crate) fn dismissable(&self) -> bool {
        self.severity == IssueSeverity::Warning && self.key != IssueKey::SafetyCeiling
    }

    pub(crate) fn dismiss_name(&self) -> String {
        t!("issues.name.dismiss", title = self.title).into_owned()
    }

    pub(crate) fn show_label(&self) -> Cow<'static, str> {
        t!("issues.button.show")
    }

    pub(crate) fn show_name(&self) -> String {
        t!("issues.name.show", title = self.title).into_owned()
    }
}

/// The control a row points at, kept as a kind so a language change can
/// reword it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum IssuePlace {
    Setup,
    Master,
    Clock,
    Name(String),
}

impl IssuePlace {
    fn word(&self) -> String {
        match self {
            Self::Setup => t!("common.setup").into_owned(),
            Self::Master => t!("common.master").into_owned(),
            Self::Clock => t!("common.clock_output").into_owned(),
            Self::Name(name) => name.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DspBuffer {
    Graph,
    Output,
}

/// The remedy a dropout row offers, matching its action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LatencyRemedy {
    AutoBuffer,
    LowLatencyOff,
    Shared,
    Buffer(usize),
    Diagnostics,
}

impl LatencyRemedy {
    fn of(action: IssueAction) -> Self {
        match action {
            IssueAction::AutoBridgeBuffer => Self::AutoBuffer,
            IssueAction::LowLatencyOff => Self::LowLatencyOff,
            IssueAction::SharedOutput => Self::Shared,
            IssueAction::SetOutputBuffer(frames) => Self::Buffer(frames),
            _ => Self::Diagnostics,
        }
    }

    fn word(self) -> String {
        match self {
            Self::AutoBuffer => t!("issues.dropout.remedy_auto").into_owned(),
            Self::LowLatencyOff => t!("issues.dropout.remedy_low").into_owned(),
            Self::Shared => t!("issues.dropout.remedy_shared").into_owned(),
            Self::Buffer(frames) => {
                t!("issues.dropout.remedy_buffer", frames = frames).into_owned()
            }
            Self::Diagnostics => t!("issues.dropout.remedy_diagnostics").into_owned(),
        }
    }
}

/// An extra output's dropout row, whose remedies are its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ExtraRemedy {
    AutoBuffer,
    Buffer(usize),
    Diagnostics,
}

impl ExtraRemedy {
    fn of(action: IssueAction) -> Self {
        match action {
            IssueAction::ExtraOutputAutoBridgeBuffer(_) => Self::AutoBuffer,
            IssueAction::SetOutputBuffer(frames) => Self::Buffer(frames),
            _ => Self::Diagnostics,
        }
    }

    fn word(self, name: &str) -> String {
        match self {
            Self::AutoBuffer => t!("issues.extra.dropout.remedy_auto", name = name).into_owned(),
            Self::Buffer(frames) => t!(
                "issues.extra.dropout.remedy_buffer",
                frames = frames,
                name = name
            )
            .into_owned(),
            Self::Diagnostics => t!("issues.extra.dropout.remedy_diagnostics").into_owned(),
        }
    }
}

/// What a row says, apart from its words.
#[derive(Clone, Debug, PartialEq)]
enum IssueBody {
    Stop(StopReason, AlertBody),
    StartFailed(AlertBody),
    UnalignedSum {
        output: String,
        paths: Vec<String>,
        channels: Vec<usize>,
        spread_ms: f32,
        align: bool,
    },
    PastAlignment {
        names: Vec<String>,
        limit_ms: f32,
        output: String,
    },
    RoutedNowhere {
        path: String,
        audible: bool,
    },
    Dsp {
        buffer: DspBuffer,
        avg_share: f32,
        block_ms: f32,
        peak_share: f32,
        heaviest_ms: Option<f32>,
        /// The current graph buffer and the DSP-safe size.
        restart: Option<(u32, u32)>,
    },
    QuantumNotTaken(String),
    #[cfg(target_os = "linux")]
    QuantumUnknown(String),
    #[cfg(target_os = "linux")]
    QuantumMisfit {
        output_samples: u32,
        graph_samples: u32,
        larger: bool,
    },
    #[cfg(target_os = "linux")]
    QuantumNotLow {
        graph_samples: u32,
        ms: f32,
        asked: u32,
    },
    Driver,
    Dropout {
        count: u64,
        since_last: Duration,
        run: u64,
        burst: bool,
        remedy: LatencyRemedy,
    },
    Silent {
        name: String,
        dropouts: bool,
    },
    SafetyCeiling {
        name: String,
        reduction_db: f32,
    },
    ExtraSilent {
        name: String,
        retrying: bool,
    },
    ExtraDropout {
        name: String,
        count: u64,
        since_last: Duration,
        run: u64,
        burst: bool,
        remedy: ExtraRemedy,
    },
    ExtraDrift {
        name: String,
        ppm: f32,
    },
}

impl IssueBody {
    fn render(&self, place: &str) -> (String, String) {
        match self {
            Self::Stop(reason, body) => {
                let detail = match reason.next_step() {
                    // The engine's detail is English; keep the translated
                    // instruction in its own paragraph.
                    Some(next) => format!("{}\n\n{next}", body.text()),
                    None => body.text(),
                };
                (reason.title().into_owned(), detail)
            }
            Self::StartFailed(body) => (
                t!("common.the_bridge_did_not_start").into_owned(),
                body.text(),
            ),
            Self::UnalignedSum {
                output,
                paths,
                channels,
                spread_ms,
                align,
            } => {
                let alignment = if *align {
                    t!("issues.unaligned.trims_pull")
                } else {
                    t!("issues.unaligned.align_off")
                };
                let detail = t!(
                    "issues.unaligned.detail",
                    paths = paths.join(&t!("issues.list.and")),
                    channels = crate::app::alignment::channel_list(channels),
                    spread = format!("{spread_ms:.1}"),
                    alignment = alignment,
                );
                (
                    t!("issues.unaligned.title", output = output).into_owned(),
                    detail.into_owned(),
                )
            }
            Self::PastAlignment {
                names,
                limit_ms,
                output,
            } => (
                t!(
                    "issues.past_alignment.title",
                    paths = names.join(&t!("issues.list.and"))
                )
                .into_owned(),
                t!(
                    "issues.past_alignment.detail",
                    ms = format!("{limit_ms:.0}"),
                    samples = MAX_ALIGN,
                    output = output,
                )
                .into_owned(),
            ),
            Self::RoutedNowhere { path, audible } => {
                let title = if *audible {
                    t!("issues.routed.audible.title", path = path)
                } else {
                    t!("issues.routed.nowhere.title", path = path)
                };
                let detail = if *audible {
                    t!("issues.routed.audible.detail")
                } else {
                    t!("issues.routed.nowhere.detail")
                };
                (title.into_owned(), detail.into_owned())
            }
            Self::Dsp {
                buffer,
                avg_share,
                block_ms,
                peak_share,
                heaviest_ms,
                restart,
            } => {
                let buffer_word = match buffer {
                    DspBuffer::Graph => t!("issues.dsp.buffer_graph"),
                    DspBuffer::Output => t!("issues.dsp.buffer_output"),
                };
                let shares = t!(
                    "issues.dsp.shares",
                    avg = format!("{:.0}", avg_share * 100.0),
                    ms = format!("{block_ms:.1}"),
                    buffer = buffer_word.as_ref(),
                    peak = format!("{:.0}", peak_share * 100.0),
                );
                let title = t!("issues.dsp.title", buffer = buffer_word.as_ref());
                let mut detail = match heaviest_ms {
                    Some(ms) => t!(
                        "issues.dsp.detail_most",
                        shares = shares,
                        place = place,
                        ms = format!("{ms:.2}"),
                        buffer = buffer_word.as_ref(),
                    )
                    .into_owned(),
                    None => t!("issues.dsp.detail", shares = shares).into_owned(),
                };
                if let Some((frames, target)) = restart {
                    detail = format!(
                        "{detail} {}",
                        t!("issues.dsp.restart_note", frames = frames, target = target)
                    );
                }
                (title.into_owned(), detail)
            }
            Self::QuantumNotTaken(detail) => (
                t!("issues.quantum.not_taken.title").into_owned(),
                detail.clone(),
            ),
            #[cfg(target_os = "linux")]
            Self::QuantumUnknown(detail) => (
                t!("issues.quantum.unknown.title").into_owned(),
                detail.clone(),
            ),
            #[cfg(target_os = "linux")]
            Self::QuantumMisfit {
                output_samples,
                graph_samples,
                larger,
            } => {
                let detail = if *larger {
                    t!(
                        "issues.quantum.misfit.larger",
                        output = output_samples,
                        graph = graph_samples
                    )
                } else {
                    t!(
                        "issues.quantum.misfit.divides",
                        output = output_samples,
                        graph = graph_samples
                    )
                };
                (
                    t!("issues.quantum.misfit.title").into_owned(),
                    detail.into_owned(),
                )
            }
            #[cfg(target_os = "linux")]
            Self::QuantumNotLow {
                graph_samples,
                ms,
                asked,
            } => (
                t!("issues.quantum.not_low.title").into_owned(),
                t!(
                    "issues.quantum.not_low.detail",
                    graph = graph_samples,
                    ms = format!("{ms:.1}"),
                    asked = asked,
                )
                .into_owned(),
            ),
            Self::Driver => (
                t!("issues.driver.title").into_owned(),
                t!("issues.driver.detail").into_owned(),
            ),
            Self::Dropout {
                count,
                since_last,
                run,
                burst,
                remedy,
            } => {
                let title = if *burst {
                    t!("issues.dropout.title_burst")
                } else {
                    t!("issues.dropout.title")
                };
                (
                    title.into_owned(),
                    t!(
                        "issues.dropout.detail",
                        dropouts = dropout_text(*count),
                        when = ago_text(*since_last),
                        run = dropout_text(*run),
                        remedy = remedy.word(),
                    )
                    .into_owned(),
                )
            }
            Self::Silent { name, dropouts } => {
                let title = if *dropouts {
                    t!("issues.silent.title_error")
                } else {
                    t!("issues.silent.title_warning")
                };
                let detail = if *dropouts {
                    t!("issues.silent.detail_error", name = name)
                } else {
                    t!("issues.silent.detail_warning", name = name)
                };
                (title.into_owned(), detail.into_owned())
            }
            Self::SafetyCeiling { name, reduction_db } => (
                t!("issues.ceiling.title", name = name).into_owned(),
                t!(
                    "issues.ceiling.detail",
                    ceiling = format!("{:.1}", -SAFETY_CEILING_DB),
                    reduction = format!("{reduction_db:.1}"),
                )
                .into_owned(),
            ),
            Self::ExtraSilent { name, retrying } => {
                let detail = if *retrying {
                    t!("issues.extra.retrying.detail")
                } else {
                    t!("issues.extra.not_listed.detail")
                };
                (
                    t!("issues.extra.silent.title", name = name).into_owned(),
                    detail.into_owned(),
                )
            }
            Self::ExtraDropout {
                name,
                count,
                since_last,
                run,
                burst,
                remedy,
            } => {
                let title = if *burst {
                    t!("issues.extra.dropout.title_burst", name = name)
                } else {
                    t!("issues.extra.dropout.title", name = name)
                };
                (
                    title.into_owned(),
                    t!(
                        "issues.extra.dropout.detail",
                        dropouts = dropout_text(*count),
                        when = ago_text(*since_last),
                        run = dropout_text(*run),
                        remedy = remedy.word(name),
                    )
                    .into_owned(),
                )
            }
            Self::ExtraDrift { name, ppm } => (
                t!("issues.extra.drift.title", name = name).into_owned(),
                t!("issues.extra.drift.detail", ppm = format!("{ppm:.0}")).into_owned(),
            ),
        }
    }
}

impl RigWerkApp {
    pub(crate) fn tick_issues(&mut self, now: Instant) {
        self.follow_extra_output_slots();
        if self.engine.state == EngineState::Running {
            self.issue_state
                .dropouts
                .update(self.snapshot.dropouts, now);
            for (watch, &count) in self
                .issue_state
                .extra_output_dropouts
                .iter_mut()
                .zip(&self.snapshot.extra_output_dropouts)
            {
                watch.update(count, now);
            }
            for (held, &pinned) in self
                .issue_state
                .extra_output_drift
                .iter_mut()
                .zip(&self.snapshot.extra_output_drift_at_limit)
            {
                held.update(pinned, now, DRIFT_RAISE_AFTER, DRIFT_CLEAR_AFTER);
            }
        }
        let silence = self.silence_input(now);
        self.issue_state.silence.update(silence, now);
        let total = self.engine.total_dsp_time().unwrap_or_default();
        self.issue_state.dsp = self
            .issue_state
            .dsp
            .next(total.avg_share(), total.peak_share());
        self.offer_dsp_restart();
        let issues = self.live_issues();
        self.issue_state.settle(&issues);
        self.open_on_new_error(&issues);
        self.issue_state.current = issues;
    }

    /// Another device in the slot starts its watches over.
    fn follow_extra_output_slots(&mut self) {
        let id = |slot: usize| {
            self.extra_outputs
                .get(slot)
                .map_or("", |pref| pref.id.as_str())
        };
        let Some(ids) = &mut self.issue_state.extra_output_ids else {
            self.issue_state.extra_output_ids =
                Some(std::array::from_fn(|slot| id(slot).to_owned()));
            return;
        };
        let mut changed = [false; MAX_EXTRA_OUTPUTS];
        for (slot, seen) in ids.iter_mut().enumerate() {
            if seen != id(slot) {
                *seen = id(slot).to_owned();
                changed[slot] = true;
            }
        }
        for slot in (0..MAX_EXTRA_OUTPUTS).filter(|&slot| changed[slot]) {
            let count = self.snapshot.extra_output_dropouts[slot];
            self.issue_state.forget_extra_output(slot, count);
        }
    }

    /// Armed only for a PipeWire low-latency bridge: the sink monitor is
    /// not WASAPI's.  Parked when nothing should reach the clock output.
    fn silence_input(&mut self, now: Instant) -> SilenceInput {
        let monitor = self.engine.sink_monitor_peak(now);
        let channels =
            (self.snapshot.output_channels as usize).clamp(1, self.snapshot.out_channels.len());
        let sent = self.snapshot.out_channels[..channels]
            .iter()
            .copied()
            .fold(0.0, f32::max);
        let routed = self
            .path_infos()
            .iter()
            .any(|info| !info.mute && self.path_reaches_device(info.slot, 0));
        SilenceInput {
            armed: cfg!(target_os = "linux")
                && self.engine.state == EngineState::Running
                && self.low_latency_output,
            sent,
            monitor,
            parked: self.mute || self.clock_output.mute || !routed,
            dropouts: self.issue_state.dropouts.episode().is_some(),
        }
    }

    /// Checks the banner without moving the watches.
    #[cfg(test)]
    pub(crate) fn expand_on_new_error(&mut self) {
        let issues = self.live_issues();
        self.open_on_new_error(&issues);
    }

    /// Refreshes the drawer's rows without moving the watches or latches.
    #[cfg(test)]
    pub(crate) fn refresh_issues(&mut self) {
        self.issue_state.current = self.live_issues();
    }

    /// A new error returns a warnings-only filter to All.  Only a stop or an
    /// overload raises the banner; the rest stay in the drawer.
    fn open_on_new_error(&mut self, issues: &[LiveIssue]) {
        let errors: Vec<IssueKey> = issues
            .iter()
            .filter(|issue| issue.severity == IssueSeverity::Error)
            .map(|issue| issue.key)
            .collect();
        let banners: Vec<&LiveIssue> = issues
            .iter()
            .filter(|issue| issue.severity == IssueSeverity::Error && issue.key.raises_banner())
            .collect();
        let fresh = errors
            .iter()
            .any(|key| !self.issue_state.seen_errors.contains(key));
        if fresh && !self.issue_state.filter.admits(IssueSeverity::Error) {
            self.issue_state.filter = IssueFilter::All;
        }
        if banners.is_empty() {
            self.chrome.error_title = None;
            self.chrome.error_key = None;
            self.chrome.error_dismissed = false;
        } else if fresh {
            let first = banners[0];
            self.chrome.error_title = Some(first.title.clone());
            self.chrome.error_key = Some(first.key);
            self.chrome.error_dismissed = false;
        } else if let Some(key) = self.chrome.error_key {
            if let Some(issue) = banners.iter().find(|issue| issue.key == key) {
                self.chrome.error_title = Some(issue.title.clone());
            } else {
                self.chrome.error_title = None;
                self.chrome.error_key = None;
            }
        }
        self.issue_state.seen_errors = errors;
    }

    pub(crate) fn issue_view(&self) -> IssueView {
        let issues = &self.issue_state.current;
        let total = issues.len();
        let mut visible: Vec<LiveIssue> = issues
            .iter()
            .filter(|issue| !self.issue_state.hides(issue))
            .cloned()
            .collect();
        for issue in &mut visible {
            issue.retranslate();
        }
        IssueView {
            hidden: total - visible.len(),
            visible,
        }
    }

    pub(crate) fn set_issue_filter(&mut self, filter: IssueFilter) {
        self.issue_state.filter = filter;
    }

    pub(crate) fn dismiss_issue(&mut self, key: IssueKey) {
        let warning = self
            .issue_state
            .current
            .iter()
            .any(|issue| issue.key == key && issue.dismissable());
        if warning && !self.issue_state.dismissed.contains(&key) {
            self.issue_state.dismissed.push(key);
        }
    }

    pub(crate) fn restore_dismissed_issues(&mut self) {
        self.issue_state.dismissed.clear();
    }

    pub(crate) fn show_issue(&mut self, anchor: Anchor) {
        self.close_drawer();
        self.set_page(crate::app::Page::Console);
        match anchor {
            Anchor::Setup(section) => {
                self.open_setup(section);
                return;
            }
            Anchor::Input | Anchor::Master => self.close_sheet(),
            Anchor::Path(slot) => {
                self.open_sheet(crate::app::screen::Sheet::Path { path: slot });
            }
            Anchor::Output(index) => {
                self.open_sheet(crate::app::screen::Sheet::Output { output: index });
            }
        }
        self.chrome.setup_section = None;
    }

    /// Errors sort before warnings, so `min` is the worst.
    pub(crate) fn anchor_severity(&self, anchor: Anchor) -> Option<IssueSeverity> {
        self.issue_view()
            .visible
            .iter()
            .filter(|issue| same_strip(issue.anchor, anchor))
            .map(|issue| issue.severity)
            .min()
    }

    /// Only reads.  The state moves in [`Self::tick_issues`].
    pub(crate) fn live_issues(&self) -> Vec<LiveIssue> {
        let infos = self.path_infos();
        let rows = self.output_device_rows();
        let mut issues = Vec::new();
        self.stopped_bridge_issue(&mut issues);
        self.start_failed_issue(&mut issues);
        self.unaligned_sum_issues(&rows, &mut issues);
        self.clamped_issues(&infos, &rows, &mut issues);
        self.unheard_path_issues(&infos, &mut issues);
        self.dsp_issue(&infos, &mut issues);
        self.quantum_issue(&mut issues);
        self.driver_issue(&mut issues);
        self.dropout_issue(&mut issues);
        self.silence_issue(&rows, &mut issues);
        self.safety_ceiling_issue(&rows, &mut issues);
        self.extra_output_issues(&rows, &mut issues);
        issues.sort_by_key(|issue| issue.severity);
        issues
    }

    /// Not while the alert window is up.  The row is what stays once it
    /// is dismissed.
    fn stopped_bridge_issue(&self, issues: &mut Vec<LiveIssue>) {
        let Some((reason, detail)) = &self.issue_state.stopped else {
            return;
        };
        if self.device_alert.is_some() || self.start_alert.is_some() {
            return;
        }
        let action = match reason {
            StopReason::DeviceLost => IssueAction::OpenDevices,
            StopReason::Callback(_) | StopReason::Error => IssueAction::OpenDiagnostics,
        };
        issues.push(LiveIssue::new(
            IssueKey::BridgeStopped,
            IssueSeverity::Error,
            IssueBody::Stop(*reason, detail.clone()),
            IssuePlace::Setup,
            // No diagnostics anchor yet: the row keeps Setup until there is
            // one, even when its action opens Diagnostics.
            Anchor::Setup(crate::app::screen::SetupSection::Devices),
            action,
        ));
    }

    /// The alert window is the hard stop; the row is what stays once it is
    /// dismissed.
    fn start_failed_issue(&self, issues: &mut Vec<LiveIssue>) {
        let Some(detail) = &self.issue_state.start_failed else {
            return;
        };
        if self.device_alert.is_some() || self.start_alert.is_some() {
            return;
        }
        issues.push(LiveIssue::new(
            IssueKey::BridgeStartFailed,
            IssueSeverity::Error,
            IssueBody::StartFailed(detail.clone()),
            IssuePlace::Setup,
            Anchor::Setup(crate::app::screen::SetupSection::Devices),
            IssueAction::OpenDevices,
        ));
    }

    fn unaligned_sum_issues(&self, rows: &[OutputDeviceRow], issues: &mut Vec<LiveIssue>) {
        if self.path_count() < 2 {
            return;
        }
        for (device, row) in rows.iter().enumerate() {
            let Some(warning) = self
                .routing_warnings(device)
                .into_iter()
                .find(|warning| warning.kind == RoutingWarningKind::Sum)
            else {
                continue;
            };
            let names: Vec<String> = warning
                .paths
                .iter()
                .filter_map(|&slot| self.paths[slot].as_ref().map(|path| path.name.clone()))
                .collect();
            // Only the paths in the sum: others on the device do not comb.
            let arrivals: Vec<f32> = self
                .device_alignment(device)
                .map(|alignment| {
                    warning
                        .paths
                        .iter()
                        .filter_map(|&slot| alignment.arrival_ms[slot])
                        .collect()
                })
                .unwrap_or_default();
            let spread = arrivals.iter().copied().fold(f32::MIN, f32::max)
                - arrivals.iter().copied().fold(f32::MAX, f32::min);
            let spread = if arrivals.is_empty() { 0.0 } else { spread };
            let align = self.device_align(device);
            issues.push(LiveIssue::new(
                IssueKey::UnalignedSum(device),
                IssueSeverity::Warning,
                IssueBody::UnalignedSum {
                    output: row.name.clone(),
                    paths: names,
                    channels: warning.channels,
                    spread_ms: spread,
                    align,
                },
                output_place(rows, device),
                Anchor::Output(device),
                if align {
                    IssueAction::ShowRouting(device)
                } else {
                    IssueAction::AlignDevice(device)
                },
            ));
        }
    }

    fn clamped_issues(
        &self,
        infos: &[PathInfo],
        rows: &[OutputDeviceRow],
        issues: &mut Vec<LiveIssue>,
    ) {
        if self.path_count() < 2 {
            return;
        }
        let rate = self.engine.plugin_rate().max(1);
        for (device, row) in rows.iter().enumerate() {
            let Some(alignment) = self.device_alignment(device) else {
                continue;
            };
            if !alignment.align || !alignment.clamped || alignment.path_count() < 2 {
                continue;
            }
            // A return counts its wait for its senders too.
            let latencies = self.engine.path_latencies();
            let names: Vec<&str> = infos
                .iter()
                .filter(|info| {
                    alignment.per_path[info.slot].is_some() && latencies[info.slot] > MAX_ALIGN
                })
                .map(|info| info.name.as_str())
                .collect();
            issues.push(LiveIssue::new(
                IssueKey::PastAlignment(device),
                IssueSeverity::Warning,
                IssueBody::PastAlignment {
                    names: names.into_iter().map(str::to_owned).collect(),
                    limit_ms: MAX_ALIGN as f32 * 1000.0 / rate as f32,
                    output: row.name.clone(),
                },
                output_place(rows, device),
                Anchor::Output(device),
                IssueAction::ShowRouting(device),
            ));
        }
    }

    /// A muted path is parked on purpose and does not warn.  A path whose
    /// send reaches an unmuted return that is heard is heard too.
    fn unheard_path_issues(&self, infos: &[PathInfo], issues: &mut Vec<LiveIssue>) {
        let devices = self.device_settings();
        let played = |slot: usize| {
            devices
                .iter()
                .enumerate()
                .any(|(device, settings)| !settings.mute && self.path_reaches_device(slot, device))
        };
        for info in infos {
            if info.mute {
                continue;
            }
            let through_return = self.return_slots().into_iter().any(|ret| {
                self.paths[ret].as_ref().is_some_and(|path| !path.mix.mute)
                    && rigwerk_audio::path_level_gain(self.path_send(info.slot, ret)) > 0.0
                    && played(ret)
            });
            if played(info.slot) || through_return {
                continue;
            }
            issues.push(LiveIssue::new(
                IssueKey::RoutedNowhere(info.slot),
                IssueSeverity::Warning,
                IssueBody::RoutedNowhere {
                    path: info.name.clone(),
                    audible: info.routed,
                },
                IssuePlace::Name(info.name.clone()),
                Anchor::Path(info.slot),
                IssueAction::OpenRouting,
            ));
        }
    }

    /// The larger graph a restart would ask for, when one can help.  Only
    /// Low latency writes the force, and Standard already asked the node for
    /// the DSP floor.  A failed force leaves nothing to restart for.
    #[cfg(target_os = "linux")]
    fn dsp_restart_target(&self) -> Option<u32> {
        if self.engine.state != EngineState::Running
            || !self.low_latency_output
            || !rigwerk_audio::is_native_id(&self.selected_output().id)
            || self.engine.quantum_note().is_some()
            || !self.engine.shared.dsp_active()
        {
            return None;
        }
        let current = self.snapshot.output_step_frames.max(1);
        let target = rigwerk_audio::dsp_safe_frames(self.clock_rate());
        (target > current).then_some(target)
    }

    /// The window's facts, or `None` when a restart cannot change the graph.
    #[cfg(target_os = "linux")]
    fn dsp_restart_prompt(&self) -> Option<DspRestartPrompt> {
        let target_frames = self.dsp_restart_target()?;
        let total = self.engine.total_dsp_time().unwrap_or_default();
        Some(DspRestartPrompt {
            current_frames: self.snapshot.output_step_frames.max(1),
            target_frames,
            rate: self.clock_rate(),
            avg_share: total.avg_share(),
            peak_share: total.peak_share(),
        })
    }

    /// An overload that has become an error opens the restart window itself;
    /// a warning stays in the issue list until the person asks.
    fn offer_dsp_restart(&mut self) {
        #[cfg(target_os = "linux")]
        {
            if self.screenshot.is_some() {
                return;
            }
            if self.issue_state.dsp.severity() != Some(IssueSeverity::Error) {
                if self.issue_state.dsp.severity().is_none() {
                    self.issue_state.dsp_restart_declined = false;
                }
                return;
            }
            if self.dsp_restart.is_some() || self.issue_state.dsp_restart_declined {
                return;
            }
            if let Some(prompt) = self.dsp_restart_prompt() {
                self.dsp_restart = Some(prompt);
            }
        }
    }

    /// The mixer run's time per buffer.  The anchor is the heaviest
    /// path, or Master when there is none.
    fn dsp_issue(&self, infos: &[PathInfo], issues: &mut Vec<LiveIssue>) {
        // The screenshot renderer's startup peak is not the rig's: a shot
        // waits on Xvfb's software GL, not on audio.
        if self.screenshot.is_some() {
            return;
        }
        let Some(severity) = self.issue_state.dsp.severity() else {
            return;
        };
        let total = self.engine.total_dsp_time().unwrap_or_default();
        let buffer_ns = total.block_ns as f32;
        let (avg_share, peak_share) = (total.avg_share(), total.peak_share());
        let mut heaviest: Option<(usize, String, f32)> = None;
        for info in infos {
            let most = self
                .engine
                .path_dsp_time(info.slot)
                .map(|time| time.avg_ns as f32)
                .unwrap_or(0.0);
            if heaviest.as_ref().is_none_or(|(_, _, top)| most > *top) {
                heaviest = Some((info.slot, info.name.clone(), most));
            }
        }
        let (anchor, place, heaviest_ms) = match heaviest {
            Some((slot, name, most)) => {
                (Anchor::Path(slot), IssuePlace::Name(name), Some(most / 1e6))
            }
            None => (Anchor::Master, IssuePlace::Master, None),
        };
        #[cfg(target_os = "linux")]
        let restart = self.dsp_restart_target();
        #[cfg(not(target_os = "linux"))]
        let restart: Option<u32> = None;
        let action =
            restart.map_or_else(|| self.safer_latency_action(), IssueAction::RestartForDsp);
        issues.push(LiveIssue::new(
            IssueKey::Dsp,
            severity,
            IssueBody::Dsp {
                buffer: if self.snapshot.direct {
                    DspBuffer::Graph
                } else {
                    DspBuffer::Output
                },
                avg_share,
                block_ms: buffer_ns / 1e6,
                peak_share,
                heaviest_ms,
                restart: restart.map(|target| (self.snapshot.output_step_frames.max(1), target)),
            },
            place,
            anchor,
            action,
        ));
    }

    /// One row: a failed change, a misfit and a buffer that is not low are
    /// one problem.
    fn quantum_issue(&self, issues: &mut Vec<LiveIssue>) {
        if let Some(note) = self.engine.quantum_note() {
            issues.push(LiveIssue::new(
                IssueKey::QuantumNotTaken,
                IssueSeverity::Warning,
                IssueBody::QuantumNotTaken(note.to_owned()),
                IssuePlace::Setup,
                Anchor::Setup(crate::app::screen::SetupSection::Clock),
                IssueAction::OpenDiagnostics,
            ));
        } else {
            #[cfg(target_os = "linux")]
            if let Some(issue) = self
                .quantum
                .as_ref()
                .and_then(|info| self.quantum_info_issue(info))
            {
                issues.push(issue);
            }
        }
    }

    /// A large graph buffer with Low latency off is the chosen one.  Before
    /// the bridge runs it is still the idle desktop buffer.  Neither warns.
    #[cfg(target_os = "linux")]
    pub(crate) fn quantum_info_issue(&self, info: &QuantumInfo) -> Option<LiveIssue> {
        let graph_samples = info.quantum;
        let anchor = Anchor::Setup(crate::app::screen::SetupSection::Clock);
        if !info.available || graph_samples == 0 {
            return self.low_latency_output.then(|| {
                LiveIssue::new(
                    IssueKey::QuantumUnknown,
                    IssueSeverity::Warning,
                    IssueBody::QuantumUnknown(info.note.clone()),
                    IssuePlace::Setup,
                    anchor,
                    IssueAction::OpenDiagnostics,
                )
            });
        }
        let output_samples = info.alsa_period;
        if output_samples > 0 && !info.fits {
            let fitting = BUFFERS.iter().rev().copied().find(|&samples| {
                samples as u32 <= graph_samples && graph_samples.is_multiple_of(samples as u32)
            });
            let action = match fitting {
                // The buffer is what the output asked for: changing it helps.
                Some(samples) if output_samples as usize == self.output_buffer => {
                    IssueAction::SetOutputBuffer(samples)
                }
                _ if self.low_latency_output => IssueAction::LowLatencyOff,
                _ => IssueAction::OpenDiagnostics,
            };
            return Some(LiveIssue::new(
                IssueKey::QuantumMisfit,
                IssueSeverity::Warning,
                IssueBody::QuantumMisfit {
                    output_samples,
                    graph_samples,
                    larger: output_samples > graph_samples,
                },
                IssuePlace::Setup,
                anchor,
                action,
            ));
        }
        let running = self.engine.state == EngineState::Running;
        (!info.low_latency && self.low_latency_output && running).then(|| {
            LiveIssue::new(
                IssueKey::QuantumNotLow,
                IssueSeverity::Warning,
                IssueBody::QuantumNotLow {
                    graph_samples,
                    ms: graph_samples as f32 / info.rate.max(1) as f32 * 1000.0,
                    asked: self.low_latency_frames(),
                },
                IssuePlace::Setup,
                anchor,
                IssueAction::OpenDiagnostics,
            )
        })
    }

    /// The mode shows what was asked for, not what the driver allows.  Not
    /// while a check is running.
    fn driver_issue(&self, issues: &mut Vec<LiveIssue>) {
        if !self.output_driver_checkable()
            || !self.wants_low_latency_output()
            || self.driver_probe_job.is_some()
            || self.output_actual().is_some()
        {
            return;
        }
        issues.push(LiveIssue::new(
            IssueKey::Driver,
            IssueSeverity::Warning,
            IssueBody::Driver,
            IssuePlace::Setup,
            Anchor::Setup(crate::app::screen::SetupSection::Devices),
            IssueAction::CheckDriver,
        ));
    }

    fn dropout_issue(&self, issues: &mut Vec<LiveIssue>) {
        if self.engine.state != EngineState::Running {
            return;
        }
        let watch = &self.issue_state.dropouts;
        let Some(episode) = watch.episode() else {
            return;
        };
        let action = self.safer_latency_action();
        issues.push(LiveIssue::new(
            IssueKey::Dropouts,
            if episode.burst {
                IssueSeverity::Error
            } else {
                IssueSeverity::Warning
            },
            IssueBody::Dropout {
                count: episode.count,
                since_last: episode.since_last,
                run: watch.run_count(),
                burst: episode.burst,
                remedy: LatencyRemedy::of(action),
            },
            IssuePlace::Clock,
            Anchor::Output(0),
            action,
        ));
    }

    /// An error only with recent dropouts.  Without them the stream may
    /// just be muted in the desktop mixer.
    fn silence_issue(&self, rows: &[OutputDeviceRow], issues: &mut Vec<LiveIssue>) {
        if self.engine.state != EngineState::Running || !self.issue_state.silence.silent() {
            return;
        }
        let name = self.selected_output().name.clone();
        let device = rows.iter().position(|row| row.name == name).unwrap_or(0);
        let dropouts = self.issue_state.dropouts.episode().is_some();
        issues.push(LiveIssue::new(
            IssueKey::SinkSilent,
            if dropouts {
                IssueSeverity::Error
            } else {
                IssueSeverity::Warning
            },
            IssueBody::Silent { name, dropouts },
            output_place(rows, device),
            Anchor::Output(device),
            IssueAction::LowLatencyOff,
        ));
    }

    /// Muted, missing and switched-off virtual devices are not playing.
    fn safety_ceiling_issue(&self, rows: &[OutputDeviceRow], issues: &mut Vec<LiveIssue>) {
        if self.engine.state != EngineState::Running {
            return;
        }
        let mut worst: Option<(usize, String, f32)> = None;
        for (device, row) in rows.iter().enumerate() {
            if row.settings.mute || row.missing || (row.virtual_output && !row.virtual_output_on) {
                continue;
            }
            let gr = row.reduction_db;
            if gr.is_finite()
                && gr >= SAFETY_GR_DB
                && worst.as_ref().is_none_or(|(_, _, top)| gr > *top)
            {
                worst = Some((device, row.name.clone(), gr));
            }
        }
        let Some((device, name, gr)) = worst else {
            return;
        };
        issues.push(LiveIssue::new(
            IssueKey::SafetyCeiling,
            IssueSeverity::Warning,
            IssueBody::SafetyCeiling {
                name,
                reduction_db: gr,
            },
            output_place(rows, device),
            Anchor::Output(device),
            IssueAction::ShowOutput(device),
        ));
    }

    /// A missing extra output plays nothing, so it gets that one row only.
    fn extra_output_issues(&self, rows: &[OutputDeviceRow], issues: &mut Vec<LiveIssue>) {
        if self.engine.state != EngineState::Running {
            return;
        }
        for row in rows {
            let Some(slot) = row
                .extra_output_index
                .filter(|&slot| slot < MAX_EXTRA_OUTPUTS)
            else {
                continue;
            };
            let name = &row.name;
            let place = output_place(rows, slot + 1);
            let anchor = Anchor::Output(slot + 1);
            let retrying = self.snapshot.extra_output_missing[slot];
            let drifting = self.issue_state.extra_output_drift[slot].raised();
            let dropping = self.issue_state.extra_output_dropouts[slot]
                .episode()
                .is_some();
            if !retrying && !row.missing && !drifting && !dropping {
                continue;
            }
            if retrying || row.missing {
                issues.push(LiveIssue::new(
                    if retrying {
                        IssueKey::ExtraOutputRetrying(slot)
                    } else {
                        IssueKey::ExtraOutputNotListed(slot)
                    },
                    IssueSeverity::Warning,
                    IssueBody::ExtraSilent {
                        name: name.clone(),
                        retrying,
                    },
                    place,
                    anchor,
                    IssueAction::ShowExtraOutput(slot),
                ));
                continue;
            }
            let watch = &self.issue_state.extra_output_dropouts[slot];
            if let Some(episode) = watch.episode() {
                let action = self.extra_output_safer_action(slot);
                issues.push(LiveIssue::new(
                    IssueKey::ExtraOutputDropouts(slot),
                    if episode.burst {
                        IssueSeverity::Error
                    } else {
                        IssueSeverity::Warning
                    },
                    IssueBody::ExtraDropout {
                        name: name.clone(),
                        count: episode.count,
                        since_last: episode.since_last,
                        run: watch.run_count(),
                        burst: episode.burst,
                        remedy: ExtraRemedy::of(action),
                    },
                    place.clone(),
                    anchor,
                    action,
                ));
            }
            if self.issue_state.extra_output_drift[slot].raised() {
                issues.push(LiveIssue::new(
                    IssueKey::ExtraOutputDrift(slot),
                    IssueSeverity::Warning,
                    IssueBody::ExtraDrift {
                        name: name.clone(),
                        ppm: EXTRA_OUTPUT_DRIFT_LIMIT_PPM,
                    },
                    place,
                    anchor,
                    IssueAction::OpenDiagnostics,
                ));
            }
        }
    }

    /// Low latency and the WASAPI mode govern the clock output only.
    pub(crate) fn extra_output_safer_action(&self, extra_output: usize) -> IssueAction {
        let safe = self.extra_outputs.get(extra_output).is_none_or(|pref| {
            bridge_buffer_from_pref(pref.bridge_buffer_mode) == BufferMode::Auto
        });
        if !safe {
            return IssueAction::ExtraOutputAutoBridgeBuffer(extra_output);
        }
        BUFFERS
            .iter()
            .copied()
            .find(|&frames| frames > self.output_buffer)
            .map_or(IssueAction::OpenDiagnostics, IssueAction::SetOutputBuffer)
    }

    /// Auto bridge buffer, then low latency off, then a larger output
    /// buffer: the most room for the least added latency.
    pub(crate) fn safer_latency_action(&self) -> IssueAction {
        if !self.snapshot.direct && self.bridge_buffer_mode != BufferMode::Auto {
            return IssueAction::AutoBridgeBuffer;
        }
        if self.selected_output().asio_clsid.is_some() {
            return IssueAction::OpenDiagnostics;
        }
        if self.wants_low_latency_output() {
            return if cfg!(target_os = "windows") {
                IssueAction::SharedOutput
            } else {
                IssueAction::LowLatencyOff
            };
        }
        BUFFERS
            .iter()
            .copied()
            .find(|&frames| frames > self.output_buffer)
            .map_or(IssueAction::OpenDiagnostics, IssueAction::SetOutputBuffer)
    }

    pub(crate) fn apply_issue_action(&mut self, action: IssueAction) {
        match action {
            IssueAction::AlignDevice(device) => {
                self.set_device_align(device, true);
                let name = self
                    .output_device_rows()
                    .get(device)
                    .map_or_else(|| "Output device".to_owned(), |row| row.name.clone());
                self.push_log(
                    format!("{name}: alignment on, the paths line up again."),
                    LogTone::Teal,
                );
            }
            IssueAction::ShowRouting(device) => {
                self.routing_device = device;
                self.open_sheet(crate::app::screen::Sheet::Output { output: device });
            }
            IssueAction::OpenRouting => {
                self.open_sheet(crate::app::screen::Sheet::Output { output: 0 });
            }
            IssueAction::OpenDiagnostics => self.open_diagnostics(),
            IssueAction::OpenDevices => {
                self.open_setup(crate::app::screen::SetupSection::Devices);
            }
            IssueAction::CheckDriver => self.start_output_driver_check(true),
            IssueAction::SetOutputBuffer(frames) => {
                self.set_output_buffer(frames);
                self.push_log(
                    format!("Output buffer set to {} samples.", self.output_buffer),
                    LogTone::Blue,
                );
            }
            IssueAction::LowLatencyOff => self.set_low_latency_output(false),
            IssueAction::RestartForDsp(_) => {
                // The graph may have moved since the row was built.  A
                // restart that no longer helps does not open a window.
                #[cfg(target_os = "linux")]
                {
                    self.dsp_restart = self.dsp_restart_prompt();
                }
            }
            IssueAction::SharedOutput => {
                self.set_wasapi_output_mode(rigwerk_audio::WasapiOutputMode::Shared);
                self.push_log("WASAPI clock: Shared output.", LogTone::Muted);
            }
            IssueAction::AutoBridgeBuffer => {
                self.set_bridge_buffer_mode(BufferMode::Auto);
                self.push_log("Bridge buffer: Auto.", LogTone::Amber);
            }
            IssueAction::ShowExtraOutput(extra_output) => {
                // Row 0 is the clock output.
                self.open_sheet(crate::app::screen::Sheet::Output {
                    output: extra_output + 1,
                });
            }
            IssueAction::ShowOutput(device) => {
                self.open_sheet(crate::app::screen::Sheet::Output { output: device });
            }
            IssueAction::ExtraOutputAutoBridgeBuffer(extra_output) => {
                let Some(name) = self.extra_outputs.get(extra_output).map(|pref| {
                    if pref.name.is_empty() {
                        pref.id.clone()
                    } else {
                        pref.name.clone()
                    }
                }) else {
                    return;
                };
                self.set_extra_output_bridge_buffer_mode(extra_output, BufferMode::Auto);
                self.push_log(format!("{name}: Bridge buffer: Auto."), LogTone::Amber);
            }
        }
    }
}

fn output_place(rows: &[OutputDeviceRow], device: usize) -> IssuePlace {
    if device == 0 {
        return IssuePlace::Clock;
    }
    match rows.get(device).map(|row| row.name.as_str()) {
        Some(name) if !name.is_empty() => IssuePlace::Name(name.to_owned()),
        _ => IssuePlace::Clock,
    }
}

fn same_strip(issue: Anchor, anchor: Anchor) -> bool {
    match anchor {
        Anchor::Path(slot) => matches!(issue, Anchor::Path(path) if path == slot),
        Anchor::Output(index) => matches!(issue, Anchor::Output(output) if output == index),
        Anchor::Setup(section) => matches!(issue, Anchor::Setup(have) if have == section),
        other => issue == other,
    }
}

fn dropout_text(count: u64) -> String {
    if count == 1 {
        t!("common.dropout_one").into_owned()
    } else {
        t!("common.dropout_other", count = count).into_owned()
    }
}

fn ago_text(since: Duration) -> String {
    match since.as_secs() {
        0 => t!("issues.ago.now").into_owned(),
        ago => t!("issues.ago.seconds", seconds = ago).into_owned(),
    }
}

mod silence;

#[cfg(test)]
mod tests;

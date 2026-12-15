//! One sheet at a time.  A path in a sheet is its engine slot.  *Setup*
//! opens Setup at a section; Done and Esc return to the console.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use crate::app::chain::{neighbour_stage, ChainSelection, ChainStage};
use crate::app::issues::IssueKey;
use crate::app::{LogTone, RigWerkApp};
use rigwerk_audio::{PitchEngine, PitchMode, PitchSettings};

/// Bottom sheet: one thing at a time (`docs/ui-spec.md` §4.3, §6).  A path
/// is its engine slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sheet {
    Diagnostics,
    /// The double, first in the chain.
    Double {
        path: usize,
    },
    Pitch {
        path: usize,
    },
    /// *Pre EQ*, or *Post EQ* when `post`.
    Eq {
        path: usize,
        post: bool,
    },
    Gate {
        path: usize,
    },
    Compressor {
        path: usize,
    },
    /// The NAM block at `index` of the path's stack; the add view when the
    /// stack has no such block.
    Nam {
        path: usize,
        index: usize,
    },
    Cab {
        path: usize,
    },
    /// The effect at `index` of the path's chain.
    Effect {
        path: usize,
        index: usize,
    },
    Path {
        path: usize,
    },
    /// 0 is the clock output, 1.. the extra outputs in their order.
    Output {
        output: usize,
    },
    /// One loudness trim per path, measured all at once.
    MatchPaths,
    /// Input and output overlaid, the peaks and the sample count.
    Scope,
}

impl Sheet {
    /// The sheet that edits `stage` of path `path`.
    pub(crate) fn for_stage(path: usize, stage: ChainStage) -> Self {
        match stage {
            ChainStage::Double => Self::Double { path },
            ChainStage::Pitch => Self::Pitch { path },
            ChainStage::Comp => Self::Compressor { path },
            ChainStage::PreEq => Self::Eq { path, post: false },
            ChainStage::Gate => Self::Gate { path },
            ChainStage::Nam(index) => Self::Nam { path, index },
            ChainStage::Cab => Self::Cab { path },
            ChainStage::Effect(index) => Self::Effect { path, index },
            ChainStage::PostEq => Self::Eq { path, post: true },
        }
    }

    /// The path and the chain stage this sheet edits, for the stage sheets.
    pub(crate) fn stage(self) -> Option<(usize, ChainStage)> {
        match self {
            Self::Double { path } => Some((path, ChainStage::Double)),
            Self::Pitch { path } => Some((path, ChainStage::Pitch)),
            Self::Eq { path, post: false } => Some((path, ChainStage::PreEq)),
            Self::Eq { path, post: true } => Some((path, ChainStage::PostEq)),
            Self::Gate { path } => Some((path, ChainStage::Gate)),
            Self::Compressor { path } => Some((path, ChainStage::Comp)),
            Self::Nam { path, index } => Some((path, ChainStage::Nam(index))),
            Self::Cab { path } => Some((path, ChainStage::Cab)),
            Self::Effect { path, index } => Some((path, ChainStage::Effect(index))),
            _ => None,
        }
    }

    /// The path slot the sheet belongs to: a stage sheet's or the path
    /// sheet's.
    pub(crate) fn path(self) -> Option<usize> {
        match self {
            Self::Path { path } => Some(path),
            other => other.stage().map(|(path, _)| path),
        }
    }

    /// The sheet a `RIGWERK_SHEET` key names (screenshots and checks), on
    /// path `path`.  `diagnostics` is read at launch, before the paths.
    pub(crate) fn from_key(key: &str, path: usize) -> Option<Self> {
        Some(match key.trim().to_lowercase().as_str() {
            "double" => Self::Double { path },
            "pitch" => Self::Pitch { path },
            "eq" => Self::Eq { path, post: false },
            "gate" => Self::Gate { path },
            "comp" => Self::Compressor { path },
            "nam" | "amp" => Self::Nam { path, index: 0 },
            "cab" => Self::Cab { path },
            "effect" => Self::Effect { path, index: 0 },
            "path" => Self::Path { path },
            "output" => Self::Output { output: 0 },
            "match-paths" => Self::MatchPaths,
            "scope" => Self::Scope,
            "diagnostics" => Self::Diagnostics,
            _ => return None,
        })
    }
}

/// Right-hand drawer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Drawer {
    Issues,
    /// The effect browser (`docs/ui-spec.md` §6.3).
    Browser,
}

/// Which part of Setup a status-bar click asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SetupSection {
    Devices,
    Latency,
    Clock,
}

/// Diagnostics sheet tabs (`docs/ui-spec.md` §6.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum DiagnosticsTab {
    #[default]
    Log,
    Performance,
    Latency,
    Scan,
    Status,
}

/// An inline name in the session menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SessionDraft {
    SaveAs(String),
    Rename(String),
}

/// The destructive click that waits for its second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConfirmAction {
    RemovePath(usize),
    LoadSession(usize),
    DeleteSession(usize),
    AddNamBlock(usize),
    RemoveExtraOutput(usize),
    RemoveNamBlock(usize, usize),
    RemoveEffect(usize, usize),
}

/// Chrome that is not a saved page.
#[derive(Clone, Debug)]
pub(crate) struct Chrome {
    pub(crate) sheet: Option<Sheet>,
    pub(crate) drawer: Option<Drawer>,
    /// 0 means "40 % of the window, at least 300".  A drag stores the height.
    pub(crate) sheet_height: f32,
    pub(crate) diagnostics_tab: DiagnosticsTab,
    pub(crate) session_draft: Option<SessionDraft>,
    /// Ctrl+Shift+S opens the session menu on the next frame.
    pub(crate) open_session_menu: bool,
    /// The click that waits for its second: arm on the first, act on the
    /// second.  Arming one action replaces any other.
    pub(crate) confirm: Option<ConfirmAction>,
    /// The frame the armed click must survive.  The control that armed it
    /// refreshes this while it is pressed, so its own second click reaches
    /// the control.  Any other press clears the confirm.
    pub(crate) confirm_frame: Option<u64>,
    /// When the newest log line arrived, so the status bar can drop it.
    pub(crate) log_at: Option<Instant>,
    /// The error title on the banner, until it clears or is dismissed.
    pub(crate) error_title: Option<String>,
    /// What raised the banner, so a language change can redraw its title.
    pub(crate) error_key: Option<IssueKey>,
    pub(crate) error_dismissed: bool,
    /// How many issues the status bar last drew, for the one pulse.
    pub(crate) issue_seen: usize,
    pub(crate) issue_pulse: Option<Instant>,
    pub(crate) setup_section: Option<SetupSection>,
    /// Filter text for Setup › Input.  Not persisted.
    pub(crate) input_device_filter: String,
    /// Filter text for Setup › Clock output.  Not persisted.
    pub(crate) output_device_filter: String,
    /// A path the console should scroll into view (step 5).
    pub(crate) reveal_path: Option<usize>,
    /// The open stage should be scrolled into view in its chain.
    pub(crate) follow_stage: bool,
    pub(crate) board: bool,
    /// Collapsed board rows, by engine slot.  Window state, so not saved.
    pub(crate) collapsed: BTreeSet<usize>,
}

impl Default for Chrome {
    fn default() -> Self {
        Self {
            sheet: None,
            drawer: None,
            sheet_height: 0.0,
            diagnostics_tab: DiagnosticsTab::Log,
            session_draft: None,
            open_session_menu: false,
            confirm: None,
            confirm_frame: None,
            log_at: None,
            error_title: None,
            error_key: None,
            error_dismissed: false,
            issue_seen: 0,
            issue_pulse: None,
            setup_section: None,
            input_device_filter: String::new(),
            output_device_filter: String::new(),
            reveal_path: None,
            follow_stage: false,
            board: false,
            collapsed: BTreeSet::new(),
        }
    }
}

impl Chrome {
    pub(crate) fn at_launch(sheet_height: f32, console_board: bool) -> Self {
        let page = std::env::var("RIGWERK_PAGE").unwrap_or_default();
        Self::at_launch_for_page(sheet_height, console_board, &page)
    }

    /// Takes the key, so a test does not change the environment its sibling
    /// tests share.
    pub(crate) fn at_launch_for_page(sheet_height: f32, console_board: bool, page: &str) -> Self {
        let mut chrome = Self {
            sheet_height,
            ..Self::default()
        };
        let page = page.trim().to_lowercase();
        let sheet = std::env::var("RIGWERK_SHEET").unwrap_or_default();
        if page == "diagnostics" || sheet.trim().eq_ignore_ascii_case("diagnostics") {
            chrome.sheet = Some(Sheet::Diagnostics);
        }
        chrome.board = console_board || page == "board";
        let drawer = std::env::var("RIGWERK_DRAWER").unwrap_or_default();
        if drawer.trim().eq_ignore_ascii_case("issues") {
            chrome.drawer = Some(Drawer::Issues);
        }
        chrome
    }
}

/// One decimal below 10 ms, none from 10 (`docs/ui-spec.md` §2.2).
pub(crate) fn format_ms(ms: f32) -> String {
    if ms < 10.0 {
        format!("{ms:.1} ms")
    } else {
        format!("{ms:.0} ms")
    }
}

const LOG_LINE_FOR: Duration = Duration::from_secs(5);
const PULSE_FOR: Duration = Duration::from_millis(700);
/// The sheet is at least this tall, unless the console area is shorter.
pub(crate) const SHEET_MIN: f32 = 300.0;
/// Stored ceiling.  The drawn sheet stops at the console area, which is
/// shorter than this on any window we open.
pub(crate) const SHEET_MAX: f32 = 4096.0;

impl RigWerkApp {
    pub(crate) fn open_diagnostics(&mut self) {
        self.set_page(crate::app::Page::Console);
        self.open_sheet(Sheet::Diagnostics);
    }

    pub(crate) fn open_issues(&mut self) {
        self.set_page(crate::app::Page::Console);
        self.close_overlays();
        self.chrome.drawer = Some(Drawer::Issues);
    }

    /// Closes every overlay that can sit over the console.  Each opener
    /// starts from this so the three never stack.
    pub(crate) fn close_overlays(&mut self) {
        self.chrome.sheet = None;
        self.close_drawer();
        self.show_about = false;
    }

    /// Switches screens.  Switching within the console keeps the sheet, the
    /// drawer and About; every other switch closes them, and leaving Setup
    /// forgets its section and filters.
    pub(crate) fn set_page(&mut self, page: crate::app::Page) {
        if self.page == crate::app::Page::Setup && page != crate::app::Page::Setup {
            self.forget_setup();
        }
        if self.page != crate::app::Page::Console || page != crate::app::Page::Console {
            self.chrome.sheet = None;
            self.chrome.drawer = None;
            self.show_about = false;
        }
        self.page = page;
    }

    /// Clears the section and filters Setup leaves behind.
    fn forget_setup(&mut self) {
        self.chrome.setup_section = None;
        self.chrome.input_device_filter.clear();
        self.chrome.output_device_filter.clear();
    }

    /// Setup, scrolled to `section`.  Done returns to the console.
    pub(crate) fn open_setup(&mut self, section: SetupSection) {
        self.chrome.setup_section = Some(section);
        self.set_page(crate::app::Page::Setup);
    }

    /// Leaves Setup for the home page.
    pub(crate) fn close_setup(&mut self) {
        if self.page == crate::app::Page::Setup {
            self.set_page(crate::app::Page::Console);
        } else {
            self.forget_setup();
        }
    }

    /// Closes the drawer.  That is also how the effect browser closes: the
    /// drawer is its only open state.
    pub(crate) fn close_drawer(&mut self) {
        self.chrome.drawer = None;
    }

    pub(crate) fn close_sheet(&mut self) {
        self.chrome.sheet = None;
    }

    /// Opens About in place of the sheet or drawer that may be open.
    pub(crate) fn open_about(&mut self) {
        self.close_overlays();
        self.show_about = true;
    }

    /// Opens `sheet` in place of the one that is open, and closes a drawer or
    /// About.  A stage or path sheet selects its path and marks its stage, so
    /// the Mixer and the console show the same selection.  A path that is gone
    /// opens nothing.
    pub(crate) fn open_sheet(&mut self, sheet: Sheet) {
        if let Some(path) = sheet.path() {
            if !self.select_path(path) {
                return;
            }
        }
        if let Some((_, stage)) = sheet.stage() {
            self.select_chain(ChainSelection::from_stage(stage));
        }
        if matches!(sheet, Sheet::Nam { .. }) {
            self.nam_rescan = true;
        }
        if matches!(sheet, Sheet::Cab { .. }) {
            self.cab_rescan = true;
        }
        if let Some(path) = sheet.path() {
            self.chrome.reveal_path = Some(path);
        }
        self.chrome.follow_stage = true;
        self.close_overlays();
        self.chrome.sheet = Some(sheet);
    }

    /// The stage sheet ‹ (`forward` false) or › opens: the stage before or
    /// after this one in the path's chain, in signal order.  `None` at the
    /// ends, and for a sheet that is not a stage's.
    pub(crate) fn sheet_neighbour(&self, forward: bool) -> Option<Sheet> {
        let (slot, stage) = self.chrome.sheet?.stage()?;
        let path = self.paths.get(slot)?.as_ref()?;
        let effects = self.engine.plugin_views(slot).len();
        neighbour_stage(
            stage,
            effects,
            &path.mix,
            &path.nam_stack(),
            &path.shown,
            forward,
        )
        .map(|next| Sheet::for_stage(slot, next))
    }

    /// Moves the open stage sheet one stage along its chain.  `false` when
    /// there is no stage that way.
    pub(crate) fn step_sheet(&mut self, forward: bool) -> bool {
        match self.sheet_neighbour(forward) {
            Some(next) => {
                self.open_sheet(next);
                true
            }
            None => false,
        }
    }

    /// Closes a sheet whose subject has gone: a removed path, an effect
    /// index past the chain, an extra output that was removed, a stage the
    /// path no longer shows, the double or pitch stage of a path that
    /// became a return.  The host calls this before it draws.
    pub(crate) fn tidy_sheet(&mut self) {
        let Some(sheet) = self.chrome.sheet else {
            return;
        };
        let gone = match sheet {
            Sheet::Diagnostics | Sheet::Scope | Sheet::MatchPaths => false,
            Sheet::Output { output } => output > self.extra_outputs.len(),
            Sheet::Effect { path, index } => {
                self.paths.get(path).is_none_or(Option::is_none)
                    || index >= self.engine.plugin_views(path).len()
            }
            other => match other.stage() {
                Some((path, stage)) => {
                    self.paths
                        .get(path)
                        .and_then(Option::as_ref)
                        .is_none_or(|path| {
                            !path.shown.shows(stage)
                                || (matches!(stage, ChainStage::Double | ChainStage::Pitch)
                                    && path.mix.is_return())
                        })
                }
                None => other
                    .path()
                    .is_none_or(|path| self.paths.get(path).is_none_or(Option::is_none)),
            },
        };
        if gone {
            self.chrome.sheet = None;
        }
    }

    /// `RIGWERK_SHEET` for a screenshot, after the setup: the selected
    /// path's stage, its first effect (a stand-in when the chain is empty),
    /// the clock output or the scope.
    pub(crate) fn open_sheet_for_screenshot(&mut self) {
        let Ok(key) = std::env::var("RIGWERK_SHEET") else {
            return;
        };
        let Some(sheet) = Sheet::from_key(&key, self.selected_path) else {
            return;
        };
        if let Sheet::Effect { path, .. } = sheet {
            self.add_screenshot_effect(path);
        }
        if let Sheet::Double { path } = sheet {
            self.turn_double_on_for_screenshot(path);
        }
        self.open_sheet(sheet);
    }

    /// Whether `action` is the click that waits for its second.
    pub(crate) fn confirm_armed(&self, action: ConfirmAction) -> bool {
        self.chrome.confirm == Some(action)
    }

    /// Arms `action` for the next click.  Arming one action replaces another.
    pub(crate) fn arm_confirm(&mut self, action: ConfirmAction) {
        self.chrome.confirm = Some(action);
        self.chrome.confirm_frame = None;
    }

    /// Takes the armed confirm when it is `action`.  A second click acts on
    /// `true`; a first click arms and gets `false` from the caller.
    pub(crate) fn take_confirm(&mut self, action: ConfirmAction) -> bool {
        if !self.confirm_armed(action) {
            return false;
        }
        self.chrome.confirm = None;
        self.chrome.confirm_frame = None;
        true
    }

    /// Clears any armed confirm.  `true` when one was armed.
    pub(crate) fn cancel_confirm(&mut self) -> bool {
        let armed = self.chrome.confirm.take().is_some();
        self.chrome.confirm_frame = None;
        armed
    }

    /// Keeps the armed confirm through its own control's press, so the
    /// release can take it.  Any other press cancels at the frame's end.
    pub(crate) fn hold_confirm(&mut self) {
        if self.chrome.confirm.is_some() {
            self.chrome.confirm_frame = None;
        }
    }

    /// Esc closes the innermost overlay, then leaves the tuner.  The drawer
    /// is a `Foreground` area over the `Middle` windows, so it closes first;
    /// then the one `Middle` window that can be up, About or the sheet, since
    /// opening either closes the other.  The modal calibration window is not
    /// here: it consumes its own Escape (`ui/calibration.rs`), before this
    /// runs.
    pub(crate) fn close_innermost(&mut self) -> bool {
        if self.chrome.drawer.is_some() {
            self.close_drawer();
            return true;
        }
        if self.show_about {
            self.show_about = false;
            return true;
        }
        if self.chrome.sheet.is_some() {
            self.chrome.sheet = None;
            return true;
        }
        if self.page == crate::app::Page::Tuner {
            self.set_page(crate::app::Page::Console);
            return true;
        }
        false
    }

    pub(crate) fn note_log_arrived(&mut self) {
        self.chrome.log_at = Some(Instant::now());
    }

    /// The newest log line, for five seconds after it arrives.
    pub(crate) fn recent_log_line(&self, now: Instant) -> Option<&str> {
        let at = self.chrome.log_at?;
        if now.saturating_duration_since(at) > LOG_LINE_FOR {
            return None;
        }
        self.log.last().map(|entry| entry.text.as_str())
    }

    pub(crate) fn note_issue_count(&mut self, count: usize, now: Instant) {
        if count > self.chrome.issue_seen {
            self.chrome.issue_pulse = Some(now);
        }
        self.chrome.issue_seen = count;
    }

    pub(crate) fn issue_count_pulsing(&self, now: Instant) -> bool {
        self.chrome
            .issue_pulse
            .is_some_and(|at| now.saturating_duration_since(at) < PULSE_FOR)
    }

    pub(crate) fn dismiss_error_banner(&mut self) {
        self.chrome.error_dismissed = true;
    }

    /// The height to draw.  A saved height wins; otherwise 40 % of
    /// `available`, the console area between the title bar and the status
    /// bar.  Never below [`SHEET_MIN`] unless that area is shorter, and
    /// never taller than the area, so a drag can take the space above the
    /// sheet.
    pub(crate) fn sheet_draw_height(&self, available: f32) -> f32 {
        let height = if self.chrome.sheet_height > 0.0 {
            self.chrome.sheet_height
        } else {
            available * 0.4
        };
        let low = available.min(SHEET_MIN);
        let high = available.clamp(low, SHEET_MAX);
        height.clamp(low, high)
    }

    pub(crate) fn path_collapsed(&self, slot: usize) -> bool {
        self.chrome.collapsed.contains(&slot)
    }

    pub(crate) fn set_path_collapsed(&mut self, slot: usize, collapsed: bool) {
        if collapsed {
            self.chrome.collapsed.insert(slot);
        } else {
            self.chrome.collapsed.remove(&slot);
        }
    }

    pub(crate) fn expand_all_paths(&mut self) {
        self.chrome.collapsed.clear();
    }

    /// A removed path must not leave its slot behind: the next path to take
    /// that slot would start collapsed.
    pub(crate) fn collapse_all_paths(&mut self) {
        self.chrome.collapsed = self
            .paths
            .iter()
            .enumerate()
            .filter_map(|(slot, path)| path.is_some().then_some(slot))
            .collect();
    }

    /// Clamps `pitch`, notes a reset or a switch in the log, and sends it
    /// to the selected path and the engine.  The sheet and its header
    /// commit here.
    pub(crate) fn apply_pitch(
        &mut self,
        current: PitchSettings,
        pitch: PitchSettings,
        reset: bool,
    ) {
        let pitch = pitch.sanitized();
        if pitch == current {
            return;
        }
        if reset {
            self.push_log("Pitch reset to defaults.", LogTone::Amber);
        } else if pitch.enabled != current.enabled {
            self.push_log(
                if pitch.enabled {
                    "Pitch on."
                } else {
                    "Pitch off."
                },
                LogTone::Amber,
            );
        } else if pitch.engine != current.engine {
            self.push_log(
                format!("Pitch engine: {}.", pitch_engine_name(pitch.engine)),
                LogTone::Amber,
            );
        } else if pitch.mode != current.mode {
            self.push_log(
                format!("Pitch mode: {}.", pitch_mode_name(pitch.mode)),
                LogTone::Amber,
            );
        }
        self.set_path_pitch(pitch);
        self.push_paths_to_engine();
    }
}

fn pitch_engine_name(engine: PitchEngine) -> &'static str {
    match engine {
        PitchEngine::Tight => "Tight",
        PitchEngine::Spectral => "Spectral",
    }
}

fn pitch_mode_name(mode: PitchMode) -> &'static str {
    match mode {
        PitchMode::Ultrafast => "Ultrafast",
        PitchMode::Balanced => "Balanced",
        PitchMode::Sustain => "Sustain",
    }
}

#[cfg(test)]
mod tests;

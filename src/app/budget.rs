//! The estimate sums the reported and setting parts.  It is not a
//! loopback, and it is never subtracted from the measurement: they cover
//! different legs.  A different input, output, rate, buffer or output
//! mode marks the stored measurement stale.

use std::borrow::Cow;

use crate::app::bridge::LatencyParts;
use crate::app::latency::{MeasuredLatency, StaleReason};
use crate::app::screen::format_ms;
use crate::app::settings::rate_label;
use crate::app::RigWerkApp;

/// One sentence, shared by the Diagnostics card, the panel and the copied text.
pub(crate) const LEGS_NOTE: &str = "The measured loopback runs from the output callback through the converters, the cable or microphone and back to the input callback. The estimated path adds the input buffer, bridge buffer, selected chain, output buffer and any graph delay after RigWerk's node, and leaves out the converters and alignment trims. They cover different legs, so the measurement is not an error on the estimate.";

/// What the derived estimate adds, shared by the Diagnostics card and the
/// copied text.
pub(crate) const ESTIMATE_GAP_NOTE: &str = "Input buffer, bridge buffer, plugin chain, output buffer and after-node delay, at the rates they run at; alignment trims are not included.";

/// The diagnostics card's and the measure window's copy of
/// [`ESTIMATE_GAP_NOTE`].
pub(crate) fn estimate_gap_note_text() -> Cow<'static, str> {
    t!("app.budget.estimate_gap_note")
}

/// The measure window's copy of [`LEGS_NOTE`].
pub(crate) fn legs_note_text() -> Cow<'static, str> {
    t!("app.budget.legs_note")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LatencySource {
    Measured,
    Reported,
    /// RigWerk's own buffer choice, not a hardware reading.
    Setting,
    /// Asked for while the bridge is stopped, or before the driver or
    /// graph has reported the buffer it opened.
    Planned,
    Derived,
}

impl LatencySource {
    pub(crate) fn label(self) -> Cow<'static, str> {
        match self {
            Self::Measured => t!("common.measured"),
            Self::Reported => t!("app.budget.source_reported"),
            Self::Setting => t!("app.budget.source_setting"),
            Self::Planned => t!("app.budget.source_planned"),
            Self::Derived => t!("common.estimated"),
        }
    }

    /// The report's word, in English.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Reported => "reported",
            Self::Setting => "setting",
            Self::Planned => "planned",
            Self::Derived => "estimated",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BudgetLabel {
    InputBuffer,
    BridgeBuffer,
    PluginChain,
    OutputBuffer,
    AfterPlaybackNode,
}

impl BudgetLabel {
    pub(crate) fn text(self) -> Cow<'static, str> {
        match self {
            Self::InputBuffer => t!("app.budget.label_input"),
            Self::BridgeBuffer => t!("common.bridge_buffer"),
            Self::PluginChain => t!("app.budget.label_chain"),
            Self::OutputBuffer => t!("app.budget.label_output"),
            Self::AfterPlaybackNode => t!("app.budget.label_after"),
        }
    }

    /// The report's name, in English.
    fn word(self) -> &'static str {
        match self {
            Self::InputBuffer => "Input buffer",
            Self::BridgeBuffer => "Bridge buffer",
            Self::PluginChain => "Plugin chain",
            Self::OutputBuffer => "Output buffer",
            Self::AfterPlaybackNode => "After playback node",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum BudgetDetail {
    Frames {
        frames: u32,
        rate: u32,
        planned: bool,
    },
    ChainSamples {
        name: String,
        samples: u32,
        rate: u32,
    },
    ChainQuiet {
        name: String,
    },
    NoChain,
    GraphDelay {
        ms: f32,
    },
    GraphUnknown,
    DirectBridge,
    FillTarget {
        frames: u32,
        rate: u32,
        planned: bool,
    },
}

impl BudgetDetail {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Frames {
                frames,
                rate,
                planned,
            } => format!(
                "{}{}",
                t!(
                    "app.budget.frames_at",
                    frames = frames,
                    rate = rate_label(*rate)
                ),
                planned_text(*planned)
            ),
            Self::ChainSamples {
                name,
                samples,
                rate,
            } => t!(
                "app.budget.chain_samples",
                name = name,
                samples = samples,
                rate = rate_label(*rate)
            )
            .into_owned(),
            Self::ChainQuiet { name } => t!("app.budget.chain_quiet", name = name).into_owned(),
            Self::NoChain => t!("app.budget.no_chain").into_owned(),
            Self::GraphDelay { ms } => {
                t!("app.budget.graph_delay", ms = format_ms(*ms)).into_owned()
            }
            Self::GraphUnknown => t!("app.budget.graph_unknown").into_owned(),
            Self::DirectBridge => t!("app.budget.direct_bridge").into_owned(),
            Self::FillTarget {
                frames,
                rate,
                planned,
            } => t!(
                "app.budget.fill_target",
                frames = frames,
                rate = rate_label(*rate),
                planned = planned_text(*planned)
            )
            .into_owned(),
        }
    }

    /// The report's text, in English.
    pub(crate) fn word(&self) -> String {
        match self {
            Self::Frames {
                frames,
                rate,
                planned,
            } => format!(
                "{frames} frames at {}{}",
                rate_label(*rate),
                planned_suffix(*planned)
            ),
            Self::ChainSamples {
                name,
                samples,
                rate,
            } => format!("{name}: {samples} samples at {}", rate_label(*rate)),
            Self::ChainQuiet { name } => format!("{name}: no effect reports latency"),
            Self::NoChain => "no selected path".to_owned(),
            Self::GraphDelay { ms } => format!(
                "{} reported by the graph (filters and the device after RigWerk's node)",
                format_ms(*ms)
            ),
            Self::GraphUnknown => {
                "unknown on this output (PipeWire reports it; other backends do not)".to_owned()
            }
            Self::DirectBridge => {
                "none: the duplex node runs both sides in one graph cycle".to_owned()
            }
            Self::FillTarget {
                frames,
                rate,
                planned,
            } => format!(
                "{frames} frames at {} · RigWerk's own fill target, not a hardware reading{}",
                rate_label(*rate),
                planned_suffix(*planned)
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BudgetPart {
    pub(crate) label: BudgetLabel,
    pub(crate) detail: BudgetDetail,
    pub(crate) ms: Option<f32>,
    pub(crate) source: LatencySource,
}

impl BudgetPart {
    pub(crate) fn value_text(&self) -> String {
        match self.ms {
            Some(ms) => format_ms(ms),
            None => t!("common.unknown").into_owned(),
        }
    }

    /// The report's value, in English.
    fn value_word(&self) -> String {
        match self.ms {
            Some(ms) => format_ms(ms),
            None => "unknown".to_owned(),
        }
    }
}

/// The parts left out because they have no number.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct EstimateGap {
    labels: Vec<BudgetLabel>,
}

impl EstimateGap {
    pub(crate) fn text(&self) -> String {
        let list: Vec<String> = self
            .labels
            .iter()
            .map(|label| label.text().into_owned())
            .collect();
        t!("app.budget.gap", list = list.join(", ")).into_owned()
    }

    /// The report's line, in English.
    fn word(&self) -> String {
        let list: Vec<&str> = self.labels.iter().map(|label| label.word()).collect();
        format!("{} unknown, left out of the sum", list.join(", "))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LatencyBudget {
    pub(crate) parts: Vec<BudgetPart>,
    /// Not a loopback.  Parts without a number are named in
    /// [`Self::estimate_gap`] and left out.
    pub(crate) estimate_ms: f32,
    /// Set when a part has no number.
    pub(crate) estimate_gap: Option<EstimateGap>,
    pub(crate) measured: Option<MeasuredLatency>,
    pub(crate) stale: Option<StaleReason>,
}

impl LatencyBudget {
    /// "Estimate" and "measured" are not interchangeable here.
    pub(crate) fn text_lines(&self) -> Vec<String> {
        let mut lines = vec!["Latency:".to_owned()];
        for part in &self.parts {
            lines.push(format!(
                "- {}: {} ({}) — {}",
                part.label.word(),
                part.value_word(),
                part.source.word(),
                part.detail.word()
            ));
        }
        lines.push(format!(
            "= Estimated latency: {} ({}).  {}",
            format_ms(self.estimate_ms),
            LatencySource::Derived.word(),
            self.estimate_gap
                .as_ref()
                .map_or_else(|| ESTIMATE_GAP_NOTE.to_owned(), EstimateGap::word)
        ));
        match &self.measured {
            Some(measured) => lines.push(format!(
                "- Measured loopback: {} ({})",
                measured.summary_word(self.stale.as_ref()),
                LatencySource::Measured.word()
            )),
            None => lines
                .push("- Measured loopback: not measured yet (open Measure loopback)".to_owned()),
        }
        lines.push(format!("  {LEGS_NOTE}"));
        lines
    }
}

impl RigWerkApp {
    pub(crate) fn latency_budget(&self) -> LatencyBudget {
        let parts_of_bridge = self.latency_parts();
        let mut parts = Vec::new();
        parts.push(input_block_part(&parts_of_bridge));
        parts.push(bridge_buffer_part(&parts_of_bridge));
        let chain = self.path_infos().into_iter().find(|info| info.selected);
        parts.push(BudgetPart {
            label: BudgetLabel::PluginChain,
            detail: match &chain {
                Some(info) if info.latency_samples > 0 => BudgetDetail::ChainSamples {
                    name: info.name.clone(),
                    samples: info.latency_samples,
                    rate: self.engine.plugin_rate().max(1),
                },
                Some(info) => BudgetDetail::ChainQuiet {
                    name: info.name.clone(),
                },
                None => BudgetDetail::NoChain,
            },
            ms: chain.as_ref().map(|info| info.latency_ms),
            source: LatencySource::Reported,
        });
        parts.push(BudgetPart {
            label: BudgetLabel::OutputBuffer,
            // Same rule as the input buffer: the size and the rate it is
            // counted at are both in the label, so both must be readings.
            detail: BudgetDetail::Frames {
                frames: parts_of_bridge.output_step,
                rate: parts_of_bridge.output_rate,
                planned: !parts_of_bridge.output_read(),
            },
            ms: Some(frames_ms(
                parts_of_bridge.output_step,
                parts_of_bridge.output_rate,
            )),
            source: if parts_of_bridge.output_read() {
                LatencySource::Reported
            } else {
                LatencySource::Planned
            },
        });
        parts.push(BudgetPart {
            label: BudgetLabel::AfterPlaybackNode,
            detail: match (parts_of_bridge.running, self.snapshot.path_delay_ms) {
                (true, Some(ms)) => BudgetDetail::GraphDelay { ms },
                _ => BudgetDetail::GraphUnknown,
            },
            ms: self
                .snapshot
                .path_delay_ms
                .filter(|_| parts_of_bridge.running),
            source: LatencySource::Reported,
        });
        let estimate_ms: f32 = parts.iter().filter_map(|part| part.ms).sum();
        let missing: Vec<BudgetLabel> = parts
            .iter()
            .filter(|part| part.ms.is_none())
            .map(|part| part.label)
            .collect();
        let estimate_gap = (!missing.is_empty()).then_some(EstimateGap { labels: missing });
        let stale = self
            .measured_latency
            .as_ref()
            .and_then(|measured| measured.stale_reason(&self.latency_conditions()));
        LatencyBudget {
            parts,
            estimate_ms,
            estimate_gap,
            measured: self.measured_latency.clone(),
            stale,
        }
    }

    /// The slowest audible path on the clock output, plus alignment.
    /// [`Self::latency_budget`] stays the selected path.
    pub(crate) fn heard_estimate(&self) -> HeardEstimate {
        let parts_of_bridge = self.latency_parts();
        let input = frames_ms(parts_of_bridge.input_block, parts_of_bridge.input_rate);
        let bridge = frames_ms(parts_of_bridge.bridge_buffer, parts_of_bridge.input_rate);
        let output = frames_ms(parts_of_bridge.output_step, parts_of_bridge.output_rate);
        let after = self
            .snapshot
            .path_delay_ms
            .filter(|_| parts_of_bridge.running);
        let alignment = self.device_alignment(0);
        let mut chosen: Option<(String, f32, f32)> = None;
        for info in self.path_infos() {
            if !info.audible || !self.path_reaches_device(info.slot, 0) {
                continue;
            }
            let chain = info.latency_ms;
            let arrival = alignment
                .as_ref()
                .and_then(|alignment| alignment.arrival_ms[info.slot])
                .unwrap_or(chain);
            // The same arrival means alignment has already held the faster
            // path.  The bar then shows the path whose own chain is longer.
            let take = match &chosen {
                None => true,
                Some((_, have_chain, have_arrival)) => {
                    arrival > *have_arrival
                        || ((arrival - *have_arrival).abs() <= 0.05 && chain > *have_chain)
                }
            };
            if take {
                chosen = Some((info.name, chain, arrival));
            }
        }
        let (path, chain, align) = match chosen {
            Some((name, chain, arrival)) => (Some(name), Some(chain), Some(arrival - chain)),
            None => (None, Some(0.0), Some(0.0)),
        };
        let parts = vec![
            HeardPart {
                kind: HeardPartKind::In,
                ms: Some(input),
            },
            HeardPart {
                kind: HeardPartKind::BridgeBuffer,
                ms: Some(bridge),
            },
            HeardPart {
                kind: HeardPartKind::Chain,
                ms: chain,
            },
            HeardPart {
                kind: HeardPartKind::Out,
                ms: Some(output),
            },
            HeardPart {
                kind: HeardPartKind::AfterRigWerk,
                ms: after,
            },
            HeardPart {
                kind: HeardPartKind::Alignment,
                ms: align,
            },
        ];
        let total_ms = parts.iter().filter_map(|part| part.ms).sum();
        HeardEstimate {
            parts,
            total_ms,
            path,
        }
    }

    pub(crate) fn heard_summary(&self) -> String {
        let mut lines = Vec::new();
        for info in self.path_infos() {
            if !self.path_reaches_device(info.slot, 0) {
                continue;
            }
            let state = if info.audible {
                Cow::Borrowed("")
            } else {
                t!("common.silent")
            };
            lines.push(format!(
                "{}: {}{state}",
                info.name,
                format_ms(info.latency_ms)
            ));
        }
        if lines.is_empty() {
            lines.push(t!("app.budget.no_clock_path").into_owned());
        }
        if let Some(measured) = &self.measured_latency {
            lines.push(
                t!(
                    "app.budget.measured",
                    latency = format_ms(measured.latency_ms)
                )
                .into_owned(),
            );
        }
        lines.join("\n")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HeardPartKind {
    In,
    BridgeBuffer,
    Chain,
    Out,
    AfterRigWerk,
    Alignment,
}

impl HeardPartKind {
    pub(crate) fn label(self) -> Cow<'static, str> {
        match self {
            Self::In => t!("app.budget.heard_in"),
            Self::BridgeBuffer => t!("common.bridge_buffer"),
            Self::Chain => t!("app.budget.heard_chain"),
            Self::Out => t!("app.budget.heard_out"),
            Self::AfterRigWerk => t!("app.budget.heard_after"),
            Self::Alignment => t!("app.budget.heard_alignment"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeardPart {
    pub(crate) kind: HeardPartKind,
    pub(crate) ms: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeardEstimate {
    pub(crate) parts: Vec<HeardPart>,
    pub(crate) total_ms: f32,
    /// `None` when no audible path is routed to the clock output.
    pub(crate) path: Option<String>,
}

fn planned_suffix(planned: bool) -> &'static str {
    if planned {
        " (planned)"
    } else {
        ""
    }
}

fn planned_text(planned: bool) -> Cow<'static, str> {
    if planned {
        t!("app.budget.planned_suffix")
    } else {
        Cow::Borrowed("")
    }
}

fn input_block_part(parts: &LatencyParts) -> BudgetPart {
    // The label names the buffer and the rate it is counted at in one phrase,
    // so it is `reported` only when both are readings (`input_read`): a
    // measured buffer over a rate the native path only asked for would
    // otherwise carry an unread rate as if the driver had read it.
    BudgetPart {
        label: BudgetLabel::InputBuffer,
        detail: BudgetDetail::Frames {
            frames: parts.input_block,
            rate: parts.input_rate,
            planned: !parts.input_read(),
        },
        ms: Some(frames_ms(parts.input_block, parts.input_rate)),
        source: if parts.input_read() {
            LatencySource::Reported
        } else {
            LatencySource::Planned
        },
    }
}

fn bridge_buffer_part(parts: &LatencyParts) -> BudgetPart {
    BudgetPart {
        label: BudgetLabel::BridgeBuffer,
        detail: if parts.direct {
            BudgetDetail::DirectBridge
        } else {
            BudgetDetail::FillTarget {
                frames: parts.bridge_buffer,
                rate: parts.input_rate,
                planned: !parts.running,
            }
        },
        ms: Some(frames_ms(parts.bridge_buffer, parts.input_rate)),
        source: LatencySource::Setting,
    }
}

fn frames_ms(frames: u32, rate: u32) -> f32 {
    frames as f32 / rate.max(1) as f32 * 1000.0
}

#[cfg(test)]
mod tests;

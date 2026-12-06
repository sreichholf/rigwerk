//! The estimate sums the reported and setting parts.  It is not a
//! loopback, and it is never subtracted from the measurement: they cover
//! different legs.  A different input, output, rate, buffer or output
//! mode marks the stored measurement stale.

use crate::app::bridge::LatencyParts;
use crate::app::latency::MeasuredLatency;
use crate::app::screen::format_ms;
use crate::app::settings::rate_label;
use crate::app::RigWerkApp;

/// One sentence, shared by the Diagnostics card, the panel and the copied text.
pub(crate) const LEGS_NOTE: &str = "The measured loopback runs from the output callback through the converters, the cable or microphone and back to the input callback. The estimated path adds the input buffer, bridge buffer, selected chain, output buffer and any graph delay after RigWerk's node, and leaves out the converters and alignment trims. They cover different legs, so the measurement is not an error on the estimate.";

/// What the derived estimate adds, shared by the Diagnostics card and the
/// copied text.
pub(crate) const ESTIMATE_GAP_NOTE: &str = "Input buffer, bridge buffer, plugin chain, output buffer and after-node delay, at the rates they run at; alignment trims are not included.";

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
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Measured => "measured",
            Self::Reported => "reported",
            Self::Setting => "setting",
            Self::Planned => "planned",
            Self::Derived => "estimated",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BudgetPart {
    pub(crate) label: &'static str,
    pub(crate) detail: String,
    pub(crate) ms: Option<f32>,
    pub(crate) source: LatencySource,
}

impl BudgetPart {
    pub(crate) fn value_text(&self) -> String {
        match self.ms {
            Some(ms) => format_ms(ms),
            None => "unknown".to_owned(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LatencyBudget {
    pub(crate) parts: Vec<BudgetPart>,
    /// Not a loopback.  Parts without a number are named in
    /// [`Self::estimate_gap`] and left out.
    pub(crate) estimate_ms: f32,
    /// Set when a part has no number.
    pub(crate) estimate_gap: Option<String>,
    pub(crate) measured: Option<MeasuredLatency>,
    pub(crate) stale: Option<String>,
}

impl LatencyBudget {
    /// "Estimate" and "measured" are not interchangeable here.
    pub(crate) fn text_lines(&self) -> Vec<String> {
        let mut lines = vec!["Latency:".to_owned()];
        for part in &self.parts {
            lines.push(format!(
                "- {}: {} ({}) — {}",
                part.label,
                part.value_text(),
                part.source.label(),
                part.detail
            ));
        }
        lines.push(format!(
            "= Estimated latency: {} ({}).  {}",
            format_ms(self.estimate_ms),
            LatencySource::Derived.label(),
            self.estimate_gap.as_deref().unwrap_or(ESTIMATE_GAP_NOTE)
        ));
        match &self.measured {
            Some(measured) => lines.push(format!(
                "- Measured loopback: {} ({})",
                measured.summary(self.stale.as_deref()),
                LatencySource::Measured.label()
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
            label: "Plugin chain",
            detail: match &chain {
                Some(info) if info.latency_samples > 0 => format!(
                    "{}: {} samples at {}",
                    info.name,
                    info.latency_samples,
                    rate_label(self.engine.plugin_rate().max(1))
                ),
                Some(info) => format!("{}: no effect reports latency", info.name),
                None => "no selected path".to_owned(),
            },
            ms: chain.as_ref().map(|info| info.latency_ms),
            source: LatencySource::Reported,
        });
        parts.push(BudgetPart {
            label: "Output buffer",
            // Same rule as the input buffer: the size and the rate it is
            // counted at are both in the label, so both must be readings.
            detail: format!(
                "{} frames at {}{}",
                parts_of_bridge.output_step,
                rate_label(parts_of_bridge.output_rate),
                planned_suffix(parts_of_bridge.output_read())
            ),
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
            label: "After playback node",
            detail: match (parts_of_bridge.running, self.snapshot.path_delay_ms) {
                (true, Some(ms)) => format!(
                    "{} reported by the graph (filters and the device after RigWerk's node)",
                    format_ms(ms)
                ),
                _ => {
                    "unknown on this output (PipeWire reports it; other backends do not)".to_owned()
                }
            },
            ms: self
                .snapshot
                .path_delay_ms
                .filter(|_| parts_of_bridge.running),
            source: LatencySource::Reported,
        });
        let estimate_ms: f32 = parts.iter().filter_map(|part| part.ms).sum();
        let missing: Vec<&str> = parts
            .iter()
            .filter(|part| part.ms.is_none())
            .map(|part| part.label)
            .collect();
        let estimate_gap = (!missing.is_empty())
            .then(|| format!("{} unknown, left out of the sum", missing.join(", ")));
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
                label: "In",
                ms: Some(input),
            },
            HeardPart {
                label: "Bridge buffer",
                ms: Some(bridge),
            },
            HeardPart {
                label: "Chain",
                ms: chain,
            },
            HeardPart {
                label: "Out",
                ms: Some(output),
            },
            HeardPart {
                label: "After RigWerk",
                ms: after,
            },
            HeardPart {
                label: "Alignment",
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
            let state = if info.audible { "" } else { " · silent" };
            lines.push(format!(
                "{}: {}{state}",
                info.name,
                format_ms(info.latency_ms)
            ));
        }
        if lines.is_empty() {
            lines.push("No path plays on the clock output.".to_owned());
        }
        if let Some(measured) = &self.measured_latency {
            lines.push(format!("Measured {}", format_ms(measured.latency_ms)));
        }
        lines.join("\n")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeardPart {
    pub(crate) label: &'static str,
    pub(crate) ms: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeardEstimate {
    pub(crate) parts: Vec<HeardPart>,
    pub(crate) total_ms: f32,
    /// `None` when no audible path is routed to the clock output.
    pub(crate) path: Option<String>,
}

fn planned_suffix(reported: bool) -> &'static str {
    if reported {
        ""
    } else {
        " (planned)"
    }
}

fn input_block_part(parts: &LatencyParts) -> BudgetPart {
    // The label names the buffer and the rate it is counted at in one phrase,
    // so it is `reported` only when both are readings (`input_read`): a
    // measured buffer over a rate the native path only asked for would
    // otherwise carry an unread rate as if the driver had read it.
    BudgetPart {
        label: "Input buffer",
        detail: format!(
            "{} frames at {}{}",
            parts.input_block,
            rate_label(parts.input_rate),
            planned_suffix(parts.input_read())
        ),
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
        label: "Bridge buffer",
        detail: if parts.direct {
            "none: the duplex node runs both sides in one graph cycle".to_owned()
        } else {
            format!(
                "{} frames at {} · RigWerk's own fill target, not a hardware reading{}",
                parts.bridge_buffer,
                rate_label(parts.input_rate),
                planned_suffix(parts.running)
            )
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

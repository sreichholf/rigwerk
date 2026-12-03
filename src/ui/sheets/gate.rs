//! The gate sheet.  *Reset* keeps on/off.  Moving the gate also moves its
//! chain row.

use eframe::egui;

use crate::app::RigWerkApp;
use crate::ui::theme::palette;
use crate::ui::widgets::{
    quiet_heading, reduction_meter, segmented, stage_body, stage_header, stage_position,
    PositionOption, StageControl, StageUnit,
};
use rigwerk_audio::{
    GateKey, GateSettings, StagePlacement, GATE_MAX_ATTACK_MS, GATE_MAX_HOLD_MS,
    GATE_MAX_HYSTERESIS_DB, GATE_MAX_RANGE_DB, GATE_MAX_RELEASE_MS, GATE_MAX_THRESHOLD_DB,
    GATE_MIN_ATTACK_MS, GATE_MIN_HOLD_MS, GATE_MIN_HYSTERESIS_DB, GATE_MIN_RANGE_DB,
    GATE_MIN_RELEASE_MS, GATE_MIN_THRESHOLD_DB,
};

pub(crate) const RESET_HINT: &str =
    "Restore threshold, range, timing, slot and key to the defaults. On/off is kept.";

pub(crate) const SUMMARY: &str =
    "Causal · no added latency · first transient can leak before it opens";

/// Threshold, range, hysteresis, attack, release and hold, in that order.
pub(crate) const GATE_CONTROLS: [StageControl<GateSettings>; 6] = [
    StageControl {
        name: "Threshold",
        hint: "Open threshold. Signal above this opens a closed gate.",
        min: GATE_MIN_THRESHOLD_DB,
        max: GATE_MAX_THRESHOLD_DB,
        step: 0.5,
        unit: StageUnit::Db,
        logarithmic: false,
        field: |gate| &mut gate.threshold_db,
    },
    StageControl {
        name: "Range",
        hint: "Gain when fully closed. 0 dB is pass-through; −80 dB is near mute.",
        min: GATE_MIN_RANGE_DB,
        max: GATE_MAX_RANGE_DB,
        step: 1.0,
        unit: StageUnit::Db,
        logarithmic: false,
        field: |gate| &mut gate.range_db,
    },
    StageControl {
        name: "Hysteresis",
        hint: "Close threshold sits this far below the open threshold. Stops chatter.",
        min: GATE_MIN_HYSTERESIS_DB,
        max: GATE_MAX_HYSTERESIS_DB,
        step: 0.5,
        unit: StageUnit::Db,
        logarithmic: false,
        field: |gate| &mut gate.hysteresis_db,
    },
    StageControl {
        name: "Attack",
        hint: "Gain time constant while opening (~63% of the remaining gap).",
        min: GATE_MIN_ATTACK_MS,
        max: GATE_MAX_ATTACK_MS,
        step: 0.1,
        unit: StageUnit::Ms,
        logarithmic: true,
        field: |gate| &mut gate.attack_ms,
    },
    StageControl {
        name: "Release",
        hint: "Gain time constant while closing.",
        min: GATE_MIN_RELEASE_MS,
        max: GATE_MAX_RELEASE_MS,
        step: 1.0,
        unit: StageUnit::Ms,
        logarithmic: true,
        field: |gate| &mut gate.release_ms,
    },
    StageControl {
        name: "Hold",
        hint: "Keep the gate open this long after the detector drops below the close threshold.",
        min: GATE_MIN_HOLD_MS,
        max: GATE_MAX_HOLD_MS,
        step: 1.0,
        unit: StageUnit::Ms,
        logarithmic: false,
        field: |gate| &mut gate.hold_ms,
    },
];

/// What each position is for.
pub(crate) fn gate_position_hint(slot: StagePlacement) -> &'static str {
    match slot {
        StagePlacement::BeforeEffects => "Gates single-coil / interface hiss into amp sims.",
        // Sanitized gate settings never hold the last three.
        StagePlacement::Output | StagePlacement::Input | StagePlacement::AfterEffects => {
            "Gates idle roar / gain-stage hiss."
        }
    }
}

/// *Before effects* / *After effects*.
pub(crate) fn gate_positions() -> [PositionOption; 2] {
    [
        PositionOption {
            placement: StagePlacement::BeforeEffects,
            label: "Before effects",
            hint: gate_position_hint(StagePlacement::BeforeEffects),
        },
        PositionOption {
            placement: StagePlacement::Output,
            label: "After effects",
            hint: gate_position_hint(StagePlacement::Output),
        },
    ]
}

/// The log line for a move to `slot`.
fn moved_line(slot: StagePlacement) -> &'static str {
    match slot {
        StagePlacement::BeforeEffects => "Gate moved before effects.",
        // The picker offers neither of the last two.
        StagePlacement::Output | StagePlacement::Input | StagePlacement::AfterEffects => {
            "Gate moved after effects."
        }
    }
}

/// What each key is for.
pub(crate) fn key_hint(key: GateKey) -> &'static str {
    match key {
        GateKey::Signal => "Gated signal (default): the gate hears what it cuts.",
        GateKey::Input => {
            "Dry input: the gate hears the path's input before the chain, lined up with \
             the effects' latency, so an amp's noise cannot hold it open. Set the \
             threshold for the guitar's own level."
        }
    }
}

/// `gate` back to the defaults, keeping on/off.
pub(crate) fn reset_gate(gate: GateSettings) -> GateSettings {
    GateSettings {
        enabled: gate.enabled,
        ..GateSettings::default()
    }
}

impl RigWerkApp {
    pub(crate) fn gate_sheet(&mut self, ui: &mut egui::Ui, path: usize) {
        let Some(signal) = self.paths.get(path).and_then(Option::as_ref) else {
            return;
        };
        let current = signal.mix.gate;
        let positions = gate_positions();
        let reduction = if current.enabled {
            self.gate_reduction_db(path)
        } else {
            0.0
        };
        let mut gate = current;
        let reset = stage_header(ui, SUMMARY, RESET_HINT);
        if reset {
            gate = reset_gate(gate);
        }
        stage_body(ui, &mut gate, &GATE_CONTROLS, |ui, gate| {
            side(ui, gate, reduction, &positions);
        });

        if gate != current {
            let moved = (gate.slot != current.slot).then(|| moved_line(gate.slot).to_owned());
            self.select_path(path);
            self.apply_gate(current, gate, reset, moved);
        }
    }
}

/// The position, the key and the reduction meter.
fn side(
    ui: &mut egui::Ui,
    gate: &mut GateSettings,
    reduction_db: f32,
    positions: &[PositionOption],
) {
    stage_position(ui, &mut gate.slot, positions, gate_position_hint);
    ui.add_space(16.0);
    quiet_heading(ui, "Listens to", palette(ui.ctx()));
    let mut choice = match gate.key {
        GateKey::Signal => 0,
        GateKey::Input => 1,
    };
    let response = segmented(ui, &mut choice, &["Gated signal", "Dry input"]);
    if response.changed() {
        gate.key = if choice == 0 {
            GateKey::Signal
        } else {
            GateKey::Input
        };
    }
    response.on_hover_text(format!(
        "{}\n{}",
        key_hint(GateKey::Signal),
        key_hint(GateKey::Input)
    ));
    ui.add_space(16.0);
    reduction_meter(
        ui,
        reduction_db,
        gate.range_db,
        "How much the gate is turning the path down right now.",
    );
}

#[cfg(test)]
mod tests;

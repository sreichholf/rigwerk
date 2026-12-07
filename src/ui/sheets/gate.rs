//! The gate sheet.  *Reset* keeps on/off.  Moving the gate also moves its
//! chain row.

use eframe::egui;
use std::borrow::Cow;

use crate::app::chain::placement_spot;
use crate::app::presence::StagePresence;
use crate::app::RigWerkApp;
use crate::ui::theme::palette;
use crate::ui::widgets::{
    moved_log, position_label, quiet_heading, reduction_meter, segmented, stage_body, stage_header,
    stage_position, PositionOption, StageControl, StageUnit,
};
use rigwerk_audio::{
    GateKey, GateSettings, NamStack, StagePlacement, GATE_MAX_ATTACK_MS, GATE_MAX_HOLD_MS,
    GATE_MAX_HYSTERESIS_DB, GATE_MAX_RANGE_DB, GATE_MAX_RELEASE_MS, GATE_MAX_THRESHOLD_DB,
    GATE_MIN_ATTACK_MS, GATE_MIN_HOLD_MS, GATE_MIN_HYSTERESIS_DB, GATE_MIN_RANGE_DB,
    GATE_MIN_RELEASE_MS, GATE_MIN_THRESHOLD_DB,
};

/// Threshold, range, hysteresis, attack, release and hold, in that order.
pub(crate) fn gate_controls() -> [StageControl<GateSettings>; 6] {
    [
        StageControl {
            name: t!("common.threshold"),
            hint: t!("sheets.gate.threshold_hint"),
            min: GATE_MIN_THRESHOLD_DB,
            max: GATE_MAX_THRESHOLD_DB,
            step: 0.5,
            unit: StageUnit::Db,
            logarithmic: false,
            field: |gate| &mut gate.threshold_db,
        },
        StageControl {
            name: t!("sheets.gate.range"),
            hint: t!("sheets.gate.range_hint"),
            min: GATE_MIN_RANGE_DB,
            max: GATE_MAX_RANGE_DB,
            step: 1.0,
            unit: StageUnit::Db,
            logarithmic: false,
            field: |gate| &mut gate.range_db,
        },
        StageControl {
            name: t!("sheets.gate.hysteresis"),
            hint: t!("sheets.gate.hysteresis_hint"),
            min: GATE_MIN_HYSTERESIS_DB,
            max: GATE_MAX_HYSTERESIS_DB,
            step: 0.5,
            unit: StageUnit::Db,
            logarithmic: false,
            field: |gate| &mut gate.hysteresis_db,
        },
        StageControl {
            name: t!("common.attack"),
            hint: t!("sheets.gate.attack_hint"),
            min: GATE_MIN_ATTACK_MS,
            max: GATE_MAX_ATTACK_MS,
            step: 0.1,
            unit: StageUnit::Ms,
            logarithmic: true,
            field: |gate| &mut gate.attack_ms,
        },
        StageControl {
            name: t!("common.release"),
            hint: t!("sheets.gate.release_hint"),
            min: GATE_MIN_RELEASE_MS,
            max: GATE_MAX_RELEASE_MS,
            step: 1.0,
            unit: StageUnit::Ms,
            logarithmic: true,
            field: |gate| &mut gate.release_ms,
        },
        StageControl {
            name: t!("sheets.gate.hold"),
            hint: t!("sheets.gate.hold_hint"),
            min: GATE_MIN_HOLD_MS,
            max: GATE_MAX_HOLD_MS,
            step: 1.0,
            unit: StageUnit::Ms,
            logarithmic: false,
            field: |gate| &mut gate.hold_ms,
        },
    ]
}

/// What each position is for.
pub(crate) fn gate_position_hint(slot: StagePlacement) -> Cow<'static, str> {
    match slot {
        StagePlacement::BeforeEffects => t!("sheets.gate.position_hint_before"),
        // Sanitized gate settings never hold the last three.
        StagePlacement::Output | StagePlacement::Input | StagePlacement::AfterEffects => {
            t!("sheets.gate.position_hint_output")
        }
    }
}

/// The picker's options, named by the rows the path shows.
pub(crate) fn gate_positions(
    nam: &NamStack,
    is_return: bool,
    shown: &StagePresence,
) -> [PositionOption; 2] {
    [StagePlacement::BeforeEffects, StagePlacement::Output].map(|placement| PositionOption {
        placement,
        label: position_label(placement_spot(placement, nam, is_return, shown)),
        hint: gate_position_hint(placement),
    })
}

/// What each key is for.
pub(crate) fn key_hint(key: GateKey) -> Cow<'static, str> {
    match key {
        GateKey::Signal => t!("sheets.gate.key_signal_hint"),
        GateKey::Input => t!("sheets.gate.key_input_hint"),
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
        let positions = gate_positions(&signal.nam_stack(), signal.mix.is_return(), &signal.shown);
        let reduction = if current.enabled {
            self.gate_reduction_db(path)
        } else {
            0.0
        };
        let mut gate = current;
        let reset = stage_header(
            ui,
            &t!("sheets.gate.summary"),
            &t!("sheets.gate.reset_hint"),
        );
        if reset {
            gate = reset_gate(gate);
        }
        stage_body(ui, &mut gate, &gate_controls(), |ui, gate| {
            side(ui, gate, reduction, &positions);
        });

        if gate != current {
            let moved = (gate.slot != current.slot)
                .then(|| self.placement_spot(path, gate.slot))
                .flatten()
                .map(|spot| moved_log("Gate", spot));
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
    quiet_heading(ui, &t!("sheets.gate.listens_to"), palette(ui.ctx()));
    let mut choice = match gate.key {
        GateKey::Signal => 0,
        GateKey::Input => 1,
    };
    let labels = [t!("sheets.gate.key_signal"), t!("sheets.gate.key_input")];
    let labels: Vec<&str> = labels.iter().map(|label| label.as_ref()).collect();
    let response = segmented(ui, &mut choice, &labels);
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
        &t!("sheets.gate.meter_hint"),
    );
}

#[cfg(test)]
mod tests;

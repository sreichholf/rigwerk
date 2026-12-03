//! The compressor sheet.  *Reset* keeps on/off.  Moving the compressor also
//! moves its chain row.

use eframe::egui;

use crate::app::RigWerkApp;
use crate::ui::widgets::{
    ratio_label, reduction_meter, stage_body, stage_header, stage_position, PositionOption,
    StageControl, StageUnit,
};
use rigwerk_audio::{
    CompressorSettings, StagePlacement, COMP_MAX_ATTACK_MS, COMP_MAX_KNEE_DB, COMP_MAX_MAKEUP_DB,
    COMP_MAX_RATIO, COMP_MAX_RELEASE_MS, COMP_MAX_THRESHOLD_DB, COMP_MIN_ATTACK_MS,
    COMP_MIN_KNEE_DB, COMP_MIN_MAKEUP_DB, COMP_MIN_RATIO, COMP_MIN_RELEASE_MS,
    COMP_MIN_THRESHOLD_DB,
};

/// The reduction bar's full scale, dB.
const METER_FULL_DB: f32 = 24.0;

pub(crate) const RESET_HINT: &str =
    "Restore threshold, ratio, timing, knee, makeup and position to the defaults. On/off is kept.";

pub(crate) const SUMMARY: &str = "Causal · no added latency · the first transient can pass";

/// The chain row's readout.
pub(crate) fn row_mark(compressor: CompressorSettings) -> String {
    ratio_label(compressor.ratio)
}

/// Threshold, ratio, attack, release, knee and makeup, in that order.
pub(crate) const COMP_CONTROLS: [StageControl<CompressorSettings>; 6] = [
    StageControl {
        name: "Threshold",
        hint: "Level above which the compressor turns the path down.",
        min: COMP_MIN_THRESHOLD_DB,
        max: COMP_MAX_THRESHOLD_DB,
        step: 0.5,
        unit: StageUnit::Db,
        logarithmic: false,
        field: |compressor| &mut compressor.threshold_db,
    },
    StageControl {
        name: "Ratio",
        hint: "How far the signal above the threshold is turned down: 4:1 takes 4 dB down to 1 dB.",
        min: COMP_MIN_RATIO,
        max: COMP_MAX_RATIO,
        step: 0.1,
        unit: StageUnit::Ratio,
        logarithmic: false,
        field: |compressor| &mut compressor.ratio,
    },
    StageControl {
        name: "Attack",
        hint: "Gain time constant while turning down (~63% of the remaining gap).",
        min: COMP_MIN_ATTACK_MS,
        max: COMP_MAX_ATTACK_MS,
        step: 0.1,
        unit: StageUnit::Ms,
        logarithmic: true,
        field: |compressor| &mut compressor.attack_ms,
    },
    StageControl {
        name: "Release",
        hint: "Gain time constant while coming back up.",
        min: COMP_MIN_RELEASE_MS,
        max: COMP_MAX_RELEASE_MS,
        step: 1.0,
        unit: StageUnit::Ms,
        logarithmic: true,
        field: |compressor| &mut compressor.release_ms,
    },
    StageControl {
        name: "Knee",
        hint: "Width of the soft bend around the threshold. 0 dB is a hard corner.",
        min: COMP_MIN_KNEE_DB,
        max: COMP_MAX_KNEE_DB,
        step: 0.5,
        unit: StageUnit::Db,
        logarithmic: false,
        field: |compressor| &mut compressor.knee_db,
    },
    StageControl {
        name: "Makeup",
        hint: "Level added back after the compressor. The path fader stays your own balance.",
        min: COMP_MIN_MAKEUP_DB,
        max: COMP_MAX_MAKEUP_DB,
        step: 0.5,
        unit: StageUnit::Db,
        logarithmic: false,
        field: |compressor| &mut compressor.makeup_db,
    },
];

/// What each position is for.
pub(crate) fn compressor_position_hint(slot: StagePlacement) -> &'static str {
    match slot {
        StagePlacement::Input => "Evens the level the EQ, the amp and the effects see.",
        StagePlacement::AfterEffects => {
            "Levels what the cab and the gate get, between the effects and the cab."
        }
        // Sanitized compressor settings never hold this.
        StagePlacement::Output | StagePlacement::BeforeEffects => {
            "Tames the finished sound, before the gate."
        }
    }
}

/// *Before the EQ* / *After effects* / *After the cab*.
pub(crate) fn compressor_positions() -> [PositionOption; 3] {
    [
        PositionOption {
            placement: StagePlacement::Input,
            label: "Before the EQ",
            hint: compressor_position_hint(StagePlacement::Input),
        },
        PositionOption {
            placement: StagePlacement::AfterEffects,
            label: "After effects",
            hint: compressor_position_hint(StagePlacement::AfterEffects),
        },
        PositionOption {
            placement: StagePlacement::Output,
            label: "After the cab",
            hint: compressor_position_hint(StagePlacement::Output),
        },
    ]
}

/// The log line for a move to `slot`.
fn moved_line(slot: StagePlacement) -> &'static str {
    match slot {
        // The picker does not offer the second.
        StagePlacement::Input | StagePlacement::BeforeEffects => "Compressor moved before the EQ.",
        StagePlacement::AfterEffects => "Compressor moved after effects.",
        StagePlacement::Output => "Compressor moved after the cab.",
    }
}

/// `compressor` back to the defaults, keeping on/off.
pub(crate) fn reset_compressor(compressor: CompressorSettings) -> CompressorSettings {
    CompressorSettings {
        enabled: compressor.enabled,
        ..CompressorSettings::default()
    }
}

impl RigWerkApp {
    pub(crate) fn compressor_sheet(&mut self, ui: &mut egui::Ui, path: usize) {
        let Some(signal) = self.paths.get(path).and_then(Option::as_ref) else {
            return;
        };
        let current = signal.mix.compressor;
        let positions = compressor_positions();
        let reduction = if current.enabled {
            self.compressor_reduction_db(path)
        } else {
            0.0
        };
        let mut compressor = current;
        let reset = stage_header(ui, SUMMARY, RESET_HINT);
        if reset {
            compressor = reset_compressor(compressor);
        }
        stage_body(ui, &mut compressor, &COMP_CONTROLS, |ui, compressor| {
            stage_position(
                ui,
                &mut compressor.slot,
                &positions,
                compressor_position_hint,
            );
            ui.add_space(16.0);
            reduction_meter(
                ui,
                reduction,
                METER_FULL_DB,
                "How much the compressor is turning the path down right now.",
            );
        });

        if compressor != current {
            let moved =
                (compressor.slot != current.slot).then(|| moved_line(compressor.slot).to_owned());
            self.select_path(path);
            self.apply_compressor(current, compressor, reset, moved);
        }
    }
}

#[cfg(test)]
mod tests;

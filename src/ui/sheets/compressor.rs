//! The compressor sheet.  *Reset* keeps on/off.  Moving the compressor also
//! moves its chain row.

use eframe::egui;
use std::borrow::Cow;

use crate::app::chain::placement_spot;
use crate::app::presence::StagePresence;
use crate::app::RigWerkApp;
use crate::ui::widgets::{
    moved_log, position_label, ratio_label, reduction_meter, stage_body, stage_header,
    stage_position, PositionOption, StageControl, StageUnit,
};
use rigwerk_audio::{
    CompressorSettings, NamStack, StagePlacement, COMP_MAX_ATTACK_MS, COMP_MAX_KNEE_DB,
    COMP_MAX_MAKEUP_DB, COMP_MAX_RATIO, COMP_MAX_RELEASE_MS, COMP_MAX_THRESHOLD_DB,
    COMP_MIN_ATTACK_MS, COMP_MIN_KNEE_DB, COMP_MIN_MAKEUP_DB, COMP_MIN_RATIO, COMP_MIN_RELEASE_MS,
    COMP_MIN_THRESHOLD_DB,
};

/// The reduction bar's full scale, dB.
const METER_FULL_DB: f32 = 24.0;

/// The chain row's readout.
pub(crate) fn row_mark(compressor: CompressorSettings) -> String {
    ratio_label(compressor.ratio)
}

/// Threshold, ratio, attack, release, knee and makeup, in that order.
pub(crate) fn comp_controls() -> [StageControl<CompressorSettings>; 6] {
    [
        StageControl {
            name: t!("common.threshold"),
            hint: t!("sheets.comp.threshold_hint"),
            min: COMP_MIN_THRESHOLD_DB,
            max: COMP_MAX_THRESHOLD_DB,
            step: 0.5,
            unit: StageUnit::Db,
            logarithmic: false,
            field: |compressor| &mut compressor.threshold_db,
        },
        StageControl {
            name: t!("sheets.comp.ratio"),
            hint: t!("sheets.comp.ratio_hint"),
            min: COMP_MIN_RATIO,
            max: COMP_MAX_RATIO,
            step: 0.1,
            unit: StageUnit::Ratio,
            logarithmic: false,
            field: |compressor| &mut compressor.ratio,
        },
        StageControl {
            name: t!("common.attack"),
            hint: t!("sheets.comp.attack_hint"),
            min: COMP_MIN_ATTACK_MS,
            max: COMP_MAX_ATTACK_MS,
            step: 0.1,
            unit: StageUnit::Ms,
            logarithmic: true,
            field: |compressor| &mut compressor.attack_ms,
        },
        StageControl {
            name: t!("common.release"),
            hint: t!("sheets.comp.release_hint"),
            min: COMP_MIN_RELEASE_MS,
            max: COMP_MAX_RELEASE_MS,
            step: 1.0,
            unit: StageUnit::Ms,
            logarithmic: true,
            field: |compressor| &mut compressor.release_ms,
        },
        StageControl {
            name: t!("sheets.comp.knee"),
            hint: t!("sheets.comp.knee_hint"),
            min: COMP_MIN_KNEE_DB,
            max: COMP_MAX_KNEE_DB,
            step: 0.5,
            unit: StageUnit::Db,
            logarithmic: false,
            field: |compressor| &mut compressor.knee_db,
        },
        StageControl {
            name: t!("sheets.comp.makeup"),
            hint: t!("sheets.comp.makeup_hint"),
            min: COMP_MIN_MAKEUP_DB,
            max: COMP_MAX_MAKEUP_DB,
            step: 0.5,
            unit: StageUnit::Db,
            logarithmic: false,
            field: |compressor| &mut compressor.makeup_db,
        },
    ]
}

/// What each position is for.  True wherever the gate sits and whichever
/// stages the path shows.
pub(crate) fn compressor_position_hint(slot: StagePlacement) -> Cow<'static, str> {
    match slot {
        // Sanitized compressor settings never hold the second.
        StagePlacement::Input | StagePlacement::BeforeEffects => {
            t!("sheets.comp.position_before")
        }
        StagePlacement::AfterEffects => t!("sheets.comp.position_after_effects"),
        StagePlacement::Output => t!("sheets.comp.position_output"),
    }
}

/// The picker's options, named by the rows the path shows.
pub(crate) fn compressor_positions(
    nam: &NamStack,
    is_return: bool,
    shown: &StagePresence,
) -> [PositionOption; 3] {
    [
        StagePlacement::Input,
        StagePlacement::AfterEffects,
        StagePlacement::Output,
    ]
    .map(|placement| PositionOption {
        placement,
        label: position_label(placement_spot(placement, nam, is_return, shown)),
        hint: compressor_position_hint(placement),
    })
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
        let positions =
            compressor_positions(&signal.nam_stack(), signal.mix.is_return(), &signal.shown);
        let reduction = if current.enabled {
            self.compressor_reduction_db(path)
        } else {
            0.0
        };
        let mut compressor = current;
        let reset = stage_header(
            ui,
            &t!("sheets.comp.summary"),
            &t!("sheets.comp.reset_hint"),
        );
        if reset {
            compressor = reset_compressor(compressor);
        }
        stage_body(ui, &mut compressor, &comp_controls(), |ui, compressor| {
            stage_position(
                ui,
                &mut compressor.slot,
                &positions,
                compressor_position_hint,
            );
            ui.add_space(16.0);
            reduction_meter(ui, reduction, METER_FULL_DB, &t!("sheets.comp.meter_hint"));
        });

        if compressor != current {
            let moved = (compressor.slot != current.slot)
                .then(|| self.placement_spot(path, compressor.slot))
                .flatten()
                .map(|spot| moved_log("Compressor", spot));
            self.select_path(path);
            self.apply_compressor(current, compressor, reset, moved);
        }
    }
}

#[cfg(test)]
mod tests;

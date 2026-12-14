//! The body the gate and compressor sheets share: the summary and *Reset*,
//! one slider row per value, and a side column with the position and the
//! reduction bar.

use eframe::egui;
use egui::{Align, CornerRadius, Layout, Rect, RichText, Sense, Vec2};
use rigwerk_audio::StagePlacement;
use std::borrow::Cow;

use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, TypeRole};
use crate::ui::widgets::{
    format_db, position_picker, quiet_heading, row_info, styled_slider, OutlineButton,
    PositionOption, SliderStyle, CONTROL_H, ROW_H,
};

const LABEL_W: f32 = 96.0;
const READOUT_W: f32 = 72.0;
const COLUMN_GAP: f32 = 24.0;
/// The position and the meter.
const SIDE_W: f32 = 280.0;
/// The sliders' column at most; wider only stretches the tracks.
const MAX_CONTROLS_W: f32 = 640.0;
/// Below this the side column goes under the sliders.
const MIN_TWO_COLUMNS_W: f32 = 320.0 + COLUMN_GAP + SIDE_W;
const METER_H: f32 = 8.0;

/// How a stage value reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StageUnit {
    Db,
    Ms,
    Ratio,
}

impl StageUnit {
    /// `docs/ui-spec.md` §2.2: one decimal and the real minus for dB; one
    /// decimal below 10 ms, none from there; a whole ratio keeps no decimal.
    pub(crate) fn format(self, value: f32) -> String {
        match self {
            Self::Db => format_db(value, 1),
            Self::Ms if value < 10.0 => format!("{value:.1} ms"),
            Self::Ms => format!("{value:.0} ms"),
            Self::Ratio => ratio_label(value),
        }
    }
}

/// `4:1`, or `2.5:1` for a fractional setting.
pub(crate) fn ratio_label(ratio: f32) -> String {
    let text = if (ratio - ratio.round()).abs() < 0.05 {
        format!("{ratio:.0}")
    } else {
        format!("{ratio:.1}")
    };
    format!("{text}:1")
}

/// One slider row of a stage `S`: its name, hover text, range and step.
pub(crate) struct StageControl<S> {
    pub(crate) name: Cow<'static, str>,
    pub(crate) hint: Cow<'static, str>,
    pub(crate) min: f32,
    pub(crate) max: f32,
    pub(crate) step: f32,
    pub(crate) unit: StageUnit,
    /// The long times are easier to set on a log scale.
    pub(crate) logarithmic: bool,
    pub(crate) field: fn(&mut S) -> &mut f32,
}

/// The summary line and *Reset*.  Returns whether *Reset* was clicked.
pub(crate) fn stage_header(ui: &mut egui::Ui, summary: &str, reset_hint: &str) -> bool {
    let colours = palette(ui.ctx());
    let mut reset = false;
    ui.horizontal(|ui| {
        ui.set_min_height(CONTROL_H);
        ui.label(
            RichText::new(summary)
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            reset = OutlineButton::new(&t!("common.reset"))
                .show(ui)
                .on_hover_text(reset_hint)
                .clicked();
        });
    });
    ui.add_space(8.0);
    reset
}

/// The sliders beside `side`, or above it when the sheet is narrow.
pub(crate) fn stage_body<S: Default>(
    ui: &mut egui::Ui,
    settings: &mut S,
    controls: &[StageControl<S>],
    side: impl FnOnce(&mut egui::Ui, &mut S),
) {
    let width = ui.available_width();
    if width >= MIN_TWO_COLUMNS_W {
        let controls_w = (width - COLUMN_GAP - SIDE_W).min(MAX_CONTROLS_W);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = COLUMN_GAP;
            ui.vertical(|ui| {
                ui.set_width(controls_w);
                slider_rows(ui, settings, controls);
            });
            ui.vertical(|ui| {
                ui.set_width(SIDE_W);
                side(ui, settings);
            });
        });
    } else {
        slider_rows(ui, settings, controls);
        ui.add_space(12.0);
        side(ui, settings);
    }
}

/// One row per control: name, track, value.
fn slider_rows<S: Default>(ui: &mut egui::Ui, settings: &mut S, controls: &[StageControl<S>]) {
    let colours = palette(ui.ctx());
    let mut defaults = S::default();
    let width = ui.available_width();
    let slider_w = (width - LABEL_W - READOUT_W - 16.0).max(80.0);
    ui.spacing_mut().item_spacing.y = 4.0;
    for control in controls {
        ui.allocate_ui_with_layout(
            Vec2::new(width, ROW_H),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_height(ROW_H);
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.allocate_ui_with_layout(
                    Vec2::new(LABEL_W, ROW_H),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_width(LABEL_W);
                        ui.label(
                            RichText::new(control.name.as_ref())
                                .font(font(Face::Sans, TypeRole::Body))
                                .color(colours.text2),
                        )
                        .on_hover_text(&*control.hint);
                    },
                );
                let reset = *(control.field)(&mut defaults);
                let value = (control.field)(settings);
                let style = SliderStyle::named(colours.accent, control.name.as_ref())
                    .value(control.unit.format(*value))
                    .width(slider_w)
                    .reset(reset);
                let style = if control.logarithmic {
                    style.logarithmic()
                } else {
                    style
                };
                styled_slider(ui, value, control.min, control.max, control.step, style)
                    .on_hover_text(&*control.hint);
                let text = control.unit.format(*value);
                ui.allocate_ui_with_layout(
                    Vec2::new(READOUT_W, ROW_H),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        ui.set_width(READOUT_W);
                        ui.label(
                            RichText::new(text)
                                .font(font(Face::Mono, TypeRole::Body))
                                .color(colours.text),
                        );
                    },
                );
            },
        );
    }
}

/// The picker and, under it, what the chosen slot is for.
pub(crate) fn stage_position(
    ui: &mut egui::Ui,
    slot: &mut StagePlacement,
    positions: &[PositionOption],
    hint: fn(StagePlacement) -> Cow<'static, str>,
) {
    let colours = palette(ui.ctx());
    quiet_heading(ui, &t!("widgets.position.heading"), colours);
    position_picker(ui, slot, positions);
    ui.add_space(8.0);
    ui.label(
        RichText::new(hint(*slot))
            .font(font(Face::Sans, TypeRole::Secondary))
            .color(colours.text3),
    );
}

/// A bar that fills from the left as the stage takes level away, up to
/// `full_scale_db`, with the reduction beside it.
pub(crate) fn reduction_meter(
    ui: &mut egui::Ui,
    reduction_db: f32,
    full_scale_db: f32,
    hint: &str,
) {
    let colours = palette(ui.ctx());
    let heading = t!("widgets.stage.reduction");
    quiet_heading(ui, &heading, colours);
    let reduction_db = if reduction_db.is_finite() {
        reduction_db.max(0.0)
    } else {
        0.0
    };
    let text = format_db(-reduction_db, 1);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let bar_w = (ui.available_width() - READOUT_W - 8.0).max(40.0);
        let (rect, response) = ui.allocate_exact_size(Vec2::new(bar_w, ROW_H), Sense::hover());
        let bar = Rect::from_center_size(rect.center(), Vec2::new(bar_w, METER_H));
        ui.painter()
            .rect_filled(bar, CornerRadius::same(2), colours.well);
        let fill = reduction_fraction(reduction_db, full_scale_db) * bar.width();
        if fill > 0.4 {
            ui.painter().rect_filled(
                Rect::from_min_size(bar.min, Vec2::new(fill, bar.height())),
                CornerRadius::same(2),
                colours.meter_hot,
            );
        }
        row_info(
            &response,
            egui::Role::Meter,
            true,
            heading,
            None,
            Some(text.clone()),
        );
        response.on_hover_text(hint);
        ui.label(
            RichText::new(text)
                .font(font(Face::Mono, TypeRole::Body))
                .color(colours.text2),
        );
    });
}

/// `reduction_db` of `full_scale_db`, 0–1.  The gate's scale is its range,
/// which can be 0 dB.
fn reduction_fraction(reduction_db: f32, full_scale_db: f32) -> f32 {
    if !reduction_db.is_finite() {
        return 0.0;
    }
    (reduction_db / full_scale_db.abs().max(1.0)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests;

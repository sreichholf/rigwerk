//! The double sheet.  The delay is not path latency, so the summary names
//! none.  [`RigWerkApp::apply_double`] clamps; the widgets do not.

use std::borrow::Cow;

use eframe::egui;
use egui::{Align, Layout, RichText};

use super::pitch::{hint, row, MAX_CONTROLS_W};
use crate::app::screen::format_ms;
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, TypeRole};
use crate::ui::widgets::{segmented_hinted, styled_slider, OutlineButton, SliderStyle, CONTROL_H};
use rigwerk_audio::{
    DoubleSettings, DOUBLE_MAX_DELAY_MS, DOUBLE_MAX_DRIFT_MS, DOUBLE_MIN_DELAY_MS,
};

fn summary() -> Cow<'static, str> {
    t!("sheets.double.summary")
}

pub(crate) fn use_hint() -> Cow<'static, str> {
    t!("sheets.double.use_hint")
}

pub(crate) fn reset_hint() -> Cow<'static, str> {
    t!("sheets.double.reset_hint")
}

fn delay_hint() -> Cow<'static, str> {
    t!("sheets.double.delay_hint")
}

fn drift_hint() -> Cow<'static, str> {
    t!("sheets.double.drift_hint")
}

/// The header's two states, in their order.
pub(crate) fn states() -> [Cow<'static, str>; 2] {
    [t!("common.on"), t!("common.off")]
}

fn state_hints() -> [Cow<'static, str>; 2] {
    [t!("sheets.double.on_hint"), t!("sheets.double.off_hint")]
}

/// `20 ms`: the delay is set in whole ms.
fn format_delay(delay_ms: f32) -> String {
    format!("{delay_ms:.0} ms")
}

/// The chain row's mark: the delay while on, *Off* while off.
pub(crate) fn row_mark(double: DoubleSettings) -> String {
    if double.enabled {
        format_delay(double.delay_ms)
    } else {
        t!("common.off").to_string()
    }
}

/// `double` back to the defaults, keeping on and off.
pub(crate) fn reset_double(double: DoubleSettings) -> DoubleSettings {
    DoubleSettings {
        enabled: double.enabled,
        ..DoubleSettings::default()
    }
}

/// *On* / *Off* for the sheet header.  The new settings when the choice
/// moved.
pub(crate) fn state_switch(ui: &mut egui::Ui, double: DoubleSettings) -> Option<DoubleSettings> {
    let mut choice = usize::from(!double.enabled);
    let states = states();
    let hints = state_hints();
    segmented_hinted(
        ui,
        &mut choice,
        &[&states[0], &states[1]],
        &[&hints[0], &hints[1]],
    )
    .changed()
    .then_some(DoubleSettings {
        enabled: choice == 0,
        ..double
    })
}

impl RigWerkApp {
    pub(crate) fn double_sheet(&mut self, ui: &mut egui::Ui, path: usize) {
        let Some(signal) = self.paths.get(path).and_then(Option::as_ref) else {
            return;
        };
        let current = signal.mix.double;
        let colours = palette(ui.ctx());
        let mut double = current;
        let mut reset = false;

        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_H);
            ui.label(
                RichText::new(summary())
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.text3),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if OutlineButton::new(&t!("common.reset"))
                    .show(ui)
                    .on_hover_text(reset_hint())
                    .clicked()
                {
                    double = reset_double(double);
                    reset = true;
                }
            });
        });
        ui.add_space(8.0);

        ui.vertical(|ui| {
            ui.set_width(ui.available_width().min(MAX_CONTROLS_W));
            ui.spacing_mut().item_spacing.y = 4.0;
            let delay_text_hint = delay_hint();
            let delay_text = format_delay(double.delay_ms);
            row(
                ui,
                &t!("common.delay"),
                &delay_text_hint,
                &delay_text,
                colours,
                |ui, width| {
                    let style = SliderStyle::named(colours.accent, t!("common.delay"))
                        .value(delay_text.clone())
                        .width(width)
                        .reset(DoubleSettings::default().delay_ms);
                    styled_slider(
                        ui,
                        &mut double.delay_ms,
                        DOUBLE_MIN_DELAY_MS,
                        DOUBLE_MAX_DELAY_MS,
                        1.0,
                        style,
                    )
                    .on_hover_text(&*delay_text_hint);
                },
            );
            let drift_text_hint = drift_hint();
            let drift_text = format_ms(double.drift_ms);
            row(
                ui,
                &t!("common.drift"),
                &drift_text_hint,
                &drift_text,
                colours,
                |ui, width| {
                    let style = SliderStyle::named(colours.accent, t!("common.drift"))
                        .value(drift_text.clone())
                        .width(width)
                        .reset(DoubleSettings::default().drift_ms);
                    let drift_max =
                        (double.delay_ms - DOUBLE_MIN_DELAY_MS).clamp(0.0, DOUBLE_MAX_DRIFT_MS);
                    styled_slider(ui, &mut double.drift_ms, 0.0, drift_max, 0.1, style)
                        .on_hover_text(&*drift_text_hint);
                },
            );
            ui.add_space(6.0);
            hint(ui, &use_hint(), colours);
        });

        if double != current {
            self.select_path(path);
            self.apply_double(current, double, reset);
        }
    }
}

#[cfg(test)]
mod tests;

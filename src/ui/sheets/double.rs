//! The double sheet.  The delay is not path latency, so the summary names
//! none.  [`RigWerkApp::apply_double`] clamps; the widgets do not.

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

const SUMMARY: &str = "First in the chain · the other paths do not wait for it";

pub(crate) const USE_HINT: &str = "Plays the path late, a little early or late on each attack. \
     Meant for a copy of a path panned against the original: use Duplicate as double.";

pub(crate) const RESET_HINT: &str =
    "Restore the delay and drift to the defaults. On and Off are kept.";

const DELAY_HINT: &str = "How late the path plays, 5 to 60 ms. \
     Short sounds tight; long sounds like a separate take.";
const DRIFT_HINT: &str = "How far an attack may land early or late, 0 to 25 ms. \
     The copy stays at least 5 ms behind the dry path, so a short delay allows less. \
     The delay holds still until the next attack.";

pub(crate) const STATES: [&str; 2] = ["On", "Off"];
const STATE_HINTS: [&str; 2] = [
    "On: plays the path late.",
    "Off: out of the chain; the path plays on time.",
];

/// `20 ms`: the delay is set in whole ms.
fn format_delay(delay_ms: f32) -> String {
    format!("{delay_ms:.0} ms")
}

/// The chain row's mark: the delay while on, *Off* while off.
pub(crate) fn row_mark(double: DoubleSettings) -> String {
    if double.enabled {
        format_delay(double.delay_ms)
    } else {
        "Off".to_owned()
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
    segmented_hinted(ui, &mut choice, &STATES, &STATE_HINTS)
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
                RichText::new(SUMMARY)
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.text3),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if OutlineButton::new("Reset")
                    .show(ui)
                    .on_hover_text(RESET_HINT)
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
            let delay_text = format_delay(double.delay_ms);
            row(
                ui,
                "Delay",
                DELAY_HINT,
                &delay_text,
                colours,
                |ui, width| {
                    let style = SliderStyle::named(colours.accent, "Delay")
                        .value(delay_text.clone())
                        .width(width);
                    styled_slider(
                        ui,
                        &mut double.delay_ms,
                        DOUBLE_MIN_DELAY_MS,
                        DOUBLE_MAX_DELAY_MS,
                        1.0,
                        style,
                    )
                    .on_hover_text(DELAY_HINT);
                },
            );
            let drift_text = format_ms(double.drift_ms);
            row(
                ui,
                "Drift",
                DRIFT_HINT,
                &drift_text,
                colours,
                |ui, width| {
                    let style = SliderStyle::named(colours.accent, "Drift")
                        .value(drift_text.clone())
                        .width(width);
                    let drift_max =
                        (double.delay_ms - DOUBLE_MIN_DELAY_MS).clamp(0.0, DOUBLE_MAX_DRIFT_MS);
                    styled_slider(ui, &mut double.drift_ms, 0.0, drift_max, 0.1, style)
                        .on_hover_text(DRIFT_HINT);
                },
            );
            ui.add_space(6.0);
            hint(ui, USE_HINT, colours);
        });

        if double != current {
            self.select_path(path);
            self.apply_double(current, double, reset);
        }
    }
}

#[cfg(test)]
mod tests;

//! What the driver really runs at.  A reading only: no amber.
//! A click on the output line asks again without opening audio.  That
//! click is a ghost button, so hover has a face.  A line that cannot
//! recheck stays a label.  "Output driver not checked yet" and the
//! quantum fit are issues rows, not this line.

use eframe::egui;
use egui::{Align, Color32, Layout, RichText, Sense};

use crate::app::driver_check::{DriverActual, DriverTone};
use crate::app::settings::rate_label;
use crate::ui::theme::{font, palette, tune_ghost_visuals, Face, TypeRole};

fn reading(text: impl Into<String>, colour: Color32) -> RichText {
    RichText::new(text)
        .font(font(Face::Mono, TypeRole::Secondary))
        .color(colour)
}

/// `checking` is `Some` only on the output side, where a stand-alone check
/// is possible.  `stopped` is a reading taken with the bridge stopped, so
/// it is not a live measurement.
pub(crate) fn driver_line(
    ui: &mut egui::Ui,
    actual: Option<&DriverActual>,
    idle: &str,
    stopped: bool,
    checking: Option<bool>,
) -> bool {
    let mut recheck = false;
    let colours = palette(ui.ctx());
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(&*t!("setup.driver.label"))
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
        );
        let (text, color, hover) = if let Some(actual) = actual {
            let color = match actual.tone {
                DriverTone::Good => colours.text,
                DriverTone::Notice => colours.text2,
            };
            let mut hover = if actual.notes.is_empty() {
                t!("setup.driver.exact").into_owned()
            } else {
                actual
                    .notes
                    .iter()
                    .map(|note| note.text())
                    .collect::<Vec<_>>()
                    .join("\n\n")
            };
            if stopped {
                hover = t!("setup.driver.stopped", detail = hover).into_owned();
            }
            if checking.is_some() {
                hover.push_str("\n\n");
                hover.push_str(&t!("setup.driver.recheck"));
            }
            let reading = format!("{} · {} smp", rate_label(actual.rate), actual.frames);
            (
                if stopped {
                    t!("setup.driver.last_check", reading = reading).into_owned()
                } else {
                    reading
                },
                color,
                hover,
            )
        } else {
            let hover = if stopped && checking.is_some() {
                t!("setup.driver.unchecked_hover").into_owned()
            } else {
                String::new()
            };
            (idle.to_owned(), colours.text2, hover)
        };
        let response = if checking == Some(false) {
            ui.scope(|ui| {
                tune_ghost_visuals(ui);
                ui.add(egui::Button::new(reading(text, color)).frame_when_inactive(false))
            })
            .inner
        } else {
            let sense = if checking.is_some() {
                Sense::click()
            } else {
                Sense::hover()
            };
            ui.add(egui::Label::new(reading(text, color)).sense(sense))
        };
        let response = if hover.is_empty() {
            response
        } else {
            response.on_hover_text(hover)
        };
        if checking == Some(false) && response.clicked() {
            recheck = true;
        }
        if checking == Some(true) {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(reading(&*t!("setup.driver.checking"), colours.text2));
            });
        }
    });
    recheck
}

use std::borrow::Cow;

use eframe::egui;
use egui::{Align, Layout, Rect, RichText};

use crate::app::screen::SetupSection;
use crate::app::settings::{BRIDGE_BUFFER_MS_MAX, BRIDGE_BUFFER_MS_MIN, DEFAULT_BRIDGE_BUFFER_MS};
use crate::app::{LogTone, RigWerkApp};
use crate::ui::pages::setup::{hint, panel};
use crate::ui::theme::palette;
use crate::ui::theme::{font, Face, TypeRole};
use crate::ui::widgets::{segmented, styled_slider, SliderStyle};
use rigwerk_audio::{BufferMode, EngineState};

impl RigWerkApp {
    pub(super) fn setup_clock(&mut self, ui: &mut egui::Ui, section: Option<SetupSection>) {
        let direct = self.engine_state() == EngineState::Running && self.snapshot.direct;
        let fill = match self.engine_state() {
            EngineState::Running => self.snapshot.ring_fill,
            EngineState::Preview => 0.38 + (ui.input(|input| input.time) as f32 * 0.8).sin() * 0.04,
            _ => 0.0,
        }
        .clamp(0.0, 1.0);
        let dropouts = if self.engine_state() == EngineState::Running {
            self.snapshot.dropouts
        } else {
            0
        };
        let drift = if self.engine_state() == EngineState::Running {
            format!("{:+.1} ppm", self.snapshot.drift_ppm)
        } else {
            "—".to_owned()
        };
        let title = t!("common.clock");
        panel(ui, &title, section, Some(SetupSection::Clock), |ui| {
            ui.horizontal(|ui| {
                hint(ui, &t!("common.drift"));
                ui.label(RichText::new(drift).color(palette(ui.ctx()).text));
            });
            ui.add_space(6.0);
            hint(ui, &t!("setup.clock.drift_correction"));
            ui.add_space(4.0);
            let mut index = usize::from(!self.drift);
            let on = t!("common.on");
            let off = t!("common.off");
            if segmented(ui, &mut index, &[&on, &off]).changed() {
                self.set_drift(index == 0);
                self.push_log(
                    if self.drift {
                        "Drift correction on."
                    } else {
                        "Drift correction off."
                    },
                    if self.drift {
                        LogTone::Green
                    } else {
                        LogTone::Amber
                    },
                );
            }
            ui.add_space(8.0);
            if direct {
                hint(ui, &t!("setup.clock.one_clock"));
            } else {
                hint(ui, &t!("common.bridge_buffer"));
                ui.add_space(4.0);
                let mut mode = self.bridge_buffer_mode;
                bridge_buffer_mode_picker(ui, &mut mode);
                if mode != self.bridge_buffer_mode {
                    self.set_bridge_buffer_mode(mode);
                    self.push_log(
                        match mode {
                            BufferMode::Auto => "Bridge buffer: Auto.".to_owned(),
                            BufferMode::Minimum => "Bridge buffer: Minimum.".to_owned(),
                            BufferMode::Fixed => {
                                format!("Bridge buffer: Fixed, {:.1} ms.", self.bridge_buffer_ms)
                            }
                        },
                        LogTone::Amber,
                    );
                }
                if self.bridge_buffer_mode == BufferMode::Fixed {
                    let mut ms = self.bridge_buffer_ms;
                    let response = fixed_bridge_buffer_size(ui, &mut ms);
                    if response.changed() {
                        self.set_bridge_buffer_ms(ms);
                    }
                    if response.drag_stopped() || (response.changed() && !response.dragged()) {
                        self.push_log(
                            format!("Bridge buffer fixed at {:.1} ms.", self.bridge_buffer_ms),
                            LogTone::Amber,
                        );
                    }
                }
                ui.add_space(6.0);
                hint(
                    ui,
                    &t!(
                        "setup.clock.fill",
                        fill = format!("{:.0}", fill * 100.0),
                        dropouts = dropout_text(dropouts)
                    ),
                );
            }
            if direct {
                ui.add_space(4.0);
                hint(ui, &dropout_text(dropouts));
            }
        });
    }
}

fn dropout_text(count: u64) -> String {
    match count {
        1 => t!("common.dropout_one").into_owned(),
        n => t!("common.dropout_other", count = n).into_owned(),
    }
}

fn bridge_buffer_choices() -> [(BufferMode, Cow<'static, str>, Cow<'static, str>); 3] {
    [
        (
            BufferMode::Auto,
            t!("common.auto"),
            t!("setup.clock.auto_hint"),
        ),
        (
            BufferMode::Minimum,
            t!("common.minimum"),
            t!("setup.clock.minimum_hint"),
        ),
        (
            BufferMode::Fixed,
            t!("common.fixed"),
            t!("setup.clock.fixed_hint"),
        ),
    ]
}

/// `widgets::segmented` measures each segment as its label plus 24 pt.
fn bridge_buffer_tab_row_width(ui: &egui::Ui) -> f32 {
    let text_font = font(Face::Sans, TypeRole::Control);
    bridge_buffer_choices()
        .iter()
        .map(|(_, label, _)| {
            ui.painter()
                .layout_no_wrap(label.to_string(), text_font.clone(), palette(ui.ctx()).text)
                .size()
                .x
                + 24.0
        })
        .sum()
}

/// What is left of the line after the readings is the width that matters.
fn bridge_buffer_modes_fit(ui: &egui::Ui) -> bool {
    bridge_buffer_tab_row_width(ui) <= ui.available_width()
}

/// A combo of the same three modes when the segmented control would clip
/// the last label.
fn bridge_buffer_mode_picker(ui: &mut egui::Ui, mode: &mut BufferMode) -> Rect {
    let choices = bridge_buffer_choices();
    if bridge_buffer_modes_fit(ui) {
        let mut index = choices
            .iter()
            .position(|(option, _, _)| *option == *mode)
            .unwrap_or(0);
        let labels: Vec<&str> = choices.iter().map(|(_, label, _)| label.as_ref()).collect();
        let response = segmented(ui, &mut index, &labels).on_hover_text(&*choices[index].2);
        *mode = choices[index].0;
        response.rect
    } else {
        let (_, label, hint) = choices
            .iter()
            .find(|(option, _, _)| *option == *mode)
            .cloned()
            .unwrap_or_else(|| choices[0].clone());
        let available = ui.available_width();
        egui::ComboBox::from_id_salt("bridge_buffer_mode")
            .width(available)
            .truncate()
            .selected_text(
                RichText::new(label)
                    .font(font(Face::Sans, TypeRole::Control))
                    .color(palette(ui.ctx()).accent_text),
            )
            .show_ui(ui, |ui| {
                for (option, label, hint) in &choices {
                    ui.selectable_value(mode, *option, label.as_ref())
                        .on_hover_text(hint.as_ref());
                }
            })
            .response
            .on_hover_text(hint)
            .rect
    }
}

/// The caller stores and applies the value.
fn fixed_bridge_buffer_size(ui: &mut egui::Ui, ms: &mut f32) -> egui::Response {
    let colours = palette(ui.ctx());
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(&*t!("common.size"))
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{ms:.1} ms"))
                    .font(font(Face::Mono, TypeRole::Secondary))
                    .color(colours.text),
            );
        });
    });
    styled_slider(
        ui,
        ms,
        BRIDGE_BUFFER_MS_MIN,
        BRIDGE_BUFFER_MS_MAX,
        0.5,
        SliderStyle::from(colours.accent).reset(DEFAULT_BRIDGE_BUFFER_MS),
    )
}

#[cfg(test)]
mod tests;

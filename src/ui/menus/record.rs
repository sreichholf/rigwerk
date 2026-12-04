use eframe::egui;
use egui::{CornerRadius, RichText, Stroke};

use crate::app::record::{dry_input_label, lost_samples_label, record_source};
use crate::app::RigWerkApp;
use crate::ui::theme::{font, palette, tune_button_visuals, tune_ghost_visuals, Face, TypeRole};
use rigwerk_audio::{EngineState, RecordPhase, RecordSource};

impl RigWerkApp {
    pub(crate) fn record_control(&mut self, ui: &mut egui::Ui) {
        let colours = palette(ui.ctx());
        let status = self.engine_recording_status();
        let recording = matches!(
            status.phase,
            RecordPhase::Recording | RecordPhase::Arming | RecordPhase::Finishing
        );
        let running = self.engine_state() == EngineState::Running || recording;
        let label = if recording {
            let elapsed = crate::app::record::format_elapsed(status.frames, status.rate);
            format!("Rec {elapsed}")
        } else {
            "Rec".to_owned()
        };
        let text = if recording {
            colours.error
        } else {
            colours.text
        };
        let button = ui
            .scope(|ui| {
                tune_button_visuals(ui, recording, egui::Color32::TRANSPARENT, text);
                // The on-face hover is accent.  A take in progress stays red.
                if recording {
                    let stroke = Stroke::new(1.0, colours.error);
                    let widgets = &mut ui.visuals_mut().widgets;
                    widgets.hovered.bg_stroke = stroke;
                    widgets.active.bg_stroke = stroke;
                }
                ui.add_enabled(
                    running,
                    egui::Button::new(
                        RichText::new(label)
                            .font(font(Face::Sans, TypeRole::Control))
                            .color(text),
                    )
                    .corner_radius(CornerRadius::same(4))
                    .min_size(egui::vec2(32.0, 32.0)),
                )
            })
            .inner
            .on_hover_text(if recording {
                "Stop and close the take."
            } else if running {
                "Record what the clock output is playing."
            } else {
                "Start the bridge to record."
            });
        if button.clicked() {
            if recording {
                self.stop_recording();
            } else {
                self.start_recording();
            }
        }
        let arrow = ui
            .scope(|ui| {
                tune_ghost_visuals(ui);
                ui.add(
                    egui::Button::new(
                        RichText::new("▾")
                            .font(font(Face::Sans, TypeRole::Control))
                            .color(colours.text2),
                    )
                    .frame_when_inactive(false)
                    .min_size(egui::vec2(22.0, 32.0)),
                )
            })
            .inner
            .on_hover_text("What the take records");
        egui::Popup::menu(&arrow)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_min_width(280.0);
                self.record_menu(ui, &status);
            });
    }

    fn record_menu(&mut self, ui: &mut egui::Ui, status: &rigwerk_audio::RecordStatus) {
        let colours = palette(ui.ctx());
        ui.label(
            RichText::new(self.record_source_line())
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text2),
        );
        if status.overruns > 0 {
            ui.label(
                RichText::new(lost_samples_label(status.overruns))
                    .font(font(Face::Mono, TypeRole::Secondary))
                    .color(colours.error_text),
            );
        }
        let mut with_click = self.record_click;
        if ui
            .checkbox(&mut with_click, "Record the metronome and test clicks")
            .on_hover_text("Applies right away, including during a take.")
            .changed()
        {
            self.set_record_click(with_click);
        }
        let mut dry = self.record_dry;
        if ui
            .checkbox(&mut dry, "Also record the dry input")
            .on_hover_text(
                "Writes the input before any path beside the take.  Applies from the next take.",
            )
            .changed()
        {
            self.set_record_dry(dry);
        }
        if self.record_dry {
            ui.label(
                RichText::new(dry_input_label(self.dry_input()))
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.text2),
            );
        }
        let paths = [
            (status.path.as_ref(), "Copy path"),
            (status.dry_path.as_ref(), "Copy dry path"),
        ];
        for (path, copy) in paths {
            let Some(path) = path else {
                continue;
            };
            ui.add(
                egui::Label::new(
                    RichText::new(path)
                        .font(font(Face::Mono, TypeRole::Secondary))
                        .color(colours.text2),
                )
                .selectable(true),
            );
            if ui
                .button(
                    RichText::new(copy)
                        .font(font(Face::Sans, TypeRole::Control))
                        .color(colours.text),
                )
                .clicked()
            {
                ui.ctx().copy_text(path.clone());
            }
        }
        let finished = !matches!(
            status.phase,
            RecordPhase::Recording | RecordPhase::Arming | RecordPhase::Finishing
        );
        if finished
            && self.reamp_take_path().is_some()
            && ui
                .button(
                    RichText::new("Reamp this take")
                        .font(font(Face::Sans, TypeRole::Control))
                        .color(colours.text),
                )
                .on_hover_text(
                    "Loads the dry take on the file input at 0:00.  Rec then starts it with the take.",
                )
                .clicked()
        {
            self.reamp_take();
            ui.close();
        }
    }

    fn record_source_line(&self) -> String {
        match record_source(&self.extra_outputs) {
            RecordSource::Clock => "Records the clock output.".to_owned(),
            RecordSource::ExtraOutput(index) => {
                let name = self
                    .extra_outputs
                    .get(index)
                    .map(|extra| {
                        if extra.name.is_empty() {
                            extra.id.clone()
                        } else {
                            extra.name.clone()
                        }
                    })
                    .unwrap_or_else(|| "virtual output".to_owned());
                format!("Records the virtual output ({name}).")
            }
        }
    }
}

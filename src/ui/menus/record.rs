use eframe::egui;
use egui::{CornerRadius, RichText};

use crate::app::record::{dry_input_label, lost_samples_label, record_source, take_label};
use crate::app::RigWerkApp;
use crate::ui::theme::{
    font, palette, tune_ghost_toggle, tune_ghost_visuals, with_alpha, Face, TypeRole,
};
use crate::ui::widgets::{disabled_reason, row_info};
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
        let label = take_label(&status);
        // A failed take is shown until the next one; a stopped bridge
        // says why the button is off instead.
        let failed = running && !recording && status.error.is_some();
        let text = if recording || failed {
            colours.error
        } else {
            colours.text
        };
        let button = ui
            .scope(|ui| {
                tune_ghost_toggle(ui, recording, with_alpha(colours.error, 26), colours.error);
                ui.add_enabled(
                    running,
                    egui::Button::new(
                        RichText::new(label)
                            .font(font(Face::Sans, TypeRole::Control))
                            .color(text),
                    )
                    .corner_radius(CornerRadius::same(4))
                    .min_size(egui::vec2(32.0, 32.0))
                    .frame_when_inactive(recording),
                )
            })
            .inner;
        let reason = if recording {
            t!("menus.record.stop_hover").to_string()
        } else if !running {
            t!("menus.record.start_hover").to_string()
        } else if let Some(error) = &status.error {
            error.clone()
        } else {
            t!("menus.record.record_hover").to_string()
        };
        let button = disabled_reason(button, &reason);
        if button.clicked() {
            if recording {
                self.stop_recording();
            } else {
                self.start_recording();
            }
        }
        let source_hover = t!("menus.record.source_hover").to_string();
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
            .on_hover_text(&source_hover);
        row_info(&arrow, egui::Role::Button, true, source_hover, None, None);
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
        if let Some(error) = &status.error {
            ui.label(
                RichText::new(error)
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.error_text),
            );
        }
        if status.overruns > 0 {
            ui.label(
                RichText::new(lost_samples_label(status.overruns))
                    .font(font(Face::Mono, TypeRole::Secondary))
                    .color(colours.error_text),
            );
        }
        let mut with_click = self.record_click;
        if ui
            .checkbox(&mut with_click, t!("menus.record.click").to_string())
            .on_hover_text(t!("menus.record.click_hover").to_string())
            .changed()
        {
            self.set_record_click(with_click);
        }
        let mut dry = self.record_dry;
        if ui
            .checkbox(&mut dry, t!("menus.record.dry").to_string())
            .on_hover_text(t!("menus.record.dry_hover").to_string())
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
            (
                status.path.as_ref(),
                t!("menus.record.copy_path").to_string(),
            ),
            (
                status.dry_path.as_ref(),
                t!("menus.record.copy_dry_path").to_string(),
            ),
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
                    RichText::new(t!("menus.record.reamp"))
                        .font(font(Face::Sans, TypeRole::Control))
                        .color(colours.text),
                )
                .on_hover_text(t!("menus.record.reamp_hover").to_string())
                .clicked()
        {
            self.reamp_take();
            ui.close();
        }
    }

    fn record_source_line(&self) -> String {
        match record_source(&self.extra_outputs) {
            RecordSource::Clock => t!("menus.record.source_clock").to_string(),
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
                    .unwrap_or_else(|| t!("menus.record.virtual_output").to_string());
                t!("menus.record.source_extra", name = name).to_string()
            }
        }
    }
}

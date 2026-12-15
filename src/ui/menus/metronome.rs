use eframe::egui;
use egui::{CornerRadius, RichText};

use crate::app::RigWerkApp;
use crate::ui::theme::{font, palette, tune_ghost_toggle, tune_ghost_visuals, Face, TypeRole};
use crate::ui::widgets::{format_db, row_info, styled_slider, SliderStyle};
use rigwerk_audio::{
    CLICK_LEVEL_DEFAULT_DB, CLICK_LEVEL_MAX_DB, CLICK_LEVEL_MIN_DB, CLICK_RHYTHMS,
    METRONOME_BPM_DEFAULT, METRONOME_BPM_MAX, METRONOME_BPM_MIN,
};

impl RigWerkApp {
    /// Tempo and rhythm, and the beat while it runs when the bar has room.
    pub(crate) fn metronome_label(&self, show_beat: bool) -> String {
        let beat = self.snapshot.metronome_beat;
        if show_beat && self.metronome_running && beat > 0 {
            format!(
                "{:.0} {} · {beat}",
                self.metronome_bpm,
                self.metronome_rhythm.label()
            )
        } else {
            format!(
                "{:.0} {}",
                self.metronome_bpm,
                self.metronome_rhythm.label()
            )
        }
    }

    pub(crate) fn metronome_control(&mut self, ui: &mut egui::Ui, show_beat: bool) {
        let colours = palette(ui.ctx());
        let running = self.metronome_running;
        let beat = self.snapshot.metronome_beat;
        let label = self.metronome_label(show_beat);
        let beat_colour = if running && beat == 1 {
            colours.accent_text
        } else if running {
            colours.text
        } else {
            colours.text2
        };
        let button = ui
            .scope(|ui| {
                tune_ghost_toggle(ui, running, colours.accent_bg, colours.accent);
                ui.add(
                    egui::Button::new(
                        RichText::new(label)
                            .font(font(Face::Sans, TypeRole::Control))
                            .color(beat_colour),
                    )
                    .corner_radius(CornerRadius::same(4))
                    .min_size(egui::vec2(32.0, 32.0))
                    .frame_when_inactive(running),
                )
            })
            .inner
            .on_hover_text(if running {
                t!("menus.metronome.stop_hover").to_string()
            } else {
                t!("menus.metronome.start_hover").to_string()
            });
        if button.clicked() {
            self.set_metronome_running(!running);
        }
        let menu_hover = t!("menus.metronome.menu_hover").to_string();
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
            .on_hover_text(&menu_hover);
        row_info(&arrow, egui::Role::Button, true, menu_hover, None, None);
        egui::Popup::menu(&arrow)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_min_width(240.0);
                self.metronome_menu(ui);
            });
    }

    fn metronome_menu(&mut self, ui: &mut egui::Ui) {
        let colours = palette(ui.ctx());
        let mut bpm = self.metronome_bpm;
        let tempo = t!("menus.metronome.tempo");
        ui.label(
            RichText::new(tempo.clone())
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
        );
        let response = styled_slider(
            ui,
            &mut bpm,
            METRONOME_BPM_MIN,
            METRONOME_BPM_MAX,
            0.0,
            SliderStyle::named(colours.accent, tempo)
                .format(|value| {
                    if value.fract().abs() < 0.05 {
                        format!("{value:.0} BPM")
                    } else {
                        format!("{value:.1} BPM")
                    }
                })
                .unit(" BPM")
                .width(200.0)
                .editable()
                .reset(METRONOME_BPM_DEFAULT),
        );
        if response.changed() {
            self.set_metronome_bpm(bpm);
        }
        ui.label(
            RichText::new(t!("menus.metronome.rhythm"))
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
        );
        ui.horizontal_wrapped(|ui| {
            for rhythm in CLICK_RHYTHMS {
                let on = self.metronome_rhythm == rhythm;
                if ui
                    .selectable_label(on, rhythm.label())
                    .on_hover_text(
                        t!("menus.metronome.rhythm_hover", rhythm = rhythm.label()).to_string(),
                    )
                    .clicked()
                {
                    self.set_metronome_rhythm(rhythm);
                }
            }
        });
        let mut level = self.metronome_level_db;
        ui.label(
            RichText::new(t!("common.level"))
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
        );
        let response = styled_slider(
            ui,
            &mut level,
            CLICK_LEVEL_MIN_DB,
            CLICK_LEVEL_MAX_DB,
            0.0,
            SliderStyle::named(colours.accent, t!("menus.metronome.click_level"))
                .format(|value| format_db(value, 1))
                .unit(" dB")
                .width(200.0)
                .editable()
                .reset(CLICK_LEVEL_DEFAULT_DB),
        );
        if response.changed() {
            self.set_metronome_level_db(level);
        }
    }
}

#[cfg(test)]
mod tests;

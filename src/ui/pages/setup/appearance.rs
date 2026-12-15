use eframe::egui;
use egui::RichText;

use crate::app::appearance::{ThemeChoice, UI_SIZE_DEFAULT, UI_SIZE_MAX, UI_SIZE_MIN};
use crate::app::language;
use crate::app::settings::EffectOpen;
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::pages::setup::{hint, panel};
use crate::ui::theme::{font, palette, TypeRole};
use crate::ui::widgets::{segmented, styled_slider, SliderStyle, TextField};

impl RigWerkApp {
    pub(super) fn setup_start(&mut self, ui: &mut egui::Ui) {
        panel(ui, &t!("setup.start.title"), None, None, |ui| {
            let colours = palette(ui.ctx());
            let mut start = self.auto_start_bridge;
            if ui
                .checkbox(
                    &mut start,
                    RichText::new(&*t!("setup.start.auto"))
                        .font(font(Face::Sans, TypeRole::Body))
                        .color(colours.text),
                )
                .changed()
            {
                self.auto_start_bridge = start;
            }
        });
    }

    pub(super) fn setup_appearance(&mut self, ui: &mut egui::Ui) {
        panel(ui, &t!("setup.appearance.title"), None, None, |ui| {
            let colours = palette(ui.ctx());
            hint(ui, &t!("setup.appearance.theme"));
            ui.add_space(4.0);
            let mut theme = match self.theme {
                ThemeChoice::System => 0,
                ThemeChoice::Dark => 1,
                ThemeChoice::Light => 2,
            };
            let system = t!("common.system");
            let dark = t!("setup.appearance.theme_dark");
            let light = t!("setup.appearance.theme_light");
            if segmented(ui, &mut theme, &[&system, &dark, &light]).changed() {
                let choice = match theme {
                    1 => ThemeChoice::Dark,
                    2 => ThemeChoice::Light,
                    _ => ThemeChoice::System,
                };
                self.set_theme(ui.ctx(), choice);
            }
            hint(ui, &t!("setup.appearance.theme_hint"));
            ui.add_space(8.0);
            hint(ui, &t!("setup.appearance.language"));
            ui.add_space(4.0);
            let mut choice = language::LOCALES
                .iter()
                .position(|locale| *locale == self.language)
                .unwrap_or(0);
            if segmented(
                ui,
                &mut choice,
                &language::LOCALES.map(language::native_name),
            )
            .changed()
            {
                self.set_language(language::LOCALES[choice]);
            }
            ui.add_space(8.0);
            hint(ui, &t!("common.size"));
            ui.add_space(4.0);
            let mut percent = (self.ui_size * 100.0).round();
            let response = styled_slider(
                ui,
                &mut percent,
                (UI_SIZE_MIN * 100.0).round(),
                (UI_SIZE_MAX * 100.0).round(),
                0.0,
                SliderStyle::named(colours.accent, &*t!("common.size"))
                    .format(|value| {
                        if value.fract().abs() < 0.05 {
                            format!("{value:.0} %")
                        } else {
                            format!("{value:.1} %")
                        }
                    })
                    .unit(" %")
                    .editable()
                    .reset(UI_SIZE_DEFAULT * 100.0),
            );
            if response.changed() {
                self.set_ui_size(ui.ctx(), percent / 100.0);
            }
        });
    }

    pub(super) fn setup_effects(&mut self, ui: &mut egui::Ui) {
        panel(ui, &t!("common.effects"), None, None, |ui| {
            hint(ui, &t!("setup.effects.double_click"));
            ui.add_space(4.0);
            let mut index = match self.effect_double_click {
                EffectOpen::Editor => 0,
                EffectOpen::Controls => 1,
            };
            let editor = t!("common.editor");
            let controls = t!("common.controls");
            if segmented(ui, &mut index, &[&editor, &controls]).changed() {
                self.effect_double_click = if index == 0 {
                    EffectOpen::Editor
                } else {
                    EffectOpen::Controls
                };
            }
            ui.add_space(8.0);
            hint(ui, &t!("setup.effects.plugin_folders"));
            for folder in crate::app::plugins::plugin_scan_folders() {
                hint(ui, &folder);
            }
            ui.add_space(6.0);
            let colours = palette(ui.ctx());
            let scanning = self.plugin_browser.scanning;
            let label = if scanning {
                t!("common.scanning")
            } else {
                t!("setup.effects.rescan")
            };
            if ui
                .add_enabled(
                    !scanning,
                    egui::Button::new(
                        RichText::new(label)
                            .font(font(Face::Sans, TypeRole::Control))
                            .color(colours.text),
                    ),
                )
                .clicked()
            {
                self.begin_plugin_scan();
            }
        });
    }

    pub(super) fn setup_recordings(&mut self, ui: &mut egui::Ui) {
        panel(ui, &t!("setup.recordings.title"), None, None, |ui| {
            hint(ui, &t!("setup.recordings.folder"));
            ui.add_space(4.0);
            let mut folder = self.record_folder.clone();
            if TextField::new(&mut folder, &t!("setup.recordings.folder_field"))
                .show(ui)
                .changed()
            {
                self.set_record_folder(folder);
            }
        });
    }
}

#[cfg(test)]
mod tests;

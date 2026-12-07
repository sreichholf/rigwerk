use eframe::egui;
use egui::RichText;

use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::pages::setup::panel;
use crate::ui::theme::{font, palette, TypeRole};

impl RigWerkApp {
    pub(super) fn setup_help(&mut self, ui: &mut egui::Ui) {
        let windows = cfg!(target_os = "windows");
        let intro = t!(
            "setup.help.intro",
            os = self.devices.inventory.os.to_uppercase(),
            backend = self.devices.inventory.low_latency_label.as_str()
        );
        panel(ui, &t!("setup.help.title"), None, None, |ui| {
            let colours = palette(ui.ctx());
            section(ui, &t!("setup.help.one_app"), &intro);
            let choose_input = if windows {
                t!("setup.help.choose_input_windows")
            } else {
                t!("setup.help.choose_input_linux")
            };
            section(ui, &t!("setup.help.choose_input"), &choose_input);
            section(
                ui,
                &t!("setup.help.choose_output"),
                &t!("setup.help.choose_output_body"),
            );
            section(
                ui,
                &t!("setup.help.start_bridge"),
                &t!("setup.help.start_bridge_body"),
            );
            if windows {
                section(
                    ui,
                    &t!("setup.help.windows"),
                    &t!("setup.help.windows_body"),
                );
                section(ui, &t!("common.latency"), &t!("setup.help.latency_windows"));
                section(
                    ui,
                    &t!("setup.help.windows_devices"),
                    &t!("setup.help.windows_devices_body"),
                );
            } else {
                section(ui, &t!("setup.help.linux"), &t!("setup.help.linux_body"));
                section(ui, &t!("common.latency"), &t!("setup.help.latency_linux"));
                section(
                    ui,
                    &t!("setup.help.linux_devices"),
                    &t!("setup.help.linux_devices_body"),
                );
            }
            ui.add_space(8.0);
            if ui
                .button(
                    RichText::new(&*t!("setup.help.about"))
                        .font(font(Face::Sans, TypeRole::Control))
                        .color(colours.accent_text),
                )
                .clicked()
            {
                self.open_about();
            }
        });
    }
}

fn section(ui: &mut egui::Ui, title: &str, body: &str) {
    let colours = palette(ui.ctx());
    egui::CollapsingHeader::new(
        RichText::new(title)
            .font(font(Face::Sans, TypeRole::Control))
            .color(colours.text),
    )
    .default_open(false)
    .show(ui, |ui| {
        ui.label(
            RichText::new(body)
                .font(font(Face::Sans, TypeRole::Body))
                .color(colours.text2),
        );
    });
}

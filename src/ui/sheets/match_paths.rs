//! The Match paths sheet.  Nothing is written until Apply.

use std::borrow::Cow;

use eframe::egui;
use egui::{Align, Layout, RichText, Vec2};

use crate::app::match_paths::{
    MatchPathReason, MATCH_PATHS_SECONDS, MATCH_PATHS_TARGET_DEFAULT_LUFS,
};
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, tune_button_visuals, Palette, TypeRole};
use crate::ui::widgets::{
    disabled_reason, format_db, heading, row_info, segmented, styled_slider, OutlineButton,
    SliderStyle,
};
use rigwerk_audio::{LOUDNESS_TARGET_MAX_LUFS, LOUDNESS_TARGET_MIN_LUFS, SILENCE_LUFS};

const COLUMN_GAP: f32 = 24.0;
const MIN_TWO_COLUMNS_W: f32 = 760.0;

impl RigWerkApp {
    pub(crate) fn match_paths_sheet(&mut self, ui: &mut egui::Ui) {
        let colours = palette(ui.ctx());
        ui.label(
            RichText::new(t!("sheets.match_paths.intro"))
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
        );
        ui.add_space(12.0);
        let width = ui.available_width();
        if width >= MIN_TWO_COLUMNS_W {
            let column = (width - COLUMN_GAP) / 2.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = COLUMN_GAP;
                ui.allocate_ui_with_layout(
                    Vec2::new(column, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(column);
                        self.match_reference(ui, colours);
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(column, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(column);
                        self.match_results(ui, colours);
                    },
                );
            });
        } else {
            self.match_reference(ui, colours);
            ui.add_space(12.0);
            self.match_results(ui, colours);
        }
    }

    fn match_reference(&mut self, ui: &mut egui::Ui, colours: &Palette) {
        heading(ui, &t!("sheets.match_paths.reference"), colours);
        let mut choice = usize::from(self.match_paths_reference.is_some());
        let target = t!("common.target");
        let a_path = t!("sheets.match_paths.a_path");
        let response = segmented(ui, &mut choice, &[&target, &a_path]);
        if response.changed() {
            let reference = if choice == 0 {
                None
            } else {
                self.match_paths_reference
                    .or_else(|| self.path_slots().first().copied())
            };
            self.set_match_reference(reference);
        }
        ui.add_space(8.0);
        if let Some(reference) = self.match_paths_reference {
            let slots = self.path_slots();
            let mut selected: Option<usize> = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for slot in slots {
                    let name = self.paths[slot]
                        .as_ref()
                        .map_or_else(String::new, |path| path.name.clone());
                    let mut on = slot == reference;
                    if crate::ui::widgets::chip(ui, &mut on, &name)
                        .on_hover_text(t!("sheets.match_paths.reference_hint"))
                        .changed()
                        && on
                    {
                        selected = Some(slot);
                    }
                }
            });
            if let Some(slot) = selected {
                if self.match_paths_reference != Some(slot) {
                    self.set_match_reference(Some(slot));
                }
            }
            ui.label(
                RichText::new(t!("sheets.match_paths.reference_keeps"))
                    .font(font(Face::Sans, TypeRole::GridHeader))
                    .color(colours.text3),
            );
        } else {
            let mut target = self.match_paths.target_lufs;
            let changed = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let slider_w = (ui.available_width() - 80.0 - 8.0).max(80.0);
                    let reading = format!("{target:.1} LUFS");
                    let changed = styled_slider(
                        ui,
                        &mut target,
                        LOUDNESS_TARGET_MIN_LUFS,
                        LOUDNESS_TARGET_MAX_LUFS,
                        0.5,
                        SliderStyle::named(
                            colours.accent,
                            t!("sheets.match_paths.reference_loudness"),
                        )
                        .value(reading)
                        .width(slider_w)
                        .reset(MATCH_PATHS_TARGET_DEFAULT_LUFS),
                    )
                    .on_hover_text(t!("sheets.match_paths.target_hint"))
                    .changed();
                    ui.label(
                        RichText::new(format!("{target:.1} LUFS"))
                            .font(font(Face::Mono, TypeRole::Secondary))
                            .color(colours.text),
                    );
                    changed
                })
                .inner;
            if changed {
                self.set_match_target(target);
            }
            ui.label(
                RichText::new(t!("sheets.match_paths.target_default"))
                    .font(font(Face::Sans, TypeRole::GridHeader))
                    .color(colours.text3),
            );
        }

        ui.add_space(12.0);
        heading(ui, &t!("common.measure"), colours);
        let measure_label = if self.match_paths_result.is_some() {
            t!("sheets.match_paths.measure_again")
        } else {
            t!("common.measure")
        };
        if self.is_matching_paths() {
            ui.label(
                RichText::new(t!(
                    "sheets.match_paths.measuring",
                    seconds = format!("{:.0}", MATCH_PATHS_SECONDS)
                ))
                .font(font(Face::SansMedium, TypeRole::Body))
                .color(colours.warn),
            );
            let progress = self.match_paths_progress();
            ui.add(
                egui::ProgressBar::new(progress)
                    .desired_width(ui.available_width().min(260.0))
                    .fill(colours.warn),
            );
        } else if OutlineButton::new(&measure_label)
            .show(ui)
            .on_hover_text(t!("sheets.match_paths.measure_hint"))
            .clicked()
        {
            self.start_match_paths();
        }
        ui.label(
            RichText::new(t!("sheets.match_paths.measure_note"))
                .font(font(Face::Sans, TypeRole::GridHeader))
                .color(colours.text3),
        );
    }

    fn match_results(&mut self, ui: &mut egui::Ui, colours: &Palette) {
        heading(ui, &t!("sheets.match_paths.paths"), colours);
        let (status, ink) = if self.is_matching_paths() {
            (t!("sheets.match_paths.status_measuring"), colours.warn)
        } else if let Some(status) = self.match_paths_status.as_deref() {
            let ink = if self.match_paths_result.is_some() {
                colours.accent_text
            } else {
                colours.warn
            };
            (Cow::Borrowed(status), ink)
        } else if self.match_paths_result.is_none() {
            (t!("sheets.match_paths.status_first"), colours.text2)
        } else {
            (t!("sheets.match_paths.status_apply"), colours.text2)
        };
        ui.label(
            RichText::new(status)
                .font(font(Face::SansMedium, TypeRole::Body))
                .color(ink),
        );
        let Some(result) = self.match_paths_result.clone() else {
            ui.label(
                RichText::new(t!("sheets.match_paths.empty"))
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.text3),
            );
            return;
        };
        if self.match_paths_ticks.len() != result.rows.len() {
            self.match_paths_ticks = result.rows.iter().map(|row| row.ticked).collect();
        }
        let mut can_apply = false;
        egui::Grid::new("match_paths_results")
            .spacing(Vec2::new(10.0, 4.0))
            .show(ui, |ui| {
                let headers = [
                    String::new(),
                    String::new(),
                    t!("common.path").to_string(),
                    t!("sheets.match_paths.header_measured").to_string(),
                    t!("sheets.match_paths.header_now").to_string(),
                    t!("sheets.match_paths.header_new").to_string(),
                    t!("sheets.match_paths.header_change").to_string(),
                ];
                for label in headers {
                    ui.label(
                        RichText::new(label)
                            .font(font(Face::Mono, TypeRole::GridHeader))
                            .color(colours.text3),
                    );
                }
                ui.end_row();
                for (index, row) in result.rows.iter().enumerate() {
                    let tickable = row.reason.is_none_or(MatchPathReason::blocks_apply);
                    let mut ticked = self
                        .match_paths_ticks
                        .get(index)
                        .copied()
                        .unwrap_or(row.ticked);
                    let response =
                        ui.add_enabled(tickable, egui::Checkbox::without_text(&mut ticked));
                    let name = self.paths[row.slot].as_ref().map_or_else(
                        || {
                            t!("sheets.match_paths.path_fallback", number = row.slot + 1)
                                .to_string()
                        },
                        |path| path.name.clone(),
                    );
                    row_info(
                        &response,
                        egui::Role::CheckBox,
                        tickable,
                        t!("sheets.match_paths.match_name", path = name),
                        Some(ticked),
                        None,
                    );
                    if let Some(entry) = self.match_paths_ticks.get_mut(index) {
                        *entry = ticked;
                    }
                    let is_reference = result.reference_path == Some(row.slot);
                    let changed = row.change_db.abs() >= 0.05;
                    if ticked && tickable && changed {
                        can_apply = true;
                    }
                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                    ui.painter().circle_filled(
                        dot.center(),
                        4.0,
                        colours.path[self.paths[row.slot].as_ref().map_or(0, |path| path.colour)
                            as usize
                            % colours.path.len()],
                    );
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&name)
                                .font(font(Face::Sans, TypeRole::Body))
                                .color(colours.text2),
                        );
                        if is_reference {
                            ui.label(
                                RichText::new(t!("sheets.match_paths.reference_tag"))
                                    .font(font(Face::Sans, TypeRole::GridHeader))
                                    .color(colours.text3),
                            );
                        } else if let Some(reason) = row.reason {
                            ui.label(
                                RichText::new(reason.label())
                                    .font(font(Face::Sans, TypeRole::GridHeader))
                                    .color(if tickable {
                                        colours.text3
                                    } else {
                                        colours.warn
                                    }),
                            );
                        }
                    });
                    ui.label(
                        RichText::new(measured_label(row.measured_lufs))
                            .font(font(Face::Mono, TypeRole::Secondary))
                            .color(colours.text),
                    );
                    ui.label(
                        RichText::new(format_db(row.current_db, 1))
                            .font(font(Face::Mono, TypeRole::Secondary))
                            .color(colours.text2),
                    );
                    ui.label(
                        RichText::new(format_db(row.new_db, 1))
                            .font(font(Face::Mono, TypeRole::Secondary))
                            .color(if ticked && changed {
                                colours.accent_text
                            } else {
                                colours.text2
                            }),
                    );
                    let change = if is_reference {
                        "—".to_owned()
                    } else {
                        format_db(row.change_db, 1)
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(change)
                                .font(font(Face::Mono, TypeRole::Secondary))
                                .color(if is_reference {
                                    colours.text3
                                } else if ticked && changed {
                                    colours.accent_text
                                } else {
                                    colours.text
                                }),
                        );
                        if row.clamped {
                            ui.label(
                                RichText::new(t!("sheets.match_paths.limit"))
                                    .font(font(Face::Mono, TypeRole::GridHeader))
                                    .color(colours.warn),
                            );
                        }
                    });
                    ui.end_row();
                }
            });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let apply = accent_button(ui, &t!("sheets.match_paths.apply"), can_apply);
            let apply = if can_apply {
                apply.on_hover_text(t!("sheets.match_paths.apply_hint"))
            } else {
                disabled_reason(apply, &t!("sheets.match_paths.apply_disabled"))
            };
            if apply.clicked() {
                let ticks = self.match_paths_ticks.clone();
                self.apply_match_paths(&ticks);
            }
            if OutlineButton::new(&t!("common.cancel"))
                .show(ui)
                .on_hover_text(t!("sheets.match_paths.cancel_hint"))
                .clicked()
            {
                self.cancel_match_paths();
                self.close_sheet();
            }
        });
        ui.label(
            RichText::new(t!("sheets.match_paths.hint"))
                .font(font(Face::Sans, TypeRole::GridHeader))
                .color(colours.text3),
        );
    }
}

fn accent_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> egui::Response {
    let colours = palette(ui.ctx());
    let text_font = font(Face::SansMedium, TypeRole::Body);
    let ink = if enabled {
        colours.accent_text
    } else {
        colours.text3
    };
    let response = ui
        .scope(|ui| {
            tune_button_visuals(ui, enabled, colours.slot, ink);
            ui.add_enabled(
                enabled,
                egui::Button::new(RichText::new(label).font(text_font).color(ink))
                    .min_size(Vec2::new(80.0, 28.0)),
            )
        })
        .inner;
    row_info(&response, egui::Role::Button, enabled, label, None, None);
    response
}

fn measured_label(lufs: f32) -> String {
    if lufs > SILENCE_LUFS {
        format!("{lufs:.1} LUFS")
    } else {
        "—".to_owned()
    }
}

#[cfg(test)]
mod tests;

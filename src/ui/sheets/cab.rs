//! The cabinet sheet.  It does not call the engine.  The frame's mix push
//! carries the controls, and a cut or a polarity change is rebaked by
//! `sync_cab_files`.

use eframe::egui;
use egui::{Align, Layout, RichText};

use super::catalog::{catalog_columns, catalog_empty_note, CatalogPick, CatalogRow};
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, TypeRole};
use crate::ui::widgets::{
    format_db, row_info, segmented, styled_slider, OutlineButton, SliderStyle, TextField, CONTROL_H,
};
use rigwerk_audio::cab::cab_note;
use rigwerk_audio::{
    CabControls, CabNote, CAB_MAX_HIGH_CUT_HZ, CAB_MAX_LEVEL_DB, CAB_MAX_LOW_CUT_HZ,
    CAB_MIN_LEVEL_DB,
};

fn hz_label(hz: f32) -> String {
    if hz <= 0.0 {
        t!("common.off").into_owned()
    } else {
        format!("{hz:.0} Hz")
    }
}

impl RigWerkApp {
    pub(crate) fn cab_sheet(&mut self, ui: &mut egui::Ui, path: usize) {
        let edit_id = ui.make_persistent_id("cab-impulses-folder");
        let draft_id = ui.make_persistent_id("cab-impulses-folder-draft");
        let editing = ui.memory(|memory| memory.has_focus(edit_id));
        // A half-typed path is not a folder yet.  Scanning it would trim
        // the space the field is holding.
        if self.cab_rescan || (!editing && self.cab_catalog.folder != self.cab_folder) {
            self.rescan_cab_folder();
            ui.data_mut(|data| data.remove::<String>(draft_id));
        }
        let Some(signal) = self.paths.get(path).and_then(Option::as_ref) else {
            return;
        };
        let current = signal.mix.cab;
        let file = signal.cab_file.clone();
        let error = signal.cab_error.clone();
        let gear = signal.last_nam_gear();
        let ir_active = current.enabled
            && error.is_none()
            && !file.trim().is_empty()
            && !signal.cab_name.is_empty();
        let colours = palette(ui.ctx());
        let mut cab: CabControls = current;
        let mut chosen = None;

        ui.label(
            RichText::new(&*t!("sheets.cab.intro"))
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
        );
        ui.add_space(8.0);

        let mut external_change = false;
        if let Some(folder) = super::nam::dropped_folder(ui) {
            self.set_cab_folder(folder);
            self.rescan_cab_folder();
            external_change = true;
        }
        let was_focused = ui.memory(|memory| memory.has_focus(edit_id));
        let escape = ui.input(|input| input.key_pressed(egui::Key::Escape));
        let nothing_focused = ui.memory(|memory| memory.focused().is_none());
        let window_focused = ui.input(|input| input.focused);
        let chord_down = super::nam::folder_paste_down(ui);
        let (paste_now, paste_held) = crate::app::nam::paste_chord_edge(
            window_focused && (was_focused || nothing_focused),
            chord_down,
            self.cab_paste_down,
        );
        self.cab_paste_down = paste_held;
        let text_inserts = was_focused && super::nam::paste_text_queued(ui);
        if paste_now && !text_inserts {
            external_change |= self.paste_cab_folder();
        }
        let mut folder = if external_change {
            self.cab_folder.clone()
        } else {
            ui.data(|data| data.get_temp::<String>(draft_id))
                .unwrap_or_else(|| self.cab_folder.clone())
        };
        let previous_draft = folder.clone();
        let mut paste_clicked = false;
        let mut browse_clicked = false;
        let mut changed = false;
        let mut commit = false;
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_H);
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if OutlineButton::new(&t!("common.browse"))
                    .show(ui)
                    .on_hover_text(&*t!("common.open_a_folder_window"))
                    .clicked()
                {
                    browse_clicked = true;
                }
                if OutlineButton::new(&t!("common.paste"))
                    .show(ui)
                    .on_hover_text(&*t!("common.paste_a_path_or_a_folder_copied_in_explorer"))
                    .clicked()
                {
                    paste_clicked = true;
                }
                let response = TextField::new(&mut folder, &t!("sheets.cab.folder"))
                    .hint(&t!("common.path_to_a_folder"))
                    .id(edit_id)
                    .show(ui)
                    .on_hover_text(&*t!(
                        "common.type_a_path_or_press_ctrl_v_a_copied_folder_works_too"
                    ));
                response.context_menu(|ui| {
                    if ui.button(&*t!("common.paste")).clicked() {
                        paste_clicked = true;
                        ui.close();
                    }
                });
                changed = response.changed();
                commit = response.lost_focus();
            });
        });
        if commit {
            if escape {
                folder = self.cab_folder.clone();
            } else {
                self.apply_typed_cab_folder(&previous_draft, folder.clone(), true);
                folder = self.cab_folder.clone();
            }
        } else if changed && crate::app::nam::looks_pasted(&previous_draft, &folder) {
            self.apply_typed_cab_folder(&previous_draft, folder.clone(), false);
            folder = self.cab_folder.clone();
        }
        if escape && (was_focused || commit) {
            // The field took Escape to drop its draft; the sheet stays open.
            ui.input_mut(|input| {
                input.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
            });
        }
        if paste_clicked {
            self.paste_cab_folder();
            folder = self.cab_folder.clone();
        }
        if browse_clicked {
            self.browse_cab_folder();
            folder = self.cab_folder.clone();
        }
        ui.data_mut(|data| data.insert_temp(draft_id, folder));

        let entries = self.cab_catalog.entries.clone();
        ui.add_space(8.0);
        let rows: Vec<CatalogRow<'_>> = entries
            .iter()
            .map(|entry| CatalogRow {
                name: entry.name.as_str(),
                key: entry.path.as_str(),
                selected: entry.path == file,
                detail: None,
            })
            .collect();
        let empty = entries
            .is_empty()
            .then(|| catalog_empty_note(&self.cab_folder, &t!("sheets.cab.empty")));
        let note = cab_note(gear.as_deref(), ir_active);
        match catalog_columns(
            ui,
            "cab",
            Some(CatalogRow {
                name: &t!("sheets.cab.none"),
                key: "none",
                selected: file.trim().is_empty(),
                detail: None,
            }),
            &rows,
            empty.as_deref(),
            |ui| {
                let mut noted = false;
                if let Some(error) = error.as_deref() {
                    ui.label(
                        RichText::new(error)
                            .font(font(Face::Sans, TypeRole::Secondary))
                            .color(colours.error_text),
                    );
                    noted = true;
                }
                if let Some(note) = note {
                    let text = match note {
                        CabNote::NoCabinet => t!("sheets.cab.no_cabinet"),
                        CabNote::TwoCabinets => t!("sheets.cab.two_cabinets"),
                    };
                    ui.label(
                        RichText::new(text)
                            .font(font(Face::Sans, TypeRole::Secondary))
                            .color(colours.warn),
                    );
                    noted = true;
                }
                if noted {
                    ui.add_space(12.0);
                }
                let defaults = CabControls::default();
                value_slider(
                    ui,
                    &t!("common.level"),
                    &t!("sheets.cab.level_hint"),
                    &mut cab.level_db,
                    CAB_MIN_LEVEL_DB..=CAB_MAX_LEVEL_DB,
                    0.1,
                    defaults.level_db,
                    false,
                );
                value_slider(
                    ui,
                    &t!("sheets.cab.low_cut"),
                    &t!("sheets.cab.low_cut_hint"),
                    &mut cab.low_cut_hz,
                    0.0..=CAB_MAX_LOW_CUT_HZ,
                    1.0,
                    defaults.low_cut_hz,
                    true,
                );
                value_slider(
                    ui,
                    &t!("sheets.cab.high_cut"),
                    &t!("sheets.cab.high_cut_hint"),
                    &mut cab.high_cut_hz,
                    0.0..=CAB_MAX_HIGH_CUT_HZ,
                    100.0,
                    defaults.high_cut_hz,
                    true,
                );

                ui.add_space(8.0);
                let mut polarity = usize::from(cab.polarity);
                let labels = [t!("sheets.cab.normal"), t!("sheets.cab.invert")];
                let labels: Vec<&str> = labels.iter().map(|label| label.as_ref()).collect();
                if segmented(ui, &mut polarity, &labels).changed() {
                    cab.polarity = polarity == 1;
                }
            },
        ) {
            Some(CatalogPick::Leading) => chosen = Some(String::new()),
            Some(CatalogPick::Entry(index)) => chosen = Some(entries[index].path.clone()),
            None => {}
        }

        if cab != current {
            self.select_path(path);
            self.set_path_cab(cab);
        }
        if let Some(chosen) = chosen {
            self.set_path_cab_file(path, chosen);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn value_slider(
    ui: &mut egui::Ui,
    name: &str,
    hint: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    reset: f32,
    hertz: bool,
) {
    let colours = palette(ui.ctx());
    let shown = if hertz {
        hz_label(*value)
    } else {
        format_db(*value, 1)
    };
    ui.horizontal(|ui| {
        let label = ui.label(
            RichText::new(name)
                .font(font(Face::Sans, TypeRole::Body))
                .color(colours.text2),
        );
        row_info(
            &label,
            egui::Role::Label,
            true,
            name,
            None,
            Some(shown.clone()),
        );
        label.on_hover_text(hint);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(&shown)
                    .font(font(Face::Mono, TypeRole::Secondary))
                    .color(colours.text),
            );
        });
    });
    styled_slider(
        ui,
        value,
        *range.start(),
        *range.end(),
        step,
        SliderStyle::named(colours.accent, name)
            .value(shown)
            .reset(reset),
    )
    .on_hover_text(hint);
}

#[cfg(test)]
mod tests;

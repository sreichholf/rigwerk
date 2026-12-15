//! The NAM sheet.  A `.nam` file is a frozen capture, so there are no amp
//! knobs.  The page calls `RigWerkApp` and does not touch the engine.
//! From the fifth block on, adding a block asks once more.

use eframe::egui;
use egui::{Align, Layout, RichText, Vec2};

use super::catalog::{catalog_columns, catalog_empty_note, CatalogPick, CatalogRow};
use crate::app::screen::{ConfirmAction, Sheet};
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, Palette, TypeRole};
use crate::ui::widgets::{
    disabled_reason, format_db, row_info, segmented, styled_slider, OutlineButton, SliderStyle,
    TextField, CONTROL_H,
};
use rigwerk_audio::{
    NamPosition, MAX_NAM_BLOCKS, NAM_MAX_TRIM_DB, NAM_MIN_TRIM_DB, NAM_SOFT_LIMIT,
};

const LABEL_W: f32 = 96.0;
const VALUE_W: f32 = 72.0;
const ROW_H: f32 = 28.0;

fn percent(share: f32) -> String {
    format!("{:.0} %", share * 100.0)
}

impl RigWerkApp {
    /// The add view when the stack has no block at `index`.
    pub(crate) fn nam_sheet(&mut self, ui: &mut egui::Ui, path: usize, index: usize) {
        let draft_id = ui.make_persistent_id("nam-models-folder-draft");
        if self.nam_rescan || self.nam_catalog.folder != self.nam_folder {
            self.rescan_models_folder();
            // A newly opened sheet starts at the stored folder, not at an
            // uncommitted draft from last time.
            ui.data_mut(|data| data.remove::<String>(draft_id));
        }
        let Some(signal) = self.paths.get(path).and_then(Option::as_ref) else {
            return;
        };
        let block = signal.nam.get(index).cloned();
        let count = signal.nam.len();
        let (last_running_name, is_last_running) = match block.as_ref() {
            Some(block) => {
                let last = signal.nam.iter().rfind(|other| {
                    other.controls.position == block.controls.position && other.active()
                });
                (
                    last.map(|other| other.name.clone()),
                    last.is_some_and(|other| other.controls.id == block.controls.id),
                )
            }
            None => (None, false),
        };
        let path_load: f32 = signal
            .nam
            .iter()
            .filter(|block| block.active())
            .map(|block| block.load_share(self.nam_rate()))
            .sum();
        let colours = palette(ui.ctx());
        let open_rate = self.nam_rate_for_sheet();

        ui.label(
            RichText::new(&*t!("sheets.nam.intro"))
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
        );
        ui.add_space(8.0);

        let mut external_change = false;
        if let Some(path) = dropped_folder(ui) {
            self.set_models_folder(path);
            self.rescan_models_folder();
            external_change = true;
        }
        // egui drops Ctrl+V when the clipboard has no text.  A folder
        // copied in Explorer is only a file list, so the key never arrives
        // and the field would stay unchanged.  Read that chord here.
        let edit_id = ui.make_persistent_id("nam-models-folder");
        let was_focused = ui.memory(|memory| memory.has_focus(edit_id));
        let escape = ui.input(|input| input.key_pressed(egui::Key::Escape));
        let nothing_focused = ui.memory(|memory| memory.focused().is_none());
        let window_focused = ui.input(|input| input.focused);
        let chord_down = folder_paste_down(ui);
        let (paste_now, paste_held) = crate::app::nam::paste_chord_edge(
            window_focused && (was_focused || nothing_focused),
            chord_down,
            self.nam_paste_down,
        );
        self.nam_paste_down = paste_held;
        let text_inserts = was_focused && paste_text_queued(ui);
        if paste_now && !text_inserts {
            external_change |= self.paste_models_folder();
        }
        // A typed path is kept raw until focus leaves the field: trimming
        // each keystroke deletes the space just typed, and scanning each
        // one blocks the UI thread.
        let mut folder = if external_change {
            self.nam_folder.clone()
        } else {
            ui.data(|data| data.get_temp::<String>(draft_id))
                .unwrap_or_else(|| self.nam_folder.clone())
        };
        let mut paste_clicked = false;
        let mut browse_clicked = false;
        let mut changed = false;
        let mut commit = false;
        // The buttons on the right, the field fills the rest of the row.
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
                let response = TextField::new(&mut folder, &t!("sheets.nam.folder"))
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
                // A paste is a whole path, so it lands at once.  Typing
                // waits for Enter or for focus to leave.
                commit = response.lost_focus() || (text_inserts && changed);
            });
        });
        if commit {
            if escape {
                // Escape leaves the stored folder alone; the next frame
                // draws it in place of the dropped draft.
                folder = self.nam_folder.clone();
            } else {
                self.apply_typed_models_folder(folder, text_inserts);
                folder = self.nam_folder.clone();
            }
        }
        if escape && (was_focused || commit) {
            // The field took Escape to drop its draft; the sheet stays open.
            ui.input_mut(|input| {
                input.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
            });
        }
        if paste_clicked && self.paste_models_folder() {
            folder = self.nam_folder.clone();
        }
        if browse_clicked {
            self.browse_models_folder();
            folder = self.nam_folder.clone();
        }
        ui.data_mut(|data| data.insert_temp(draft_id, folder));

        let entries = self.nam_catalog.entries.clone();
        ui.add_space(8.0);
        let model = block
            .as_ref()
            .map(|block| block.model.clone())
            .unwrap_or_default();
        let rows: Vec<CatalogRow<'_>> = entries
            .iter()
            .map(|entry| CatalogRow {
                name: entry.name.as_str(),
                key: entry.path.as_str(),
                selected: entry.path == model,
                detail: Some(entry.kind.label()),
            })
            .collect();
        let empty = entries
            .is_empty()
            .then(|| catalog_empty_note(&self.nam_folder, &t!("sheets.nam.empty")));

        let mut controls = block.as_ref().map(|block| block.controls);
        let mut chosen = None;
        let mut add = false;
        let mut remove = false;
        let mut move_by: i8 = 0;
        let confirming = self.nam_confirm_pending(path);
        let remove_armed = self.confirm_armed(ConfirmAction::RemoveNamBlock(path, index));
        let can_add = count < MAX_NAM_BLOCKS;
        let mut cancel_add = false;
        let mut bypass_heaviest = false;
        let overloaded =
            self.issue_state.dsp.severity() == Some(crate::app::issues::IssueSeverity::Error);
        let name = block.as_ref().map(|b| b.name.clone()).unwrap_or_default();
        let kind = block.as_ref().and_then(|b| b.kind);
        let error = block.as_ref().and_then(|b| b.error.clone());
        let slimmable = block
            .as_ref()
            .is_some_and(|block| !block.slim_steps.is_empty());
        let mismatch = block.as_ref().is_some_and(|block| block.mismatch);
        let file_rate = block.as_ref().map(|block| block.file_rate).unwrap_or(0);
        let calibrated = block
            .as_ref()
            .is_some_and(|block| block.controls.level_in_dbu.is_some());
        let measured = block
            .as_ref()
            .map(|block| (block.load_share(self.nam_rate()), block.load.is_some()))
            .unwrap_or((0.0, false));
        let salt = block.as_ref().map_or_else(
            || "nam-add".to_owned(),
            |block| format!("nam-{}", block.controls.id),
        );

        if let Some(CatalogPick::Entry(index)) =
            catalog_columns(ui, &salt, None, &rows, empty.as_deref(), |ui| {
                let Some(controls) = controls.as_mut() else {
                    ui.label(
                        RichText::new(&*t!("sheets.nam.no_block"))
                            .font(font(Face::Sans, TypeRole::Secondary))
                            .color(colours.text3),
                    );
                    ui.add_space(8.0);
                    let button = OutlineButton::new(&t!("sheets.nam.add_block"))
                        .enabled(can_add)
                        .disabled_hint(
                            t!("sheets.nam.max_blocks", max = MAX_NAM_BLOCKS).to_string(),
                        )
                        .show(ui);
                    if button.clicked() {
                        add = true;
                    }
                    if confirming
                        && button.contains_pointer()
                        && ui.input(|i| i.pointer.any_pressed())
                    {
                        self.hold_confirm();
                    }
                    if confirming && confirm_row(ui, colours, &mut add, &mut cancel_add) {
                        self.hold_confirm();
                    }
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            t!(
                                "sheets.nam.block_count",
                                count = count,
                                max = MAX_NAM_BLOCKS,
                                from = NAM_SOFT_LIMIT
                            )
                            .into_owned(),
                        )
                        .font(font(Face::Sans, TypeRole::Secondary))
                        .color(colours.text3),
                    );
                    return;
                };

                let mut position = usize::from(controls.position == NamPosition::Post);
                let labels = [t!("common.before_effects"), t!("common.after_effects")];
                let labels: Vec<&str> = labels.iter().map(|label| label.as_ref()).collect();
                if segmented(ui, &mut position, &labels).changed() {
                    controls.position = if position == 0 {
                        NamPosition::Pre
                    } else {
                        NamPosition::Post
                    };
                }

                ui.add_space(8.0);
                trim_row(
                    ui,
                    &t!("common.input"),
                    &t!("sheets.nam.input_hint"),
                    &mut controls.input_db,
                    colours,
                );
                trim_row(
                    ui,
                    &t!("common.output"),
                    &t!("sheets.nam.output_hint"),
                    &mut controls.output_db,
                    colours,
                );
                if slimmable {
                    width_row(ui, &mut controls.slim, colours);
                }

                ui.add_space(8.0);
                let mut auto = controls.auto_level;
                let (auto_changed, _) = checkbox_row(
                    ui,
                    &t!("sheets.nam.auto_level"),
                    &t!("sheets.nam.auto_level_hint"),
                    &mut auto,
                    colours,
                );
                if auto_changed {
                    controls.auto_level = auto;
                }
                let note = if calibrated {
                    t!("sheets.nam.calibrated")
                } else {
                    t!("sheets.nam.no_calibration")
                };
                ui.label(
                    RichText::new(note)
                        .font(font(Face::Sans, TypeRole::Secondary))
                        .color(colours.text3),
                );

                ui.add_space(8.0);
                let loudness = controls
                    .loudness_db
                    .map(|db| t!("sheets.nam.loudness_file", db = format_db(db, 1)).into_owned())
                    .unwrap_or_else(|| t!("sheets.nam.no_loudness").into_owned());
                ui.label(
                    RichText::new(loudness)
                        .font(font(Face::Mono, TypeRole::Secondary))
                        .color(colours.text3),
                );
                let mut normalize = controls.normalize;
                let enabled = controls.loudness_db.is_some() && is_last_running;
                let hint = if controls.loudness_db.is_none() {
                    t!("sheets.nam.normalize_no_loudness")
                } else if !is_last_running {
                    match &last_running_name {
                        Some(name) => t!("sheets.nam.normalize_last_named", name = name),
                        None => t!("sheets.nam.normalize_last"),
                    }
                } else {
                    t!("sheets.nam.normalize_hint")
                };
                let response = ui.add_enabled_ui(enabled, |ui| {
                    checkbox_row(
                        ui,
                        &t!("sheets.nam.normalize"),
                        &hint,
                        &mut normalize,
                        colours,
                    )
                });
                if response.inner.0 {
                    controls.normalize = normalize;
                }
                disabled_reason(response.inner.1, &hint);

                if overloaded {
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(&*t!("sheets.nam.dsp_alarm"))
                            .font(font(Face::Sans, TypeRole::Secondary))
                            .color(colours.error_text),
                    );
                    if OutlineButton::new(&t!("sheets.nam.bypass_suggested"))
                        .show(ui)
                        .clicked()
                    {
                        bypass_heaviest = true;
                    }
                }

                ui.add_space(8.0);
                // Both figures are shares of the audio buffer period.  A
                // bypassed block runs no inference, so its own figure is what
                // it would cost when on, and the path total leaves it out.
                let enabled = block.as_ref().is_some_and(|block| block.controls.enabled);
                let own = if enabled {
                    match measured.1 {
                        true => t!("sheets.nam.load_this", share = percent(measured.0)),
                        false => t!(
                            "sheets.nam.load_this_estimated",
                            share = percent(measured.0)
                        ),
                    }
                } else {
                    match measured.1 {
                        true => t!("sheets.nam.load_bypassed", share = percent(measured.0)),
                        false => t!(
                            "sheets.nam.load_bypassed_estimated",
                            share = percent(measured.0)
                        ),
                    }
                };
                let load = t!(
                    "sheets.nam.load_path",
                    own = own.as_ref(),
                    share = percent(path_load)
                );
                let response = ui.label(
                    RichText::new(load)
                        .font(font(Face::Mono, TypeRole::Secondary))
                        .color(if path_load > 0.7 {
                            colours.warn
                        } else {
                            colours.text3
                        }),
                );
                row_info(
                    &response,
                    egui::Role::Label,
                    true,
                    t!("sheets.nam.load"),
                    None,
                    None,
                );

                ui.add_space(8.0);
                if mismatch {
                    ui.label(
                        RichText::new(
                            t!(
                                "sheets.nam.rate_mismatch",
                                file = file_rate,
                                open = open_rate
                            )
                            .into_owned(),
                        )
                        .font(font(Face::Sans, TypeRole::Secondary))
                        .color(colours.warn),
                    );
                }
                if let Some(error) = error.as_deref() {
                    ui.label(
                        RichText::new(error)
                            .font(font(Face::Sans, TypeRole::Secondary))
                            .color(colours.error_text),
                    );
                }
                if !name.is_empty() {
                    let caption = match kind {
                        Some(kind) => {
                            t!("sheets.nam.caption_kind", name = name, kind = kind.label())
                                .into_owned()
                        }
                        None => name.clone(),
                    };
                    ui.label(
                        RichText::new(caption)
                            .font(font(Face::Sans, TypeRole::Secondary))
                            .color(colours.text3),
                    );
                }

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let button = OutlineButton::new(&t!("sheets.nam.add"))
                        .enabled(can_add)
                        .disabled_hint(
                            t!("sheets.nam.max_blocks", max = MAX_NAM_BLOCKS).to_string(),
                        )
                        .show(ui);
                    if button.clicked() {
                        add = true;
                    }
                    if confirming
                        && button.contains_pointer()
                        && ui.input(|i| i.pointer.any_pressed())
                    {
                        self.hold_confirm();
                    }
                    if self
                        .remove_button(ui, remove_armed, Some(&t!("sheets.nam.remove_block")))
                        .clicked()
                    {
                        remove = true;
                    }
                });
                if confirming && confirm_row(ui, colours, &mut add, &mut cancel_add) {
                    self.hold_confirm();
                }
                ui.horizontal(|ui| {
                    if OutlineButton::new("↑")
                        .name(&t!("sheets.nam.move_up"))
                        .show(ui)
                        .on_hover_text(&*t!("sheets.nam.move_up_hover"))
                        .clicked()
                    {
                        move_by = -1;
                    }
                    if OutlineButton::new("↓")
                        .name(&t!("sheets.nam.move_down"))
                        .show(ui)
                        .on_hover_text(&*t!("sheets.nam.move_down_hover"))
                        .clicked()
                    {
                        move_by = 1;
                    }
                });
            })
        {
            chosen = Some(entries[index].path.clone());
        }

        // A block that changed sides moved: the rest of this pass edits it
        // at its new index.
        let index = match controls {
            Some(controls)
                if block
                    .as_ref()
                    .is_some_and(|block| block.controls != controls) =>
            {
                self.set_nam_controls(path, index, controls)
                    .unwrap_or(index)
            }
            _ => index,
        };
        if let Some(path_chosen) = chosen {
            if block.is_some() {
                self.set_nam_model(path, index, path_chosen);
            } else if let Some(new_index) = self.add_nam_block(path) {
                self.set_nam_model(path, new_index, path_chosen);
                self.open_sheet(Sheet::Nam {
                    path,
                    index: new_index,
                });
            }
        }
        if cancel_add {
            self.cancel_confirm();
        }
        // The app keeps this sheet on its block (or the one before a removed
        // block), so neither reopens it.
        if remove {
            let _ = self.request_remove_nam_block(path, index);
        }
        if move_by != 0 {
            self.move_nam_block(path, index, isize::from(move_by));
        }
        if bypass_heaviest {
            // The projection over every path picks the set; when it fits but
            // the live DSP is still up (other effects, other paths), the
            // heaviest block here is the one thing this sheet can offer.
            self.check_nam_load();
            if self.nam_warning.is_some() {
                self.bypass_suggested_nam();
            } else {
                self.bypass_heaviest_nam(path, 1);
            }
        }
        if add {
            if let Some(new_index) = self.request_nam_block(path) {
                self.open_sheet(Sheet::Nam {
                    path,
                    index: new_index,
                });
            }
        }
    }

    fn nam_rate_for_sheet(&self) -> u32 {
        match self.snapshot.output_rate {
            0 if self.output_rate > 0 => self.output_rate,
            0 => self.sample_rate.max(1),
            rate => rate,
        }
    }
}

/// The one-more-click row from the fifth block on.  `true` when the press
/// landed on one of its buttons, so the caller can keep the confirm.
fn confirm_row(ui: &mut egui::Ui, colours: &Palette, add: &mut bool, cancel: &mut bool) -> bool {
    ui.label(
        RichText::new(&*t!("sheets.nam.confirm"))
            .font(font(Face::Sans, TypeRole::Secondary))
            .color(colours.warn),
    );
    let mut held = false;
    ui.horizontal(|ui| {
        let pressed = ui.input(|i| i.pointer.any_pressed());
        let add_button = OutlineButton::new(&t!("sheets.nam.add_anyway")).show(ui);
        if pressed && add_button.contains_pointer() {
            held = true;
        }
        if add_button.clicked() {
            *add = true;
        }
        let cancel_button = OutlineButton::new(&t!("common.cancel")).show(ui);
        if pressed && cancel_button.contains_pointer() {
            held = true;
        }
        if cancel_button.clicked() {
            *cancel = true;
        }
    });
    held
}

fn checkbox_row(
    ui: &mut egui::Ui,
    name: &str,
    hint: &str,
    value: &mut bool,
    colours: &Palette,
) -> (bool, egui::Response) {
    let width = ui.available_width();
    let mut changed = false;
    let response = ui
        .allocate_ui_with_layout(
            Vec2::new(width, ROW_H),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_height(ROW_H);
                ui.allocate_ui_with_layout(
                    Vec2::new(LABEL_W, ROW_H),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_width(LABEL_W);
                        ui.label(
                            RichText::new(name)
                                .font(font(Face::Sans, TypeRole::Body))
                                .color(colours.text2),
                        )
                        .on_hover_text(hint);
                    },
                );
                let response = ui.checkbox(value, "");
                changed = response.changed();
                row_info(
                    &response,
                    egui::Role::CheckBox,
                    response.enabled(),
                    name,
                    Some(*value),
                    None,
                );
                response
            },
        )
        .inner;
    (changed, response)
}

fn trim_row(ui: &mut egui::Ui, name: &str, hint: &str, value: &mut f32, colours: &Palette) {
    slider_row(
        ui,
        name,
        hint,
        value,
        NAM_MIN_TRIM_DB..=NAM_MAX_TRIM_DB,
        0.1,
        0.0,
        colours,
        true,
    );
}

fn width_row(ui: &mut egui::Ui, value: &mut f32, colours: &Palette) {
    slider_row(
        ui,
        &t!("sheets.nam.width"),
        &t!("sheets.nam.width_hint"),
        value,
        0.0..=1.0,
        0.01,
        rigwerk_audio::NamBlockControls::default().slim,
        colours,
        false,
    );
}

#[allow(clippy::too_many_arguments)]
fn slider_row(
    ui: &mut egui::Ui,
    name: &str,
    hint: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    reset: f32,
    colours: &Palette,
    decibels: bool,
) {
    let width = ui.available_width();
    let slider_w = (width - LABEL_W - VALUE_W - 16.0).max(80.0);
    let show = |value: f32| {
        if decibels {
            format_db(value, 1)
        } else {
            format!("{value:.2}")
        }
    };
    ui.allocate_ui_with_layout(
        Vec2::new(width, ROW_H),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_height(ROW_H);
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.allocate_ui_with_layout(
                Vec2::new(LABEL_W, ROW_H),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_width(LABEL_W);
                    ui.label(
                        RichText::new(name)
                            .font(font(Face::Sans, TypeRole::Body))
                            .color(colours.text2),
                    )
                    .on_hover_text(hint);
                },
            );
            styled_slider(
                ui,
                value,
                *range.start(),
                *range.end(),
                step,
                SliderStyle::named(colours.accent, name)
                    .value(show(*value))
                    .width(slider_w)
                    .reset(reset),
            )
            .on_hover_text(hint);
            let text = show(*value);
            ui.allocate_ui_with_layout(
                Vec2::new(VALUE_W, ROW_H),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.set_width(VALUE_W);
                    ui.label(
                        RichText::new(text)
                            .font(font(Face::Mono, TypeRole::Body))
                            .color(colours.text),
                    );
                },
            );
        },
    );
}

/// Ctrl+V, or a paste egui already turned into text.
pub(crate) fn folder_paste_down(ui: &egui::Ui) -> bool {
    paste_text_queued(ui) || ctrl_v_key(ui) || crate::app::nam::ctrl_v_is_down()
}

pub(crate) fn paste_text_queued(ui: &egui::Ui) -> bool {
    ui.input(|input| {
        input
            .events
            .iter()
            .any(|event| matches!(event, egui::Event::Paste(text) if !text.is_empty()))
    })
}

fn ctrl_v_key(ui: &egui::Ui) -> bool {
    ui.input(|input| {
        input.events.iter().any(|event| match event {
            egui::Event::Key {
                key,
                pressed,
                repeat,
                modifiers,
                ..
            } => {
                *pressed
                    && !*repeat
                    && *key == egui::Key::V
                    && modifiers.command
                    && !modifiers.shift
                    && !modifiers.alt
            }
            _ => false,
        })
    })
}

pub(crate) fn dropped_folder(ui: &egui::Ui) -> Option<String> {
    let pos = ui.input(|input| input.pointer.interact_pos())?;
    if !ui.clip_rect().contains(pos) {
        return None;
    }
    ui.input(|input| {
        input
            .raw
            .dropped_files
            .first()
            .map(|file| file.path().to_string_lossy().into_owned())
    })
}

#[cfg(test)]
mod tests;

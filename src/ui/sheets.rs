//! Bottom sheets.  The shell draws the frame, height and drag edge.

pub(crate) mod cab;
pub(crate) mod catalog;
pub(crate) mod compressor;
pub(crate) mod diagnostics;
pub(crate) mod double;
pub(crate) mod effect;
pub(crate) mod eq;
pub(crate) mod gate;
pub(crate) mod match_paths;
pub(crate) mod nam;
pub(crate) mod output;
pub(crate) mod path;
pub(crate) mod pitch;
pub(crate) mod scope;

use eframe::egui;
use egui::{Align, Layout, RichText, Vec2};

use crate::app::chain::ChainStage;
use crate::app::screen::Sheet;
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, TypeRole};
use crate::ui::widgets::{row_info, scroll_fade, segmented, OutlineButton, CONTROL_H, ROW_H};

impl RigWerkApp {
    /// A press on the armed button keeps the confirm alive until its
    /// release, which egui reports a frame later.
    pub(super) fn remove_button(
        &mut self,
        ui: &mut egui::Ui,
        armed: bool,
        name: Option<&str>,
    ) -> egui::Response {
        let label = if armed {
            t!("common.remove_click_again")
        } else {
            t!("common.remove")
        };
        let mut button = OutlineButton::new(&label);
        if let Some(name) = name {
            button = button.name(name);
        }
        let response = button.show(ui);
        if armed && response.contains_pointer() && ui.input(|input| input.pointer.any_pressed()) {
            self.hold_confirm();
        }
        response
    }

    pub(crate) fn sheet_title(&self, sheet: Sheet) -> String {
        match sheet {
            Sheet::Diagnostics => t!("sheets.title.diagnostics").into_owned(),
            Sheet::Scope => t!("common.scope").into_owned(),
            Sheet::Double { .. } => "Double".to_owned(),
            Sheet::Pitch { .. } => "Pitch".to_owned(),
            Sheet::Eq { post: false, .. } => "Pre EQ".to_owned(),
            Sheet::Eq { post: true, .. } => "Post EQ".to_owned(),
            Sheet::Gate { .. } => "Gate".to_owned(),
            Sheet::Compressor { .. } => t!("sheets.title.compressor").into_owned(),
            Sheet::Nam { .. } => "NAM".to_owned(),
            Sheet::Cab { .. } => "Cab".to_owned(),
            Sheet::Path { .. } => t!("common.path").into_owned(),
            Sheet::MatchPaths => t!("common.match_paths").into_owned(),
            // The plugin's own name is the title; only the fallback is ours.
            Sheet::Effect { path, index } => self
                .engine_plugin_views(path)
                .get(index)
                .map(|view| view.name.clone())
                .unwrap_or_else(|| t!("common.effect").into_owned()),
            Sheet::Output { output } => self
                .output_device_rows()
                .get(output)
                .map(|row| row.name.clone())
                .unwrap_or_else(|| t!("common.output").into_owned()),
        }
    }

    pub(crate) fn sheet_header(&mut self, ui: &mut egui::Ui) {
        let Some(sheet) = self.chrome.sheet else {
            return;
        };
        let colours = palette(ui.ctx());
        let title = self.sheet_title(sheet);
        let path = sheet
            .path()
            .and_then(|slot| self.paths.get(slot).and_then(Option::as_ref))
            .map(|path| (path.colour, path.name.clone()));
        let previous = self.sheet_neighbour(false);
        let next = self.sheet_neighbour(true);
        let mut step = None;
        let mut close = false;
        let mut stage_on = None;
        let mut pitch = None;
        let mut double = None;
        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_H);
            ui.spacing_mut().item_spacing.x = 8.0;
            if let Some((colour, name)) = &path {
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), egui::Sense::hover());
                ui.painter().circle_filled(
                    dot.center(),
                    4.0,
                    colours.path[*colour as usize % colours.path.len()],
                );
                ui.label(
                    RichText::new(name)
                        .font(font(Face::SansMedium, TypeRole::Title))
                        .color(colours.text2),
                );
                ui.label(
                    RichText::new("/")
                        .font(font(Face::Sans, TypeRole::Title))
                        .color(colours.text3),
                );
            }
            let heading = ui.label(
                RichText::new(&title)
                    .font(font(Face::SansSemibold, TypeRole::Title))
                    .color(colours.text),
            );
            row_info(&heading, egui::Role::Heading, true, &title, None, None);
            if let Some((slot, ChainStage::Double)) = sheet.stage() {
                ui.add_space(8.0);
                if let Some(current) = self
                    .paths
                    .get(slot)
                    .and_then(Option::as_ref)
                    .map(|path| path.mix.double)
                {
                    double = double::state_switch(ui, current).map(|next| (slot, current, next));
                }
            } else if let Some((slot, ChainStage::Pitch)) = sheet.stage() {
                ui.add_space(8.0);
                if let Some(current) = self
                    .paths
                    .get(slot)
                    .and_then(Option::as_ref)
                    .map(|path| path.mix.pitch)
                {
                    pitch = pitch::state_switch(ui, current).map(|next| (slot, current, next));
                }
            } else if let Some((slot, stage)) = sheet.stage() {
                ui.add_space(8.0);
                let on = self.stage_on(slot, stage);
                let mut choice = usize::from(!on);
                let labels = [t!("common.on"), t!("common.bypass")];
                let labels: Vec<&str> = labels.iter().map(|label| label.as_ref()).collect();
                if segmented(ui, &mut choice, &labels).changed() {
                    stage_on = Some((slot, stage, choice == 0));
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let close_hint = t!("common.close");
                if OutlineButton::new("×")
                    .name(&close_hint)
                    .show(ui)
                    .on_hover_text(&*close_hint)
                    .clicked()
                {
                    close = true;
                }
                if sheet.stage().is_some() {
                    let next_hint = t!("sheets.header.next_stage");
                    if OutlineButton::new("›")
                        .name(&next_hint)
                        .enabled(next.is_some())
                        .disabled_hint(t!("sheets.header.last_stage").to_string())
                        .show(ui)
                        .on_hover_text(&*next_hint)
                        .clicked()
                    {
                        step = Some(true);
                    }
                    let previous_hint = t!("sheets.header.previous_stage");
                    if OutlineButton::new("‹")
                        .name(&previous_hint)
                        .enabled(previous.is_some())
                        .disabled_hint(t!("sheets.header.first_stage").to_string())
                        .show(ui)
                        .on_hover_text(&*previous_hint)
                        .clicked()
                    {
                        step = Some(false);
                    }
                }
            });
        });
        if let Some((slot, stage, on)) = stage_on {
            self.set_stage_on(slot, stage, on);
        }
        if let Some((slot, current, next)) = double {
            if self.select_path(slot) {
                self.apply_double(current, next, false);
            }
        }
        if let Some((slot, current, next)) = pitch {
            if self.select_path(slot) {
                self.apply_pitch(current, next, false);
            }
        }
        if let Some(forward) = step {
            self.step_sheet(forward);
        }
        if close {
            self.close_sheet();
        }
    }

    /// The NAM and cab sheets fill `height` instead of scrolling as one
    /// column.  Their lists scroll in [`catalog::catalog_columns`].
    pub(crate) fn sheet_body(&mut self, ui: &mut egui::Ui, height: f32) {
        let Some(sheet) = self.chrome.sheet else {
            return;
        };
        // The sheet edits its own path.
        if let Some(path) = sheet.path() {
            self.select_path(path);
        }
        // A finite region, so the file list can be as tall as the sheet.
        // Inside the scroll area below, the available height is unbounded.
        if matches!(sheet, Sheet::Nam { .. } | Sheet::Cab { .. }) {
            let width = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(width, height),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(width);
                    match sheet {
                        Sheet::Nam { path, index } => self.nam_sheet(ui, path, index),
                        Sheet::Cab { path } => self.cab_sheet(ui, path),
                        _ => unreachable!("only the NAM and cab sheets fill this body"),
                    }
                },
            );
            return;
        }
        let output = egui::ScrollArea::vertical()
            .id_salt(("sheet_body", format!("{sheet:?}")))
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| match sheet {
                Sheet::Diagnostics => self.diagnostics_page(ui),
                Sheet::Eq { path, post } => self.eq_sheet(ui, path, post),
                Sheet::Gate { path } => self.gate_sheet(ui, path),
                Sheet::Compressor { path } => self.compressor_sheet(ui, path),
                Sheet::Double { path } => self.double_sheet(ui, path),
                Sheet::Pitch { path } => self.pitch_sheet(ui, path),
                Sheet::Effect { path, index } => self.effect_sheet(ui, path, index),
                Sheet::Path { path } => self.path_sheet(ui, path),
                Sheet::Output { output } => self.output_sheet(ui, output),
                Sheet::MatchPaths => self.match_paths_sheet(ui),
                Sheet::Scope => self.scope_sheet(ui),
                Sheet::Nam { .. } | Sheet::Cab { .. } => {
                    unreachable!("the NAM and cab sheets fill the body above")
                }
            });
        let hidden =
            output.content_size.y - output.state.clamped_offset().y - output.inner_rect.height();
        if hidden > 1.0 {
            let below = (hidden / ROW_H).ceil() as usize;
            scroll_fade(ui, output.inner_rect, below, palette(ui.ctx()).sheet);
        }
    }
}

/// A path sheet's edge is its path's colour.
pub(crate) fn sheet_top_stroke(
    path_colour: Option<egui::Color32>,
    line: egui::Color32,
) -> egui::Stroke {
    match path_colour {
        Some(colour) => egui::Stroke::new(2.0, colour),
        None => egui::Stroke::new(1.0, line),
    }
}

#[cfg(test)]
mod tests;

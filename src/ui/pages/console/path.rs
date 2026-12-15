use eframe::egui;
use egui::{CornerRadius, Rect, RichText, Sense, Stroke, Vec2};

use super::{level_block, menu_entry, menu_item, strip_parts, trim_line, LevelBlock, StripLayout};
use crate::app::chain::ChainStage;
use crate::app::presence::StagePresence;
use crate::app::screen::{format_ms, ConfirmAction, Sheet};
use crate::app::LogTone;
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::sheets::path::{double_hint, PathView};
use crate::ui::theme::{font, palette, path_colour_names, with_alpha, TypeRole};
use crate::ui::widgets::{
    chip, clickable_surface, fit_text, horizontal_meter, popover, row_info, segmented, text_width,
    FaderRange, OutlineButton, TextField,
};
use rigwerk_audio::{PATH_LEVEL_MAX_DB, PATH_LEVEL_MIN_DB};

impl RigWerkApp {
    pub(super) fn path_strip(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        slot: usize,
        layout: StripLayout,
    ) {
        let colours = palette(ui.ctx());
        let Some(path) = self.paths[slot].as_ref().map(PathView::new) else {
            return;
        };
        let colour = colours.path[path.colour as usize % colours.path.len()];
        let (mut top, mut bottom) = strip_parts(ui, rect, layout);
        // A path carries its own colour into hover and selection; teal stays
        // the accent for everything that is not a path.
        let selected = self.chrome.sheet.and_then(Sheet::path) == Some(slot);
        let hovered = ui.rect_contains_pointer(rect);
        if selected {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(4), with_alpha(colour, 26));
        }
        if selected || hovered {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(4),
                Stroke::new(if selected { 1.5 } else { 1.0 }, colour),
                egui::StrokeKind::Inside,
            );
        }
        let cap = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 3.0));
        ui.painter().rect_filled(
            cap,
            CornerRadius {
                nw: 4,
                ne: 4,
                sw: 0,
                se: 0,
            },
            colour,
        );
        let strip = clickable_surface(
            ui,
            rect,
            egui::Role::Button,
            true,
            t!("console.path.surface", name = path.name).to_string(),
            None,
            None,
        );

        self.path_name(&mut top, slot, &path.name);
        if layout.sheet_open {
            let [left, right] = self.meters.path_levels[slot];
            horizontal_meter(
                &mut top,
                left.max(right),
                &t!("common.name_meter", name = path.name),
            );
        }

        let source = self.source_label(slot);
        let source_name = t!("common.source");
        let button = OutlineButton::new(&source)
            .name(&source_name)
            .full_width()
            .show(&mut top)
            .on_hover_text(t!(
                "common.which_input_channels_feed_this_path_and_stereo_or_mono"
            ));
        popover(&mut top, &button, |ui| self.source_popover(ui, slot));

        // The latency line under the column.  The column stays inside this
        // height, so the line is not pushed into the fader.
        let chain_height = top.available_height() - 24.0;
        self.chain_column(&mut top, slot, chain_height, layout.step);

        let latency = self
            .path_infos()
            .into_iter()
            .find(|info| info.slot == slot)
            .map_or(0.0, |info| info.latency_ms);
        let time = self.engine_path_dsp_time(slot);
        let load = time.map(|time| time.avg_share() * 100.0);
        let peak = time.map(|time| time.peak_share() * 100.0);
        let marker = self.dsp_marker_path() == Some(slot);
        top.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new(format_ms(latency))
                    .font(font(Face::Mono, TypeRole::Secondary))
                    .color(colours.text2),
            )
            .on_hover_text(t!("common.the_chain_s_latency"));
            let load_text = match load {
                Some(share) => format!("DSP {share:.0} %"),
                None => "DSP –".to_owned(),
            };
            let detail = match (load, peak) {
                (Some(share), Some(peak)) => t!(
                    "console.path.share_avg_peak",
                    share = format!("{share:.0}"),
                    peak = format!("{peak:.0}")
                )
                .to_string(),
                _ => t!("common.this_path_s_share_of_the_buffer_time").to_string(),
            };
            let response = ui.label(
                RichText::new(if marker {
                    format!("▲ {load_text}")
                } else {
                    load_text
                })
                .font(font(Face::Mono, TypeRole::Secondary))
                .color(if marker { colours.warn } else { colours.text3 }),
            );
            if marker {
                response.on_hover_text(t!("common.the_paths_need_more_of_the_buffer_than_it_has_this_path_takes_the_most_detail", detail = detail).to_string());
            } else {
                response.on_hover_text(detail);
            }
        });

        let any_solo = self.any_solo();
        let match_line = trim_line(&t!("console.path.match"), path.mix.match_db);
        let events = level_block(
            &mut bottom,
            layout,
            &LevelBlock {
                id: egui::Id::unique(("console_path_meter", slot)),
                levels: &self.meters.path_levels[slot],
                level_db: path.mix.level_db,
                range: FaderRange {
                    min_db: PATH_LEVEL_MIN_DB,
                    max_db: PATH_LEVEL_MAX_DB,
                },
                name: &path.name,
                show_scale: true,
                mute: Some(path.mix.mute),
                // A return is solo-safe and has no solo.
                solo: (!path.mix.is_return()).then_some(path.mix.solo),
                pan: Some(path.mix.pan),
                dim: !Self::mix_audible(&path.mix, any_solo),
                trim_line: match_line.as_deref(),
            },
        );
        if let Some(level) = events.level {
            self.set_path_level(slot, level);
        }
        if let Some(pan) = events.pan {
            self.set_path_pan(slot, pan);
        }
        if events.mute {
            self.set_path_mute(slot, !path.mix.mute);
        }
        if events.solo {
            self.set_path_solo(slot, !path.mix.solo);
        }
        if events.trim_line || strip.clicked() {
            self.open_sheet(Sheet::Path { path: slot });
        }
    }

    pub(super) fn path_name(&mut self, ui: &mut egui::Ui, slot: usize, name: &str) {
        let colours = palette(ui.ctx());
        let issue = self
            .path_has_issue(slot)
            .then(|| self.anchor_severity(crate::app::issues::Anchor::Path(slot)))
            .flatten();
        let colour = self
            .paths
            .get(slot)
            .and_then(Option::as_ref)
            .map_or(colours.path[0], |path| {
                colours.path[path.colour as usize % colours.path.len()]
            });
        let response = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let name_font = font(Face::SansMedium, TypeRole::Control);
                // The caret is part of the button: a click on it opens the
                // same menu, and the name reads as a menu before hover.
                let caret = " ▾";
                let caret_w = text_width(ui, caret, &name_font);
                let room =
                    ui.available_width() - if issue.is_some() { 20.0 } else { 0.0 } - caret_w - 6.0;
                let shown = fit_text(ui, name, &name_font, room.max(8.0));
                let response = ui
                    .scope(|ui| {
                        ui.spacing_mut().button_padding = Vec2::new(3.0, 1.0);
                        // The frame stays up at rest: hiding it would drop the tint.
                        let tint = with_alpha(colour, 32);
                        let widgets = &mut ui.visuals_mut().widgets;
                        widgets.inactive.bg_fill = tint;
                        widgets.inactive.weak_bg_fill = tint;
                        widgets.inactive.bg_stroke = Stroke::NONE;
                        widgets.hovered.bg_fill = tint;
                        widgets.hovered.weak_bg_fill = tint;
                        widgets.hovered.bg_stroke = Stroke::new(1.0, colour);
                        widgets.active.bg_fill = tint;
                        widgets.active.weak_bg_fill = tint;
                        widgets.active.bg_stroke = Stroke::new(1.0, colour);
                        ui.add(
                            egui::Button::new(
                                RichText::new(format!("{shown}{caret}"))
                                    .font(name_font)
                                    .color(colours.text),
                            )
                            .corner_radius(CornerRadius::same(4)),
                        )
                    })
                    .inner
                    .on_hover_text(t!("console.path.name_hover", name = name).to_string());
                row_info(&response, egui::Role::Button, true, name, None, None);
                if let Some(severity) = issue {
                    issue_marker(ui, severity, &t!("console.path.issue"));
                }
                response
            })
            .inner;
        popover(ui, &response, |ui| self.path_menu(ui, slot, name));
    }

    pub(super) fn path_menu(&mut self, ui: &mut egui::Ui, slot: usize, name: &str) {
        let colours = palette(ui.ctx());
        ui.set_min_width(200.0);
        let draft_id = egui::Id::unique(("console_rename", slot));
        let frame = ui.ctx().cumulative_frame_nr();
        let mut draft: String = ui
            .data(|data| data.get_temp::<(String, String, u64)>(draft_id))
            .filter(|(base, _, last)| base == name && frame <= last.saturating_add(1))
            .map_or_else(|| name.to_owned(), |(_, text, _)| text);
        let rename = t!("common.rename");
        let name_hint = t!("console.path.name_hint");
        let field = TextField::new(&mut draft, &rename)
            .hint(&name_hint)
            .width(180.0)
            .show(ui);
        // Enter renames and closes; leaving the field renames in place, so
        // clicking a stage or colour does not throw the typed name away.
        let mut keep_draft = true;
        if field.lost_focus() {
            let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
            if self.rename_path(slot, &draft) {
                ui.data_mut(|data| data.remove::<(String, String, u64)>(draft_id));
                keep_draft = false;
                if enter {
                    ui.close();
                    return;
                }
            } else if enter {
                self.push_log(
                    format!("Another path is already called {}.", draft.trim()),
                    LogTone::Amber,
                );
            }
        }
        if keep_draft {
            ui.data_mut(|data| {
                data.insert_temp(draft_id, (name.to_owned(), draft, frame));
            });
        }
        if menu_entry(ui, &t!("console.path.open_sheet")) {
            self.open_sheet(Sheet::Path { path: slot });
            ui.close();
            return;
        }
        const STAGES: [ChainStage; 7] = [
            ChainStage::Double,
            ChainStage::Pitch,
            ChainStage::Comp,
            ChainStage::Gate,
            ChainStage::Cab,
            ChainStage::PreEq,
            ChainStage::PostEq,
        ];
        let is_return = self
            .paths
            .get(slot)
            .and_then(Option::as_ref)
            .is_some_and(|path| path.mix.is_return());
        let before = self
            .paths
            .get(slot)
            .and_then(Option::as_ref)
            .map_or_else(StagePresence::default, |path| path.shown);
        let mut shown = before;
        ui.menu_button(t!("console.path.stages"), |ui| {
            for stage in STAGES {
                let Some(label) = stage.label() else {
                    continue;
                };
                let unavailable =
                    is_return && matches!(stage, ChainStage::Double | ChainStage::Pitch);
                let response = ui
                    .add_enabled_ui(!unavailable, |ui| {
                        let mut on = shown.shows(stage);
                        let response = ui.checkbox(&mut on, label);
                        if response.changed() {
                            shown.set(stage, on);
                        }
                        response
                    })
                    .inner;
                if unavailable {
                    response.on_disabled_hover_text(t!("console.path.return_hint"));
                }
            }
        });
        for stage in STAGES {
            if before.shows(stage) != shown.shows(stage) {
                self.set_path_presence(slot, stage, shown.shows(stage));
            }
        }
        ui.menu_button(t!("console.path.colour"), |ui| {
            for (index, colour_name) in path_colour_names().iter().enumerate() {
                let swatch = colours.path[index];
                let response = ui
                    .horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 5.0, swatch);
                        menu_entry(ui, colour_name)
                    })
                    .inner;
                if response {
                    self.set_path_colour(slot, index as u8);
                    ui.close();
                }
            }
        });
        let blocker = self.add_path_blocker();
        let duplicate_muted = t!("common.duplicate_muted");
        let response = ui
            .add_enabled_ui(blocker.is_none(), |ui| menu_item(ui, &duplicate_muted))
            .inner;
        if let Some(reason) = blocker {
            response.on_disabled_hover_text(reason.text());
        } else if response.clicked() {
            let _ = self.duplicate_path(slot);
            ui.close();
        }
        let blocker = self.double_blocker(slot);
        let duplicate_double = t!("common.duplicate_as_double");
        let response = ui
            .add_enabled_ui(blocker.is_none(), |ui| menu_item(ui, &duplicate_double))
            .inner;
        if let Some(reason) = blocker {
            response.on_disabled_hover_text(reason.text());
        } else if response.on_hover_text(double_hint()).clicked() {
            let _ = self.duplicate_as_double(slot);
            ui.close();
        }
        self.layout_menu(ui);
        let can_remove = self.path_count() > 1;
        let action = ConfirmAction::RemovePath(slot);
        let armed = self.confirm_armed(action);
        let label = if armed {
            t!("common.remove_click_again")
        } else {
            t!("common.remove")
        };
        let response = if armed {
            // The on-face hover is accent.  A confirmed remove stays red.
            ui.scope(|ui| {
                let stroke = Stroke::new(1.0, colours.error);
                let widgets = &mut ui.visuals_mut().widgets;
                widgets.hovered.bg_stroke = stroke;
                widgets.active.bg_stroke = stroke;
                ui.add_enabled(
                    can_remove,
                    egui::Button::new(
                        RichText::new(label.clone())
                            .font(font(Face::SansMedium, TypeRole::Body))
                            .color(colours.bar),
                    )
                    .fill(colours.error),
                )
            })
            .inner
        } else {
            ui.scope(|ui| {
                crate::ui::theme::tune_ghost_visuals(ui);
                ui.add_enabled(
                    can_remove,
                    egui::Button::new(
                        RichText::new(label.clone())
                            .font(font(Face::Sans, TypeRole::Body))
                            .color(colours.error_text),
                    )
                    .frame_when_inactive(false),
                )
            })
            .inner
        };
        let response = if can_remove {
            response.on_hover_text(t!("common.removes_the_path_and_its_effects"))
        } else {
            response.on_disabled_hover_text(t!("console.path.remove_last"))
        };
        row_info(&response, egui::Role::Button, can_remove, label, None, None);
        if armed && response.contains_pointer() && ui.input(|i| i.pointer.any_pressed()) {
            self.hold_confirm();
        }
        if response.clicked() && self.request_remove_path(slot) {
            ui.close();
        }
    }

    pub(super) fn source_popover(&mut self, ui: &mut egui::Ui, slot: usize) {
        let colours = palette(ui.ctx());
        let Some(mix) = self.paths[slot].as_ref().map(|path| path.mix) else {
            return;
        };
        egui::Grid::new(("console_source", slot))
            .spacing(Vec2::new(6.0, 6.0))
            .show(ui, |ui| {
                ui.label("");
                for side in ["L", "R"] {
                    ui.label(
                        RichText::new(side)
                            .font(font(Face::Mono, TypeRole::GridHeader))
                            .color(colours.text3),
                    );
                }
                ui.end_row();
                for (input, label) in ["In 1", "In 2"].into_iter().enumerate() {
                    ui.label(
                        RichText::new(label)
                            .font(font(Face::Sans, TypeRole::Body))
                            .color(colours.text2),
                    );
                    for (side, side_name) in ["L", "R"].into_iter().enumerate() {
                        let mut on = mix.routes[input][side];
                        let name =
                            t!("console.path.route", input = label, output = side_name).to_string();
                        let response = ui.scope(|ui| chip(ui, &mut on, "")).inner;
                        row_info(
                            &response,
                            egui::Role::CheckBox,
                            true,
                            name.clone(),
                            Some(on),
                            None,
                        );
                        if response.on_hover_text(name).changed() {
                            self.set_path_source(slot, input, side, on);
                        }
                    }
                    ui.end_row();
                }
            });
        ui.add_space(6.0);
        let mut mode = usize::from(mix.mono);
        let stereo = t!("common.stereo");
        let mono = t!("common.mono");
        if segmented(ui, &mut mode, &[stereo.as_ref(), mono.as_ref()]).changed() {
            self.set_path_mono(slot, mode == 1);
        }
    }
}

fn issue_marker(ui: &mut egui::Ui, severity: crate::app::issues::IssueSeverity, hover: &str) {
    let colours = palette(ui.ctx());
    let colour = match severity {
        crate::app::issues::IssueSeverity::Error => colours.error,
        crate::app::issues::IssueSeverity::Warning => colours.warn,
    };
    ui.label(
        RichText::new("▲")
            .font(font(Face::Sans, TypeRole::Secondary))
            .color(colour),
    )
    .on_hover_text(hover);
}

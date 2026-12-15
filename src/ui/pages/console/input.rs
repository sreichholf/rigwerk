use eframe::egui;
use egui::{CornerRadius, Rect, Sense, Stroke, Vec2};

use super::{group_label_in, level_block, strip_detail, strip_parts, LevelBlock, StripLayout};
use crate::app::file_input::{file_name, InputSource};
use crate::app::screen::{SetupSection, Sheet};
use crate::app::settings::{rate_label, INPUT_GAIN_MAX_DB, INPUT_GAIN_MIN_DB};
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::theme::{control_face, focus_ring, font, palette, TypeRole, FOCUS_RING_RADIUS};
use crate::ui::widgets::{
    asio_panel_chip, chip, disabled_reason, fit_text, horizontal_meter, key_steps, lit_button,
    lit_button_width, palette_focus, popover, row_info, slider_access, text_width, FaderRange,
};
use rigwerk_audio::{AsioPanelSide, EngineState};

const SCOPE_H: f32 = 56.0;
const PLAY_SIZE: f32 = 32.0;
const POSITION_H: f32 = 16.0;
const POSITION_STEP: f64 = 0.01;

pub(super) fn source_switch_widths(
    available: f32,
    natural: [f32; 2],
    fill: bool,
    gap: f32,
) -> [f32; 2] {
    if !fill && natural[0] + natural[1] + gap <= available + 0.5 {
        return natural;
    }
    let half = ((available - gap) / 2.0).max(0.0);
    [half, half]
}

impl RigWerkApp {
    /// *File* in the accent while a file plays into the paths.
    pub(super) fn input_group_label(&self, ui: &egui::Ui, at: egui::Pos2) -> f32 {
        let colours = palette(ui.ctx());
        if self.file_input.is_file() {
            group_label_in(ui, at, &t!("common.file"), colours.accent_text)
        } else {
            group_label_in(ui, at, &t!("common.input"), colours.text3)
        }
    }

    pub(super) fn input_strip(&mut self, ui: &mut egui::Ui, rect: Rect, layout: StripLayout) {
        let (mut top, mut bottom) = strip_parts(ui, rect, layout);
        self.input_source_switch(&mut top, false);
        if self.file_input.is_file() {
            self.input_file_name(&mut top);
        } else {
            self.input_device_name(&mut top);
        }
        if layout.sheet_open {
            horizontal_meter(
                &mut top,
                self.meters.in_l.max(self.meters.in_r),
                &t!("common.name_meter", name = t!("common.input")),
            );
        }

        top.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for index in 0..2 {
                let _ = self.input_channel_chip(ui, index);
            }
        });
        if self.file_input.is_file() {
            self.input_file_transport(&mut top);
        }

        let scope = self.mini_scope(&mut top);
        if scope.clicked() {
            self.open_sheet(Sheet::Scope);
        }

        if !self.file_input.is_file() {
            self.input_driver_panel(&mut top);
        }

        let mut events = level_block(
            &mut bottom,
            layout,
            &LevelBlock {
                id: egui::Id::unique("console_input_meter"),
                levels: &[self.meters.in_l, self.meters.in_r],
                level_db: self.input_gain,
                range: FaderRange {
                    min_db: INPUT_GAIN_MIN_DB,
                    max_db: INPUT_GAIN_MAX_DB,
                },
                name: &t!("common.input_gain"),
                show_scale: true,
                mute: None,
                solo: None,
                pan: None,
                dim: false,
                trim_line: None,
            },
        );
        if let Some(gain) = events.level.take() {
            self.set_input_gain(gain);
        }
    }

    /// The device's name, to Setup › Devices, and its driver line.
    pub(super) fn input_device_name(&mut self, ui: &mut egui::Ui) {
        let colours = palette(ui.ctx());
        let device = self.active_input().clone();
        let name_font = font(Face::SansMedium, TypeRole::Control);
        let marked = self.anchor_severity(crate::app::issues::Anchor::Input);
        let name = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let room = ui.available_width() - if marked.is_some() { 18.0 } else { 0.0 };
                let shown = fit_text(ui, &device.name, &name_font, room.max(8.0));
                let name = ui
                    .scope(|ui| {
                        ui.spacing_mut().button_padding = Vec2::new(3.0, 1.0);
                        crate::ui::theme::tune_ghost_visuals(ui);
                        ui.add(
                            egui::Button::new(
                                egui::RichText::new(shown)
                                    .font(name_font.clone())
                                    .color(colours.text),
                            )
                            .frame_when_inactive(false),
                        )
                    })
                    .inner
                    .on_hover_text(
                        t!("console.input.device_hover", name = device.name).to_string(),
                    );
                if let Some(severity) = marked {
                    issue_marker(ui, severity, &t!("console.input.issue"));
                }
                name
            })
            .inner;
        row_info(
            &name,
            egui::Role::Button,
            true,
            device.name.clone(),
            None,
            None,
        );
        if name.clicked() {
            self.open_setup(SetupSection::Devices);
        }
        strip_detail(
            ui,
            &t!(
                "common.backend_channels_ch",
                backend = device.backend,
                channels = device.channels.max(1)
            ),
        );
    }

    /// Device or File.  The device stays the clock either way.  `fill`
    /// splits the row's width between the two.
    pub(super) fn input_source_switch(&mut self, ui: &mut egui::Ui, fill: bool) {
        let mut choice = usize::from(self.file_input.is_file());
        let device = t!("console.input.device");
        let file = t!("common.file");
        let device_hint = t!("console.input.device_hint");
        let file_hint = t!("console.input.file_hint");
        let options = [(device, device_hint), (file, file_hint)];
        let height = crate::ui::widgets::CONTROL_H;
        let gap = 4.0;
        let natural = [
            lit_button_width(ui, &options[0].0),
            lit_button_width(ui, &options[1].0),
        ];
        let widths = source_switch_widths(ui.available_width(), natural, fill, gap);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (index, (label, hint)) in options.iter().enumerate() {
                let size = Vec2::new(widths[index], height);
                let response = lit_button(ui, choice == index, label, size);
                row_info(
                    &response,
                    egui::Role::RadioButton,
                    true,
                    label.as_ref(),
                    Some(choice == index),
                    None,
                );
                if response.on_hover_text(hint.as_ref()).clicked() && choice != index {
                    choice = index;
                    self.set_input_source(if choice == 1 {
                        InputSource::File
                    } else {
                        InputSource::Device
                    });
                }
            }
        });
    }

    /// In 1 or In 2.  A mono file has no In 2.
    pub(super) fn input_channel_chip(&mut self, ui: &mut egui::Ui, index: usize) -> egui::Response {
        let label = ["In 1", "In 2"][index];
        let present = self.file_input.carries(index);
        let mut on = self.input_channels[index] && present;
        // One width for every channel, wide enough for a two-digit channel.
        let size = Vec2::new(lit_button_width(ui, "In 88"), crate::ui::widgets::CONTROL_H);
        let response = ui
            .add_enabled_ui(present, |ui| {
                let response = lit_button(ui, on, label, size);
                row_info(
                    &response,
                    egui::Role::Button,
                    ui.is_enabled(),
                    label,
                    Some(on),
                    None,
                );
                response
            })
            .inner
            .on_disabled_hover_text(t!("console.input.mono_only"));
        if response.clicked() {
            on = !on;
            self.set_input_channel(index, on);
        }
        response
    }

    /// The file's name with its menu, and what it is.
    pub(super) fn input_file_name(&mut self, ui: &mut egui::Ui) {
        let colours = palette(ui.ctx());
        let name = self.file_input.file().map_or_else(
            || t!("console.input.no_file").to_string(),
            |file| file_name(&file.path),
        );
        let name_font = font(Face::SansMedium, TypeRole::Control);
        let caret = " ▾";
        let room = ui.available_width() - text_width(ui, caret, &name_font) - 8.0;
        let shown = fit_text(ui, &name, &name_font, room.max(8.0));
        let button = ui
            .scope(|ui| {
                ui.spacing_mut().button_padding = Vec2::new(3.0, 1.0);
                crate::ui::theme::tune_ghost_visuals(ui);
                ui.add(
                    egui::Button::new(
                        egui::RichText::new(format!("{shown}{caret}"))
                            .font(name_font)
                            .color(colours.text),
                    )
                    .frame_when_inactive(false),
                )
            })
            .inner
            .on_hover_text(t!("console.input.file_hover", name = name).to_string());
        row_info(&button, egui::Role::Button, true, name, None, None);
        popover(ui, &button, |ui| self.input_file_menu(ui));

        let resampled = self.file_input.resampled_to();
        let detail = match self.file_input.file() {
            Some(file) => if resampled.is_some() {
                t!(
                    "console.input.file_detail_resampled",
                    channels = file.channels,
                    rate = rate_label(file.rate)
                )
            } else {
                t!(
                    "console.input.file_detail",
                    channels = file.channels,
                    rate = rate_label(file.rate)
                )
            }
            .to_string(),
            None => t!("console.input.no_file_hint").to_string(),
        };
        let shown = strip_detail(ui, &detail);
        if let Some(run_rate) = resampled {
            shown.on_hover_text(
                t!("console.input.resampled_hover", rate = rate_label(run_rate)).to_string(),
            );
        }
    }

    fn input_file_menu(&mut self, ui: &mut egui::Ui) {
        let colours = palette(ui.ctx());
        ui.set_min_width(220.0);
        let item = |text: &str| {
            egui::RichText::new(text)
                .font(font(Face::Sans, TypeRole::Control))
                .color(colours.text)
        };
        if ui.button(item(&t!("console.input.open_file"))).clicked() {
            ui.close();
            self.browse_input_file();
            return;
        }
        let takes = self.recent_dry_takes();
        if !takes.is_empty() {
            ui.separator();
            ui.label(
                egui::RichText::new(t!("console.input.recent_takes"))
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.text3),
            );
            for take in takes {
                if ui
                    .button(item(&file_name(&take)))
                    .on_hover_text(take.display().to_string())
                    .clicked()
                {
                    ui.close();
                    self.load_input_file(&take);
                    return;
                }
            }
        }
        ui.separator();
        let has_folder = self.input_file_folder().is_some();
        let show = t!("console.input.show_in_folder");
        let button = ui.add_enabled(has_folder, egui::Button::new(item(&show)));
        let button = if has_folder {
            button
        } else {
            disabled_reason(button, &t!("console.input.no_folder"))
        };
        if button.clicked() {
            ui.close();
            self.show_input_file_in_folder();
        }
    }

    /// Play/pause, Loop, the position bar and `elapsed / length`, then why
    /// the last open failed.
    pub(super) fn input_file_transport(&mut self, ui: &mut egui::Ui) {
        let colours = palette(ui.ctx());
        let loaded = self.file_input.file().is_some();
        let running = self.engine_state() == EngineState::Running;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let play = play_button(ui, self.file_input.status.playing, loaded && running);
            let play = if !loaded {
                disabled_reason(play, &t!("console.input.play_no_file"))
            } else if !running {
                disabled_reason(play, &t!("console.input.play_no_bridge"))
            } else {
                play
            };
            if play.clicked() {
                self.toggle_input_file_playing();
            }
            let mut looping = self.file_input.looping;
            if chip(ui, &mut looping, &t!("console.input.loop"))
                .on_hover_text(t!("console.input.loop_hover"))
                .changed()
            {
                self.set_input_file_loop(looping);
            }
        });
        let time = self.file_input.time_line();
        if let Some(fraction) = position_bar(
            ui,
            self.file_input.progress(),
            self.file_input.file().is_some(),
            &time,
        ) {
            self.seek_input_file(fraction);
        }
        ui.label(
            egui::RichText::new(time)
                .font(font(Face::Mono, TypeRole::Secondary))
                .color(colours.text2),
        );
        if let Some(problem) = self.file_input.error.clone() {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(problem)
                        .font(font(Face::Sans, TypeRole::Secondary))
                        .color(colours.error_text),
                )
                .wrap(),
            );
        }
    }

    pub(super) fn mini_scope(&self, ui: &mut egui::Ui) -> egui::Response {
        let colours = palette(ui.ctx());
        let width = ui.available_width();
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, SCOPE_H), Sense::click());
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, CornerRadius::same(3), colours.well);
        if response.hovered() || response.is_pointer_button_down_on() {
            // The card's clip ends at the scope's right edge; an inside
            // stroke there would lose its last column.
            ui.painter().with_clip_rect(rect.expand(1.0)).rect_stroke(
                rect,
                CornerRadius::same(3),
                Stroke::new(1.0, colours.accent),
                egui::StrokeKind::Inside,
            );
        }
        painter.hline(
            rect.x_range(),
            rect.center().y,
            Stroke::new(1.0, colours.line),
        );
        // The input strip shows the input only.  The output follows each
        // path's gate and reads as the input here; the sheet overlays both.
        let samples = &self.meters.scope_in;
        let running = matches!(self.engine_state(), EngineState::Running);
        let zoom = self.meters.scope_zoom();
        if running && !samples.is_empty() {
            let count = samples.len().max(2);
            let points: Vec<egui::Pos2> = samples
                .iter()
                .enumerate()
                .map(|(index, sample)| {
                    let x = rect.left() + rect.width() * index as f32 / (count - 1) as f32;
                    let y =
                        rect.center().y - (sample * zoom).clamp(-1.0, 1.0) * rect.height() * 0.45;
                    egui::pos2(x, y)
                })
                .collect();
            painter.add(egui::Shape::line(points, Stroke::new(1.0, colours.meter)));
        }
        let mut label = running
            .then(|| self.meters.scope_zoom_label())
            .flatten()
            .map(|step| format!("×{step}"));
        if matches!(self.engine_state(), EngineState::Preview) {
            label = Some(t!("widgets.engine.demo").into_owned());
        }
        if let Some(label) = &label {
            painter.text(
                rect.right_top() + Vec2::new(-4.0, 3.0),
                egui::Align2::RIGHT_TOP,
                label,
                font(Face::Mono, TypeRole::Micro),
                colours.text3,
            );
        }
        row_info(
            &response,
            egui::Role::Button,
            true,
            t!("common.scope"),
            None,
            label,
        );
        if response.has_focus() {
            ui.painter().with_clip_rect(rect.expand(1.0)).rect_stroke(
                rect,
                CornerRadius::same(FOCUS_RING_RADIUS),
                focus_ring(palette(ui.ctx())),
                egui::StrokeKind::Inside,
            );
        }
        response.on_hover_text(t!("console.input.scope_hover"))
    }

    /// Disabled until the bridge runs on that driver, with the reason on hover.
    pub(super) fn input_driver_panel(&mut self, ui: &mut egui::Ui) {
        let side = AsioPanelSide::Input;
        if let Some(ready) = self.driver_panel(side) {
            if asio_panel_chip(
                ui,
                ready,
                &t!("common.driver_panel"),
                true,
                &t!("console.input.driver_panel_off"),
                &t!("console.input.driver_panel_hover"),
            ) {
                self.request_asio_panel(side);
            }
        }
    }
}

/// Painted: the bundled faces lack the play and pause glyphs.
fn play_button(ui: &mut egui::Ui, playing: bool, enabled: bool) -> egui::Response {
    let colours = palette(ui.ctx());
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(PLAY_SIZE), sense);
    let (fill, stroke, ink) = control_face(
        colours,
        playing,
        enabled && response.hovered(),
        enabled && response.is_pointer_button_down_on(),
        colours.slot,
        if enabled { colours.text } else { colours.text3 },
    );
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(3), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, stroke),
        egui::StrokeKind::Inside,
    );
    let centre = rect.center();
    if playing {
        for dx in [-3.5, 3.5] {
            painter.rect_filled(
                Rect::from_center_size(centre + Vec2::new(dx, 0.0), Vec2::new(4.0, 12.0)),
                CornerRadius::same(1),
                ink,
            );
        }
    } else {
        painter.add(egui::Shape::convex_polygon(
            vec![
                centre + Vec2::new(-4.0, -6.5),
                centre + Vec2::new(6.5, 0.0),
                centre + Vec2::new(-4.0, 6.5),
            ],
            ink,
            Stroke::NONE,
        ));
    }
    let name = if playing {
        t!("console.input.pause")
    } else {
        t!("console.input.play")
    };
    row_info(&response, egui::Role::Button, enabled, name, None, None);
    // A hover sense keeps this response enabled to egui even when the button
    // is logically disabled; the caller's reason takes the normal hover path.
    if enabled {
        response.on_hover_text(if playing {
            t!("console.input.pause_hover")
        } else {
            t!("console.input.play_hover")
        })
    } else {
        response
    }
}

/// The result is the fraction of the file to seek to.
fn position_bar(ui: &mut egui::Ui, progress: f32, enabled: bool, time: &str) -> Option<f32> {
    ui.add_enabled_ui(enabled, |ui| file_position_slider(ui, progress, time))
        .inner
}

fn file_position_slider(ui: &mut egui::Ui, progress: f32, time: &str) -> Option<f32> {
    let enabled = ui.is_enabled();
    let colours = palette(ui.ctx());
    let width = ui.available_width().max(8.0);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, POSITION_H), Sense::click_and_drag());
    let painter = ui.painter();
    let track = Rect::from_center_size(rect.center(), Vec2::new(width, 4.0));
    painter.rect_filled(track, CornerRadius::same(2), colours.well);
    if enabled {
        let x = track.left() + track.width() * progress.clamp(0.0, 1.0);
        painter.rect_filled(
            Rect::from_min_max(track.min, egui::pos2(x, track.bottom())),
            CornerRadius::same(2),
            colours.accent,
        );
        let radius = if response.hovered() || response.dragged() {
            6.0
        } else {
            5.0
        };
        painter.circle_filled(egui::pos2(x, rect.center().y), radius, colours.accent);
    }
    palette_focus(ui, &response, rect);
    slider_access(
        ui,
        &response,
        &t!("console.input.position"),
        f64::from(progress),
        0.0,
        1.0,
        POSITION_STEP,
        time,
    );
    if !enabled {
        disabled_reason(response, &t!("console.input.seek_no_file"));
        return None;
    }
    if response.clicked() || response.dragged() {
        if let Some(pointer) = response.interact_pointer_pos() {
            return Some(((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0));
        }
    }
    let (steps, _, set_value) = key_steps(ui, &response, false);
    let next = set_value
        .filter(|value| value.is_finite())
        .unwrap_or_else(|| f64::from(progress) + f64::from(steps) * POSITION_STEP)
        .clamp(0.0, 1.0) as f32;
    (next != progress).then_some(next)
}

pub(super) fn issue_marker(
    ui: &mut egui::Ui,
    severity: crate::app::issues::IssueSeverity,
    hover: &str,
) {
    let colours = palette(ui.ctx());
    let colour = match severity {
        crate::app::issues::IssueSeverity::Error => colours.error,
        crate::app::issues::IssueSeverity::Warning => colours.warn,
    };
    ui.label(
        egui::RichText::new("▲")
            .font(font(Face::Sans, TypeRole::Secondary))
            .color(colour),
    )
    .on_hover_text(hover);
}

#[cfg(test)]
mod tests;

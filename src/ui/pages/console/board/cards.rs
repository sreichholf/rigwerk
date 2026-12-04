//! `channel_rects` and `output_rects` feed both the probe layout and the
//! painted board, so the two passes must agree.

use eframe::egui;
use egui::{Layout, Rect, Sense, UiBuilder, Vec2};

use super::paint;
use crate::app::screen::{SetupSection, Sheet};
use crate::app::settings::{INPUT_GAIN_MAX_DB, INPUT_GAIN_MIN_DB};
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, tune_ghost_visuals, TypeRole};
use crate::ui::widgets::{
    format_db, horizontal_meter, row_info, styled_slider, FaderRange, SliderStyle,
};

pub(super) const MASTER_W: f32 = 240.0;
pub(super) const MASTER_H: f32 = 96.0;
pub(super) const OUTPUT_H: f32 = 160.0;
pub(super) const OUTPUT_GAP: f32 = 10.0;
/// The left margin the master bus runs in.
pub(super) const OUTPUT_INSET: f32 = 30.0;
const CHANNEL_H: f32 = 32.0;

#[derive(Default)]
struct LevelEvent {
    level: Option<f32>,
    mute: bool,
}

pub(super) fn input(app: &mut RigWerkApp, ui: &mut egui::Ui, rect: Rect) {
    let colours = palette(ui.ctx());
    let device = app.active_input().clone();
    let mut body = card_body(ui, rect);
    let marked = app.anchor_severity(crate::app::issues::Anchor::Input);
    let name_font = font(Face::SansMedium, TypeRole::Control);
    let name = body
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let room = ui.available_width() - if marked.is_some() { 18.0 } else { 0.0 };
            let shown = crate::ui::widgets::fit_text(ui, &device.name, &name_font, room.max(8.0));
            // `frame(false)` drops the hover frame along with the rest frame.  The
            // padding keeps the slot highlight on the name.
            let name = ui
                .scope(|ui| {
                    ui.spacing_mut().button_padding = Vec2::new(3.0, 1.0);
                    tune_ghost_visuals(ui);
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
                .on_hover_text(format!("{}: open Setup › Devices", device.name));
            if let Some(severity) = marked {
                super::super::input::issue_marker(ui, severity, "The input has an issue");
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
        app.open_setup(SetupSection::Devices);
    }
    body.label(
        egui::RichText::new(format!(
            "{} · {} ch",
            device.backend,
            device.channels.max(1)
        ))
        .font(font(Face::Sans, TypeRole::Secondary))
        .color(colours.text3),
    );
    for (index, label) in ["In 1", "In 2"].into_iter().enumerate() {
        body.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let mut on = app.input_channels[index];
            if crate::ui::widgets::chip(ui, &mut on, label).changed() {
                app.set_input_channel(index, on);
            }
        });
    }
    let scope = app.mini_scope(&mut body);
    if scope.clicked() {
        app.open_sheet(Sheet::Scope);
    }
    app.input_driver_panel(&mut body);
    let levels = [app.meters.in_l, app.meters.in_r];
    for (level, side) in levels.iter().zip(["left", "right"]) {
        horizontal_meter(&mut body, *level, &format!("Input meter {side}"));
    }
    let event = level_row(
        &mut body,
        app.input_gain,
        FaderRange {
            min_db: INPUT_GAIN_MIN_DB,
            max_db: INPUT_GAIN_MAX_DB,
        },
        "Input gain",
        None,
    );
    if let Some(gain) = event.level {
        app.set_input_gain(gain);
    }
}

pub(super) fn master(app: &mut RigWerkApp, ui: &mut egui::Ui, rect: Rect) {
    let colours = palette(ui.ctx());
    let mut body = card_body(ui, rect);
    let marked = app.anchor_severity(crate::app::issues::Anchor::Master);
    body.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let reserve = if marked.is_some() { 18.0 } else { 0.0 };
        ui.scope(|ui| {
            ui.set_max_width((ui.available_width() - reserve).max(8.0));
            ui.label(
                egui::RichText::new("Master")
                    .font(font(Face::SansMedium, TypeRole::Control))
                    .color(colours.text),
            );
        });
        if let Some(severity) = marked {
            super::super::input::issue_marker(ui, severity, "The master has an issue");
        }
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            let count = app.path_slots().len();
            let paths = if count == 1 {
                "1 path".to_owned()
            } else {
                format!("{count} paths")
            };
            ui.label(
                egui::RichText::new(paths)
                    .font(font(Face::Mono, TypeRole::GridHeader))
                    .color(colours.text3),
            );
        });
    });
    let levels = [app.meters.out_l, app.meters.out_r];
    horizontal_meter(
        &mut body,
        crate::app::output_devices::loudest(&levels, levels.len()),
        "Master meter",
    );
    let event = level_row(
        &mut body,
        app.output_gain,
        FaderRange {
            min_db: crate::app::settings::OUTPUT_GAIN_MIN_DB,
            max_db: crate::app::settings::OUTPUT_GAIN_MAX_DB,
        },
        "Master",
        Some(app.mute),
    );
    if let Some(level) = event.level {
        app.set_master_level(level);
    }
    if event.mute {
        app.toggle_mute();
    }
}

pub(super) fn output(app: &mut RigWerkApp, ui: &mut egui::Ui, device: usize, rect: Rect) {
    let colours = palette(ui.ctx());
    let Some(row) = app.output_device_rows().get(device).cloned() else {
        return;
    };
    let strip = ui.allocate_rect(rect, Sense::click());
    paint::card(ui, rect, colours.strip, colours.line, 10);
    let inner = rect.shrink2(Vec2::new(10.0, 8.0));
    let mut body = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(egui::Align::Min)),
    );
    body.shrink_clip_rect(inner);
    body.spacing_mut().item_spacing.y = 4.0;

    let badge = app.output_badge(device);
    let marked = app.anchor_severity(crate::app::issues::Anchor::Output(device));
    let buffer = app.output_buffer_line(device);
    body.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let reserve = if marked.is_some() { 18.0 } else { 0.0 };
        let badge_w = crate::ui::widgets::text_width(
            ui,
            badge.label(),
            &font(Face::SansMedium, TypeRole::GridHeader),
        ) + 18.0;
        let hover = format!(
            "{} · {} · {} · {buffer}",
            row.name,
            badge.label(),
            row.backend
        );
        ui.scope(|ui| {
            ui.set_max_width((ui.available_width() - reserve - badge_w).max(8.0));
            let shown = crate::ui::widgets::fit_text(
                ui,
                &row.name,
                &font(Face::SansMedium, TypeRole::Control),
                ui.available_width(),
            );
            ui.label(
                egui::RichText::new(shown)
                    .font(font(Face::SansMedium, TypeRole::Control))
                    .color(colours.text),
            )
            .on_hover_text(hover);
        });
        super::super::output::badge_chip(ui, badge);
        if let Some(severity) = marked {
            super::super::input::issue_marker(ui, severity, "This output has an issue");
        }
    });

    body.horizontal(|ui| {
        app.plays_dots(ui, device, true);
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            let on = app.metronome_on(device);
            if super::super::output::metronome_toggle(ui, on, true).clicked() {
                app.toggle_metronome(device);
            }
        });
    });
    let detail_font = font(Face::Sans, TypeRole::GridHeader);
    for line in [
        buffer.clone(),
        super::super::output::loudness_line(row.loudness),
    ] {
        body.label(
            egui::RichText::new(crate::ui::widgets::fit_text(
                &body,
                &line,
                &detail_font,
                body.available_width(),
            ))
            .font(detail_font.clone())
            .color(colours.text3),
        );
    }
    super::super::output::limiter_bar(&mut body, row.reduction_db);

    let trim = super::super::trim_line("trim", row.settings.loudness.trim_db);
    if let Some(text) = trim {
        let text_font = font(Face::Mono, TypeRole::GridHeader);
        let response = body.add(
            egui::Label::new(
                egui::RichText::new(text.clone())
                    .font(text_font)
                    .color(colours.accent),
            )
            .sense(Sense::click()),
        );
        row_info(&response, egui::Role::Button, true, text, None, None);
        if response.clicked() {
            app.open_sheet(Sheet::Output { output: device });
        }
    }

    let meters: &[f32] = match row.extra_output_index {
        None => &app.meters.out_channels,
        Some(index) => &app.meters.extra_output_channels[index],
    };
    let levels: Vec<f32> = meters.iter().take(row.channels).copied().collect();
    horizontal_meter(
        &mut body,
        crate::app::output_devices::loudest(&levels, row.channels),
        &format!("{} meter", row.name),
    );
    let event = level_row(
        &mut body,
        row.settings.level_db,
        FaderRange {
            min_db: rigwerk_audio::DEVICE_LEVEL_MIN_DB,
            max_db: rigwerk_audio::DEVICE_LEVEL_MAX_DB,
        },
        &row.name,
        Some(row.settings.mute),
    );
    if let Some(level) = event.level {
        app.set_output_level(device, level);
    }
    if event.mute {
        app.set_output_mute(device, !row.settings.mute);
    }

    row_info(
        &strip,
        egui::Role::Button,
        true,
        format!("{} output", row.name),
        None,
        None,
    );
    if strip.clicked() {
        app.open_sheet(Sheet::Output { output: device });
    }
}

const VALUE_W: f32 = 56.0;

fn level_row(
    ui: &mut egui::Ui,
    value_db: f32,
    range: FaderRange,
    name: &str,
    mute: Option<bool>,
) -> LevelEvent {
    let colours = palette(ui.ctx());
    let mut event = LevelEvent::default();
    let mut value = value_db;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let gap = ui.spacing().item_spacing.x;
        let toggle_w = if mute.is_some() { 28.0 + gap } else { 0.0 };
        let slider_w = (ui.available_width() - VALUE_W - gap - toggle_w).max(40.0);
        let label = format!("{name} level");
        let shown = format_db(value, 1);
        if styled_slider(
            ui,
            &mut value,
            range.min_db,
            range.max_db,
            0.1,
            SliderStyle::named(colours.meter, label)
                .value(shown)
                .width(slider_w),
        )
        .changed()
        {
            event.level = Some(value);
        }
        ui.allocate_ui_with_layout(
            Vec2::new(VALUE_W, 22.0),
            Layout::right_to_left(egui::Align::Center),
            |ui| {
                ui.label(
                    egui::RichText::new(format_db(value, 1))
                        .font(font(Face::Mono, TypeRole::GridHeader))
                        .color(colours.text2),
                );
            },
        );
        if let Some(on) = mute {
            let response = super::super::toggle_visual(ui, on, "M");
            row_info(&response, egui::Role::Button, true, "M", Some(on), None);
            if response.on_hover_text(format!("Mute {name}")).clicked() {
                event.mute = true;
            }
        }
    });
    event
}

fn card_body(ui: &mut egui::Ui, rect: Rect) -> egui::Ui {
    let colours = palette(ui.ctx());
    ui.allocate_rect(rect, Sense::hover());
    paint::card(ui, rect, colours.strip, colours.line, 10);
    let inner = rect.shrink2(Vec2::new(10.0, 8.0));
    let mut body = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(egui::Align::Min)),
    );
    body.shrink_clip_rect(inner);
    body.spacing_mut().item_spacing.y = 4.0;
    body
}

pub(super) fn channel_rects(input: &Rect) -> Vec<Rect> {
    (0..2)
        .map(|index| {
            Rect::from_min_size(
                egui::pos2(
                    input.left() + 10.0,
                    input.top() + 52.0 + index as f32 * (CHANNEL_H + 4.0),
                ),
                Vec2::new((input.width() - 20.0).max(1.0), CHANNEL_H),
            )
        })
        .collect()
}

pub(super) fn output_rects(master: &Rect, column_right: f32, count: usize) -> Vec<Rect> {
    let left = master.left() + OUTPUT_INSET;
    let width = (column_right - left).max(48.0);
    let top = master.bottom() + 16.0;
    (0..count)
        .map(|index| {
            Rect::from_min_size(
                egui::pos2(left, top + index as f32 * (OUTPUT_H + OUTPUT_GAP)),
                Vec2::new(width, OUTPUT_H),
            )
        })
        .collect()
}

pub(super) fn add_path(app: &mut RigWerkApp, ui: &mut egui::Ui, rect: Rect) {
    app.add_path_bar(ui, rect);
}

pub(super) fn add_output(app: &mut RigWerkApp, ui: &mut egui::Ui, rect: Rect) {
    app.add_output_bar(ui, rect);
}

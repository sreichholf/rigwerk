//! The pitch sheet.  Off takes the stage and its latency out; on shifts the
//! sound.  [`RigWerkApp::apply_pitch`] clamps; the widgets do not.

use std::borrow::Cow;

use eframe::egui;
use egui::{Align, Layout, RichText, Vec2};

use crate::app::screen::format_ms;
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, Palette, TypeRole};
use crate::ui::widgets::{
    segmented_hinted, segmented_with_tips, styled_slider, OutlineButton, SliderStyle, CONTROL_H,
};
use rigwerk_audio::{
    PitchEngine, PitchMode, PitchSettings, PITCH_MAX_CENTS, PITCH_MAX_DELAY_MS,
    PITCH_MAX_SEMITONES, PITCH_MIN_CENTS, PITCH_MIN_DELAY_MS, PITCH_MIN_SEMITONES,
};

const LABEL_W: f32 = 96.0;
const VALUE_W: f32 = 72.0;
const ROW_H: f32 = 28.0;
/// The sliders' column at most; wider only stretches the tracks.
pub(super) const MAX_CONTROLS_W: f32 = 640.0;

pub(crate) fn reset_hint() -> Cow<'static, str> {
    t!("sheets.pitch.reset_hint")
}

pub(crate) fn use_hint() -> Cow<'static, str> {
    t!("sheets.pitch.use_hint")
}

pub(crate) fn summary(latency: &str) -> String {
    t!("sheets.pitch.summary", latency = latency).to_string()
}

fn semitones_hint() -> Cow<'static, str> {
    t!("sheets.pitch.semitones_hint")
}

fn cents_hint() -> Cow<'static, str> {
    t!("sheets.pitch.cents_hint")
}

fn wet_hint() -> Cow<'static, str> {
    t!("sheets.pitch.wet_hint")
}

fn engine_hint() -> Cow<'static, str> {
    t!("sheets.pitch.engine_hint")
}

fn engine_name(index: usize) -> Cow<'static, str> {
    match index {
        0 => t!("sheets.pitch.tight"),
        _ => t!("sheets.pitch.spectral"),
    }
}

fn engine_state_hint(index: usize) -> Cow<'static, str> {
    match index {
        0 => t!("sheets.pitch.tight_hint"),
        _ => t!("sheets.pitch.spectral_hint"),
    }
}

fn mode_hint_text() -> Cow<'static, str> {
    t!("sheets.pitch.mode_hint")
}

fn mode_name(index: usize) -> Cow<'static, str> {
    match index {
        0 => t!("sheets.pitch.ultrafast"),
        1 => t!("sheets.pitch.balanced"),
        _ => t!("sheets.pitch.sustain"),
    }
}

fn mode_delay(index: usize) -> Cow<'static, str> {
    match index {
        0 => t!("sheets.pitch.delay_ultrafast"),
        1 => t!("sheets.pitch.delay_balanced"),
        _ => t!("sheets.pitch.delay_sustain"),
    }
}

fn mode_use(index: usize) -> Cow<'static, str> {
    match index {
        0 => t!("sheets.pitch.use_ultrafast"),
        1 => t!("sheets.pitch.use_balanced"),
        _ => t!("sheets.pitch.use_sustain"),
    }
}

fn rating_name(index: usize) -> Cow<'static, str> {
    match index {
        0 => t!("sheets.pitch.rating_held"),
        1 => t!("sheets.pitch.rating_palm_mutes"),
        _ => t!("sheets.pitch.rating_feel"),
    }
}

/// Out of five, in [`rating_name`] order, from the spectral bench
/// (`docs/spectral-plan.md`): held-note wobble, the release and pre-echo of
/// stops and chugs, and the delay.
const MODE_RATINGS: [[u8; 3]; 3] = [[2, 5, 5], [4, 4, 4], [5, 1, 2]];
pub(crate) fn delay_hint() -> Cow<'static, str> {
    t!("sheets.pitch.delay_hint")
}

/// The settings' engine.  Destructured, so the UI's `.engine` scan
/// (`src/tests.rs`) keeps meaning the app's engine field.
pub(crate) fn engine_of(pitch: PitchSettings) -> PitchEngine {
    let PitchSettings { engine, .. } = pitch;
    engine
}

fn engine_index(engine: PitchEngine) -> usize {
    PitchEngine::ALL
        .iter()
        .position(|&e| e == engine)
        .unwrap_or(0)
}

/// What the mode is for and what it gives up.
pub(crate) fn mode_hint(mode: PitchMode) -> String {
    let i = mode_index(mode);
    t!(
        "sheets.pitch.mode_line",
        name = mode_name(i),
        delay = mode_delay(i),
        usage = mode_use(i)
    )
    .to_string()
}

/// A mode's hover card: its delay, its ratings and its use.
fn mode_tip(ui: &mut egui::Ui, index: usize) {
    let colours = palette(ui.ctx());
    ui.vertical(|ui| {
        ui.set_max_width(300.0);
        ui.label(
            RichText::new(t!(
                "sheets.pitch.mode_card",
                name = mode_name(index),
                delay = mode_delay(index)
            ))
            .font(font(Face::Sans, TypeRole::Control))
            .color(colours.text),
        );
        ui.add_space(4.0);
        egui::Grid::new(("pitch_mode_ratings", index))
            .num_columns(2)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                for (rating_index, &rating) in MODE_RATINGS[index].iter().enumerate() {
                    ui.label(
                        RichText::new(rating_name(rating_index))
                            .font(font(Face::Sans, TypeRole::Secondary))
                            .color(colours.text2),
                    );
                    rating_dots(ui, rating, colours);
                    ui.end_row();
                }
            });
        ui.add_space(4.0);
        hint(ui, &mode_use(index), colours);
    });
}

/// `rating` of five dots, filled from the left.
fn rating_dots(ui: &mut egui::Ui, rating: u8, colours: &Palette) {
    const STEP: f32 = 11.0;
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(5.0 * STEP, 10.0), egui::Sense::hover());
    for i in 0..5u8 {
        let centre = rect.left_center() + Vec2::new(STEP * (f32::from(i) + 0.5), 0.0);
        if i < rating {
            ui.painter().circle_filled(centre, 3.5, colours.accent);
        } else {
            ui.painter()
                .circle_stroke(centre, 3.0, egui::Stroke::new(1.0, colours.line2));
        }
    }
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Label,
            true,
            t!("sheets.pitch.rating", rating = rating).to_string(),
        )
    });
}

fn mode_index(mode: PitchMode) -> usize {
    let of = |mode| PitchMode::ALL.iter().position(|&m| m == mode);
    of(mode).or_else(|| of(PitchMode::default())).unwrap_or(0)
}

/// The header's two states, in their order.
pub(crate) fn states() -> [Cow<'static, str>; 2] {
    [t!("common.on"), t!("common.off")]
}

fn state_hints() -> [Cow<'static, str>; 2] {
    [t!("sheets.pitch.on_hint"), t!("sheets.pitch.off_hint")]
}

/// The header's choice for `pitch`: 0 on, 1 off.
pub(crate) fn state_index(pitch: PitchSettings) -> usize {
    usize::from(!pitch.enabled)
}

/// `pitch` with the header's choice `index` applied.
pub(crate) fn with_state(pitch: PitchSettings, index: usize) -> PitchSettings {
    PitchSettings {
        enabled: index == 0,
        ..pitch
    }
}

/// *On* / *Off* for the sheet header.  The new settings when the choice
/// moved.
pub(crate) fn state_switch(ui: &mut egui::Ui, pitch: PitchSettings) -> Option<PitchSettings> {
    let mut choice = state_index(pitch);
    let states = states();
    let hints = state_hints();
    segmented_hinted(
        ui,
        &mut choice,
        &[&states[0], &states[1]],
        &[&hints[0], &hints[1]],
    )
    .changed()
    .then(|| with_state(pitch, choice))
}

/// A sign for a shift: the real minus, `+` above zero, none at zero.
fn sign(value: f32) -> &'static str {
    if value < 0.0 {
        "−"
    } else if value > 0.0 {
        "+"
    } else {
        ""
    }
}

/// `−2 st`, `0 st`, `+7 st`.
pub(crate) fn format_semitones(semitones: i8) -> String {
    format!(
        "{}{} st",
        sign(f32::from(semitones)),
        semitones.unsigned_abs()
    )
}

/// `−10 ct`, `0 ct`, `+25 ct`, whole cents.
pub(crate) fn format_cents(cents: f32) -> String {
    let cents = cents.round();
    format!("{}{:.0} ct", sign(cents), cents.abs())
}

/// `100 %`.
fn format_wet(wet: f32) -> String {
    format!("{:.0} %", wet * 100.0)
}

/// `4 ms`: the delay is set in whole ms.
fn format_delay(delay_ms: f32) -> String {
    format!("{delay_ms:.0} ms")
}

/// The chain row's mark: the shift (`−2 st`, `−1.95 st` with cents) while
/// on, *Off* while off.
pub(crate) fn row_mark(pitch: PitchSettings) -> String {
    if !pitch.enabled {
        return t!("common.off").to_string();
    }
    let cents = pitch.cents.round();
    if cents == 0.0 {
        return format_semitones(pitch.semitones);
    }
    let shift = f32::from(pitch.semitones) + cents / 100.0;
    format!("{}{:.2} st", sign(shift), shift.abs())
}

/// `pitch` back to the defaults, keeping on and off.
pub(crate) fn reset_pitch(pitch: PitchSettings) -> PitchSettings {
    PitchSettings {
        enabled: pitch.enabled,
        ..PitchSettings::default()
    }
}

impl RigWerkApp {
    pub(crate) fn pitch_sheet(&mut self, ui: &mut egui::Ui, path: usize) {
        let Some(signal) = self.paths.get(path).and_then(Option::as_ref) else {
            return;
        };
        let current = signal.mix.pitch;
        let latency = format_ms(self.pitch_latency_ms(current));
        let summary = summary(&latency);
        let colours = palette(ui.ctx());
        let mut pitch = current;
        let mut reset = false;

        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_H);
            ui.label(
                RichText::new(summary)
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.text3),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if OutlineButton::new(&t!("common.reset"))
                    .show(ui)
                    .on_hover_text(reset_hint())
                    .clicked()
                {
                    pitch = reset_pitch(pitch);
                    reset = true;
                }
            });
        });
        ui.add_space(8.0);

        ui.vertical(|ui| {
            ui.set_width(ui.available_width().min(MAX_CONTROLS_W));
            controls(ui, &mut pitch, colours, path, &latency);
            ui.add_space(6.0);
            let use_hint = match engine_of(current) {
                PitchEngine::Tight => use_hint(),
                PitchEngine::Spectral => mode_hint(current.mode).into(),
            };
            hint(ui, &use_hint, colours);
        });

        if pitch != current {
            self.select_path(path);
            self.apply_pitch(current, pitch, reset);
        }
    }
}

pub(super) fn row(
    ui: &mut egui::Ui,
    name: &str,
    hint: &str,
    value: &str,
    colours: &Palette,
    add: impl FnOnce(&mut egui::Ui, f32),
) {
    let width = ui.available_width();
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
            add(ui, (width - LABEL_W - VALUE_W - 16.0).max(80.0));
            ui.allocate_ui_with_layout(
                Vec2::new(VALUE_W, ROW_H),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.set_width(VALUE_W);
                    ui.label(
                        RichText::new(value)
                            .font(font(Face::Mono, TypeRole::Body))
                            .color(colours.text),
                    );
                },
            );
        },
    );
}

fn controls(
    ui: &mut egui::Ui,
    pitch: &mut PitchSettings,
    colours: &Palette,
    path: usize,
    latency: &str,
) {
    ui.spacing_mut().item_spacing.y = 4.0;
    let hint = semitones_hint();
    let semitones_text = format_semitones(pitch.semitones);
    row(
        ui,
        &t!("sheets.pitch.semitones"),
        &hint,
        &semitones_text,
        colours,
        |ui, width| {
            let buttons_w = 2.0 * (CONTROL_H + 8.0);
            let mut value = f32::from(pitch.semitones);
            let style = SliderStyle::named(colours.accent, t!("sheets.pitch.semitones"))
                .value(semitones_text.clone())
                .width((width - buttons_w).max(80.0));
            styled_slider(
                ui,
                &mut value,
                f32::from(PITCH_MIN_SEMITONES),
                f32::from(PITCH_MAX_SEMITONES),
                1.0,
                style,
            )
            .on_hover_text(&*hint);
            let mut semitones = value.round() as i8;
            let down = t!("sheets.pitch.semitone_down");
            if OutlineButton::new("−")
                .name(&down)
                .enabled(semitones > PITCH_MIN_SEMITONES)
                .show(ui)
                .on_hover_text(&*down)
                .clicked()
            {
                semitones -= 1;
            }
            let up = t!("sheets.pitch.semitone_up");
            if OutlineButton::new("+")
                .name(&up)
                .enabled(semitones < PITCH_MAX_SEMITONES)
                .show(ui)
                .on_hover_text(&*up)
                .clicked()
            {
                semitones += 1;
            }
            pitch.semitones = semitones;
        },
    );
    let hint = cents_hint();
    let cents_text = format_cents(pitch.cents);
    row(
        ui,
        &t!("sheets.pitch.cents"),
        &hint,
        &cents_text,
        colours,
        |ui, width| {
            let style = SliderStyle::named(colours.accent, t!("sheets.pitch.cents"))
                .value(cents_text.clone())
                .width(width);
            styled_slider(
                ui,
                &mut pitch.cents,
                PITCH_MIN_CENTS,
                PITCH_MAX_CENTS,
                1.0,
                style,
            )
            .on_hover_text(&*hint);
        },
    );
    let hint = wet_hint();
    let wet_text = format_wet(pitch.wet);
    row(
        ui,
        &t!("common.wet"),
        &hint,
        &wet_text,
        colours,
        |ui, width| {
            let style = SliderStyle::named(colours.accent, t!("common.wet"))
                .value(wet_text.clone())
                .width(width)
                .reset(rigwerk_audio::PitchSettings::default().wet);
            styled_slider(ui, &mut pitch.wet, 0.0, 1.0, 0.01, style).on_hover_text(&*hint);
        },
    );
    let hint = engine_hint();
    let engine = engine_of(*pitch);
    let mut choice = engine_index(engine);
    let tight = engine == PitchEngine::Tight;
    let engine_value = if tight { "" } else { latency };
    row(
        ui,
        &t!("common.engine"),
        &hint,
        engine_value,
        colours,
        |ui, _| {
            let names = [engine_name(0), engine_name(1)];
            let hints = [engine_state_hint(0), engine_state_hint(1)];
            if segmented_hinted(
                ui,
                &mut choice,
                &[&names[0], &names[1]],
                &[&hints[0], &hints[1]],
            )
            .changed()
            {
                *pitch = PitchSettings {
                    engine: PitchEngine::ALL[choice],
                    ..*pitch
                };
            }
        },
    );
    if !tight {
        let hint = mode_hint_text();
        let mut choice = mode_index(pitch.mode);
        row(ui, &t!("common.mode"), &hint, "", colours, |ui, _| {
            let names = [mode_name(0), mode_name(1), mode_name(2)];
            let names: [&str; 3] = [&names[0], &names[1], &names[2]];
            if segmented_with_tips(ui, &mut choice, &names, &mode_tip).changed() {
                pitch.mode = PitchMode::ALL[choice];
            }
        });
        return;
    }
    // Every delay change dips the path, so a drag applies only on release.
    // The draft is per path, and only the release of a drag (or a click or
    // key on the slider) commits: a sheet closed mid-drag leaves a draft
    // that is dropped, not committed, when the sheet opens again.
    let draft_id = egui::Id::unique(("pitch_delay_draft", path));
    let live = ui.ctx().dragged_id().is_some() || ui.input(|input| input.pointer.any_released());
    let mut delay_ms = ui
        .data(|data| data.get_temp::<f32>(draft_id))
        .filter(|_| live)
        .unwrap_or(pitch.delay_ms);
    let hint = delay_hint();
    let delay_text = format_delay(delay_ms);
    row(
        ui,
        &t!("common.delay"),
        &hint,
        &delay_text,
        colours,
        |ui, width| {
            let style = SliderStyle::named(colours.accent, t!("common.delay"))
                .value(delay_text.clone())
                .width(width)
                .reset(rigwerk_audio::PitchSettings::default().delay_ms);
            let response = styled_slider(
                ui,
                &mut delay_ms,
                PITCH_MIN_DELAY_MS,
                PITCH_MAX_DELAY_MS,
                1.0,
                style,
            )
            .on_hover_text(&*hint);
            if response.dragged() {
                ui.data_mut(|data| data.insert_temp(draft_id, delay_ms));
            } else {
                ui.data_mut(|data| data.remove::<f32>(draft_id));
                if response.drag_stopped() || response.changed() {
                    pitch.delay_ms = delay_ms;
                }
            }
        },
    );
}

pub(super) fn hint(ui: &mut egui::Ui, text: &str, colours: &Palette) {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
        )
        .wrap(),
    );
}

#[cfg(test)]
mod tests;

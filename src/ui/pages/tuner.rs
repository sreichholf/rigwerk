//! The tuner.  It only draws the frame and edits this screen's settings;
//! the analysis lives in `rigwerk_audio::tuner`.

mod gauge;

use std::borrow::Cow;

use eframe::egui;
use egui::{Align, Align2, Color32, CornerRadius, Layout, Rect, RichText, Sense, Stroke, Vec2};

use crate::app::screenshot;
use crate::app::tuner::{
    StringFace, TunerDisplay, TunerListen, REFERENCE_MAX_HZ, REFERENCE_MIN_HZ,
};
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::theme::{control_face, font, palette, Palette, TypeRole};
use crate::ui::widgets::{
    chip, engine_state_label, palette_focus, row_info, segmented, OutlineButton,
};
use rigwerk_audio::{
    cents_to_ratio, note_name, octave, EngineState, TuneState, TunerChannel, TunerFrame,
    TunerTolerance, Tuning, TuningGroup, TUNINGS,
};

/// The strobe row uses it too, so a face sits on its cell.
const STRING_COLUMN_GAP: f32 = 6.0;

/// Copied so the frame stays borrowed while the bar collects edits.
#[derive(Clone, Copy)]
struct View {
    preset: Option<usize>,
    reference_hz: f32,
    channel: TunerChannel,
    display: TunerDisplay,
    listen: TunerListen,
    auto_mute: bool,
    tolerance: TunerTolerance,
}

impl View {
    fn tuning(&self) -> Option<&'static Tuning> {
        self.preset.and_then(|index| TUNINGS.get(index))
    }
}

/// Applied once the frame borrow has ended.
#[derive(Default)]
struct Actions {
    preset: Option<Option<usize>>,
    reference_hz: Option<f32>,
    channel: Option<TunerChannel>,
    display: Option<TunerDisplay>,
    listen: Option<TunerListen>,
    auto_mute: Option<bool>,
    tolerance: Option<TunerTolerance>,
    pin: Option<usize>,
    start: bool,
}

/// The mono reading stays off the All-strings face: a strummed chord's
/// pitch can be a subharmonic of the chord.
struct Lead {
    valid: bool,
    string: Option<usize>,
    /// The face string is a pin.  Single-note listen leaves this false.
    pinned: bool,
    /// The All-strings follow target, even when a pin covers the face.
    /// `None` in single-note listen.
    following: Option<usize>,
    midi: i16,
    cents: f32,
    target_hz: f32,
    detected_hz: f32,
    /// The analysed window's level and the reading's own clarity, so the
    /// meters follow the same reading the big readout shows.
    level_db: f32,
    confidence: f32,
    state: TuneState,
}

impl Lead {
    fn silent() -> Self {
        Self {
            valid: false,
            string: None,
            pinned: false,
            following: None,
            midi: 0,
            cents: 0.0,
            target_hz: 0.0,
            detected_hz: 0.0,
            level_db: -120.0,
            confidence: 0.0,
            state: TuneState::Silent,
        }
    }
}

impl RigWerkApp {
    pub(crate) fn tuner_page(&mut self, ui: &mut egui::Ui) {
        let colours = palette(ui.ctx());
        let view = View {
            preset: self.tuner.tuning,
            reference_hz: self.tuner.reference_hz,
            channel: self.tuner.channel,
            display: self.tuner.display,
            listen: self.tuner.listen,
            auto_mute: self.tuner.auto_mute,
            tolerance: self.tuner.tolerance,
        };
        // A screenshot draws the demo frame even though no bridge is open, so
        // the image shows the tuner rather than its idle state.
        let active = self.screenshot.is_some()
            || matches!(
                self.engine_state(),
                EngineState::Running | EngineState::Preview
            );
        let muted = self.tuner.auto_muted(self.page, self.engine_state());
        let state = self.engine_state();
        let mut actions = Actions::default();

        // The settings bar is pinned, so its controls stay reachable at the
        // minimum window; the body scrolls above it.
        let two_rows = ui.available_width() - 24.0 < BAR_ONE_ROW_MIN;
        let row_h = ui.fonts_mut(|fonts| fonts.row_height(&small_font())) + 4.0 + 32.0;
        // The stopped bar carries one more line under the groups.
        let idle_h = if active {
            0.0
        } else {
            ui.fonts_mut(|fonts| fonts.row_height(&small_font())) + 8.0
        };
        let bar_h = row_h * if two_rows { 2.0 } else { 1.0 }
            + if two_rows { 8.0 } else { 0.0 }
            + 16.0
            + idle_h;
        egui::Panel::bottom("tuner_bar")
            .exact_size(bar_h)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(colours.bg))
            .show(ui, |ui| {
                bottom_bar(ui, &view, active, &mut actions, colours, two_rows);
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(colours.bg))
            .show(ui, |ui| {
                let mut page_scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
                if let Some(offset) = self
                    .screenshot
                    .as_ref()
                    .and_then(|_| screenshot::screenshot_scroll())
                {
                    page_scroll = page_scroll.vertical_scroll_offset(offset);
                }
                page_scroll.show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if muted {
                        muted_strip(ui, colours);
                        ui.add_space(6.0);
                    }

                    {
                        // Decide the face before borrowing the frame.  `follow_face`
                        // writes the remembered string, and `frame` holds that borrow.
                        let face = if view.listen == TunerListen::All && view.preset.is_some() {
                            self.tuner.follow_face()
                        } else {
                            StringFace::default()
                        };
                        let frame = self.tuner.frame();
                        let lead = lead_reading(frame, &view, face);
                        readout(ui, &lead, view.tuning(), active, colours);
                        ui.add_space(4.0);
                        if active {
                            match (view.display, view.listen, view.tuning()) {
                                (TunerDisplay::Strobe, TunerListen::All, Some(tuning)) => {
                                    gauge::strobes(
                                        ui,
                                        &string_gauges(frame, tuning, &lead),
                                        colours,
                                    );
                                }
                                (TunerDisplay::Strobe, _, _) => {
                                    gauge::strobe(ui, lead.cents, lead.state, lead.valid, colours);
                                }
                                (TunerDisplay::Needle, TunerListen::All, Some(tuning)) => {
                                    gauge::needles(
                                        ui,
                                        &string_gauges(frame, tuning, &lead),
                                        view.tolerance.cents(),
                                        colours,
                                    );
                                }
                                (TunerDisplay::Needle, _, _) => gauge::needle(
                                    ui,
                                    lead.cents,
                                    lead.state,
                                    lead.valid,
                                    view.tolerance.cents(),
                                    colours,
                                ),
                            }
                        } else {
                            idle_panel(ui, state, &mut actions, colours);
                        }
                        ui.add_space(6.0);
                        level_and_confidence(ui, &lead, active, colours);
                        ui.add_space(8.0);
                        strings_section(ui, frame, &view, &lead, active, &mut actions, colours);
                    }

                    ui.add_space(10.0);
                });
            });
        self.apply_tuner_actions(actions);
    }

    fn apply_tuner_actions(&mut self, actions: Actions) {
        if let Some(preset) = actions.preset {
            self.tuner.set_preset(preset);
        }
        if let Some(hz) = actions.reference_hz {
            self.tuner.set_reference(hz);
        }
        if let Some(channel) = actions.channel {
            self.tuner.channel = channel;
        }
        if let Some(display) = actions.display {
            self.tuner.display = display;
        }
        if let Some(listen) = actions.listen {
            if listen == TunerListen::Single || self.tuner.tuning.is_some() {
                self.tuner.listen = listen;
            }
        }
        if let Some(auto_mute) = actions.auto_mute {
            self.tuner.auto_mute = auto_mute;
        }
        if let Some(tolerance) = actions.tolerance {
            self.tuner.tolerance = tolerance;
        }
        if let Some(index) = actions.pin {
            self.tuner.toggle_pin(index);
        }
        if actions.start {
            self.start_bridge();
        }
    }
}

fn muted_strip(ui: &mut egui::Ui, colours: &Palette) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(4), colours.accent_bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, colours.accent),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        t!("tuner.muted.notice"),
        font(Face::SansMedium, TypeRole::Secondary),
        colours.accent_text,
    );
}

fn readout(
    ui: &mut egui::Ui,
    lead: &Lead,
    tuning: Option<&'static Tuning>,
    active: bool,
    colours: &Palette,
) {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 150.0), Sense::hover());
    let painter = ui.painter();
    let tint = |colour: Color32| {
        if active {
            colour
        } else {
            colour.gamma_multiply(0.55)
        }
    };
    let colour = tint(state_colour(colours, lead.state, lead.cents));
    let (name, octave_text) = match note_label(lead, tuning) {
        Some((name, octave)) => (name.to_owned(), octave),
        None => ("—".to_owned(), String::new()),
    };
    let letter = painter.layout_no_wrap(
        name,
        font(Face::MonoMedium, TypeRole::TunerNote),
        tint(colours.text),
    );
    let letter_width = letter.size().x;
    painter.galley(rect.left_top(), letter, tint(colours.text));
    if lead.valid {
        painter.text(
            rect.left_top() + Vec2::new(letter_width + 4.0, 18.0),
            Align2::LEFT_TOP,
            octave_text,
            font(Face::Mono, TypeRole::TunerString),
            tint(colours.text3),
        );
    }

    let target = if lead.valid {
        format!("{:.2} Hz", lead.target_hz)
    } else {
        "—".to_owned()
    };
    let heard = if lead.valid {
        format!("{:.2} Hz", lead.detected_hz)
    } else {
        "—".to_owned()
    };
    for (index, (label, value)) in [
        (t!("common.target"), target),
        (t!("tuner.readout.heard"), heard),
    ]
    .iter()
    .enumerate()
    {
        let y = rect.top() + 108.0 + index as f32 * 18.0;
        let label_font = font(Face::Sans, TypeRole::GridHeader);
        let label_w = crate::ui::widgets::text_width(ui, label, &label_font);
        painter.text(
            egui::pos2(rect.left(), y),
            Align2::LEFT_TOP,
            label,
            label_font,
            tint(colours.text3),
        );
        painter.text(
            egui::pos2(rect.left() + label_w.max(52.0) + 8.0, y),
            Align2::LEFT_TOP,
            value,
            font(Face::Mono, TypeRole::Secondary),
            tint(colours.text2),
        );
    }

    let cents = if lead.valid {
        signed_cents(lead.cents)
    } else {
        "—".to_owned()
    };
    painter.text(
        egui::pos2(rect.right(), rect.top()),
        Align2::RIGHT_TOP,
        cents,
        font(Face::Mono, TypeRole::TunerCents),
        colour,
    );
    painter.text(
        egui::pos2(rect.right(), rect.top() + 56.0),
        Align2::RIGHT_TOP,
        state_text(lead.state),
        font(Face::SansMedium, TypeRole::Title),
        colour,
    );
    // A live status role would announce every frame's cents; a label reads
    // when a reader reaches it.
    let status = readout_text(lead, tuning);
    row_info(&response, egui::Role::Label, true, status, None, None);
}

/// The readout as a screen reader hears it: the note, its cents, the state
/// and both frequencies.
fn readout_text(lead: &Lead, tuning: Option<&'static Tuning>) -> String {
    let Some((name, octave)) = note_label(lead, tuning) else {
        return t!("tuner.readout.no_note").into_owned();
    };
    t!(
        "tuner.readout.summary",
        note = format!("{name}{octave}"),
        cents = signed_cents(lead.cents),
        state = state_text(lead.state),
        target = format!("{:.2}", lead.target_hz),
        heard = format!("{:.2}", lead.detected_hz),
    )
    .into_owned()
}

/// The note as the preset spells it, flats included; chromatic falls back to
/// the sharp names.  The octave is the trailing digit of the preset name.
fn note_label(lead: &Lead, tuning: Option<&'static Tuning>) -> Option<(&'static str, String)> {
    if !lead.valid {
        return None;
    }
    if let (Some(index), Some(tuning)) = (lead.string, tuning) {
        if let Some((name, _)) = tuning.strings.get(index) {
            if let Some(split) = name.find(|character: char| character.is_ascii_digit()) {
                return Some((&name[..split], name[split..].to_owned()));
            }
        }
    }
    Some((note_name(lead.midi), octave(lead.midi).to_string()))
}

fn lead_reading(frame: &TunerFrame, view: &View, face: StringFace) -> Lead {
    if view.listen == TunerListen::All && view.preset.is_some() {
        let mut lead = if let Some(index) = face.string {
            match frame.strings.iter().find(|row| row.string == index) {
                Some(row) => {
                    let playable = row.sounding && row.harmonic_of.is_none();
                    Lead {
                        valid: playable,
                        string: Some(row.string),
                        pinned: face.pinned,
                        following: None,
                        midi: row.midi,
                        cents: if playable { row.cents } else { 0.0 },
                        target_hz: row.target_hz,
                        detected_hz: if playable {
                            row.target_hz * cents_to_ratio(row.cents)
                        } else {
                            0.0
                        },
                        level_db: row.level_db,
                        confidence: if playable { row.confidence } else { 0.0 },
                        state: if playable {
                            row.state
                        } else {
                            TuneState::Silent
                        },
                    }
                }
                None => {
                    let mut lead = Lead::silent();
                    lead.string = Some(index);
                    lead.pinned = face.pinned;
                    lead.level_db = frame.mono.level_db;
                    lead
                }
            }
        } else {
            let mut lead = Lead::silent();
            lead.level_db = frame.mono.level_db;
            lead
        };
        lead.following = face.following;
        return lead;
    }
    let mono = &frame.mono;
    Lead {
        valid: mono.valid,
        string: mono.string,
        pinned: false,
        following: None,
        midi: mono.midi,
        cents: mono.cents,
        target_hz: mono.target_hz,
        detected_hz: mono.frequency,
        level_db: mono.level_db,
        confidence: mono.confidence,
        state: mono.state,
    }
}

/// One gauge face per preset string.  A harmonic or a silent row is not a
/// pitch the gauge should show.
fn string_gauges(frame: &TunerFrame, tuning: &Tuning, lead: &Lead) -> Vec<gauge::GaugeFace> {
    tuning
        .strings
        .iter()
        .enumerate()
        .map(|(index, (name, _))| {
            let row = frame.strings.get(index);
            let playable = row.is_some_and(|row| row.sounding && row.harmonic_of.is_none());
            let pinned = lead.pinned && lead.string == Some(index);
            gauge::GaugeFace {
                column: Some(index),
                title: Cow::Borrowed(name),
                cents: if playable {
                    row.map(|row| row.cents).unwrap_or(0.0)
                } else {
                    0.0
                },
                state: if playable {
                    row.map(|row| row.state).unwrap_or(TuneState::Silent)
                } else {
                    TuneState::Silent
                },
                valid: playable,
                followed: lead.following == Some(index) && !pinned,
                pinned,
            }
        })
        .collect()
}

/// Widest level the readout column holds: a signed `xxx.x` plus the unit.
/// `100.3` and `99.2` then share one right edge.  The row stays the width
/// of the page instead of pushing the string cells.
const METER_VALUE_SAMPLE: &str = "-100.0 dBFS";

/// Name column shared by the level and confidence rows.
const METER_NAME_WIDTH: f32 = 88.0;

fn level_readout(level_db: f32) -> String {
    format!("{level_db:.1} dBFS")
}

fn level_and_confidence(ui: &mut egui::Ui, lead: &Lead, active: bool, colours: &Palette) {
    let level = if active && lead.level_db.is_finite() {
        ((lead.level_db + 60.0) / 60.0).clamp(0.0, 1.0)
    } else {
        0.0
    };
    bar(
        ui,
        &t!("common.level"),
        &if active && lead.level_db.is_finite() {
            level_readout(lead.level_db)
        } else {
            "—".to_owned()
        },
        level,
        colours.text2,
        colours,
    );
    let confidence = if active {
        lead.confidence.clamp(0.0, 1.0)
    } else {
        0.0
    };
    bar(
        ui,
        &t!("tuner.meter.confidence"),
        &format!("{confidence:.2}"),
        confidence,
        colours.text2,
        colours,
    );
}

fn bar(
    ui: &mut egui::Ui,
    name: &str,
    value: &str,
    fraction: f32,
    colour: egui::Color32,
    colours: &Palette,
) {
    let value_font = font(Face::Mono, TypeRole::GridHeader);
    let value_width = ui
        .painter()
        .layout_no_wrap(
            METER_VALUE_SAMPLE.to_owned(),
            value_font.clone(),
            colours.text2,
        )
        .size()
        .x
        .ceil();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (name_rect, _) =
            ui.allocate_exact_size(Vec2::new(METER_NAME_WIDTH, 16.0), Sense::hover());
        ui.painter().text(
            name_rect.left_center(),
            Align2::LEFT_CENTER,
            name,
            font(Face::Sans, TypeRole::GridHeader),
            colours.text3,
        );
        // The value keeps a fixed column.  A label sized to the digits
        // would grow the row past the page, and the string cells follow
        // that width.
        let gap = ui.spacing().item_spacing.x;
        let room = ui.available_width();
        let value_width = value_width.min((room - gap).max(0.0));
        let bar_width = (room - gap - value_width).max(0.0);
        let (rect, response) = ui.allocate_exact_size(Vec2::new(bar_width, 6.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, CornerRadius::same(2), colours.well);
        if fraction > 0.0 {
            let filled =
                Rect::from_min_size(rect.min, Vec2::new(rect.width() * fraction, rect.height()));
            ui.painter()
                .rect_filled(filled, CornerRadius::same(2), colour);
        }
        row_info(
            &response,
            egui::Role::Meter,
            true,
            name,
            None,
            Some(value.to_owned()),
        );
        let (value_rect, _) = ui.allocate_exact_size(Vec2::new(value_width, 16.0), Sense::hover());
        ui.painter().text(
            value_rect.right_center(),
            Align2::RIGHT_CENTER,
            value,
            value_font,
            colours.text2,
        );
    });
}

fn strings_section(
    ui: &mut egui::Ui,
    frame: &TunerFrame,
    view: &View,
    lead: &Lead,
    active: bool,
    actions: &mut Actions,
    colours: &Palette,
) {
    let tuning = view.tuning();
    ui.horizontal(|ui| {
        let title = match tuning {
            Some(tuning) => t!("tuner.strings.title_preset", tuning = tuning.name),
            None => t!("tuner.strings.title"),
        };
        ui.label(
            RichText::new(title)
                .font(font(Face::SansMedium, TypeRole::Secondary))
                .color(colours.text3),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if tuning.is_some() {
                let (tuned, total) = tuning_count(
                    frame,
                    tuning.map(|tuning| tuning.strings.len()).unwrap_or(0),
                );
                ui.label(
                    RichText::new(t!("tuner.strings.count", tuned = tuned, total = total))
                        .font(font(Face::Mono, TypeRole::Secondary))
                        .color(colours.path[2]),
                );
            }
        });
    });
    ui.add_space(4.0);

    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 104.0), Sense::hover());
    let Some(tuning) = tuning else {
        ui.painter().text(
            rect.left_center(),
            Align2::LEFT_CENTER,
            t!("tuner.strings.pick"),
            font(Face::Sans, TypeRole::Body),
            colours.text3,
        );
        return;
    };

    let gap = STRING_COLUMN_GAP;
    let count = tuning.strings.len();
    let width = ((rect.width() - gap * count.saturating_sub(1) as f32) / count as f32).max(36.0);
    for (index, &(name, _)) in tuning.strings.iter().enumerate() {
        let left = rect.left() + index as f32 * (width + gap);
        if left + width > rect.right() + 0.5 {
            break;
        }
        let cell = Rect::from_min_size(
            egui::pos2(left, rect.top()),
            Vec2::new(width, rect.height()),
        );
        let row = frame.strings.get(index);
        let ghost = row.is_some_and(|row| row.harmonic_of.is_some());
        let state = row.map(|row| row.state).unwrap_or(TuneState::Silent);
        let cents_value = row.map(|row| row.cents).unwrap_or(0.0);
        let colour = if ghost {
            colours.text3
        } else {
            state_colour(colours, state, cents_value)
        };
        let pinned = lead.pinned && lead.string == Some(index);
        // All strings marks the follow target while a different pin owns the
        // face.  Single note marks the mono match, and never a pin.
        let followed = if view.listen == TunerListen::All {
            lead.following == Some(index) && !pinned
        } else {
            lead.string == Some(index)
        };
        let response = ui.interact(
            cell,
            ui.scope_id().with(("tuner_string", index)),
            if ghost {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        if response.clicked() {
            actions.pin = Some(index);
        }
        let cell_name = row.map(|row| row.name).unwrap_or(name);
        let label = if ghost {
            t!("tuner.strings.harmonic_named", string = cell_name).into_owned()
        } else {
            string_cell_name(cell_name, pinned)
        };
        if ghost {
            row_info(
                &response,
                egui::Role::Label,
                ui.is_enabled(),
                label,
                None,
                None,
            );
        } else {
            row_info(
                &response,
                egui::Role::CheckBox,
                ui.is_enabled(),
                label,
                Some(pinned),
                None,
            );
        }
        let painter = ui.painter();
        // A harmonic is not a target, so it keeps the quiet face.
        let (fill, stroke) = if ghost {
            (
                colours.slot,
                Stroke::new(
                    if pinned { 1.5 } else { 1.0 },
                    if pinned {
                        colours.accent
                    } else {
                        colours.line2
                    },
                ),
            )
        } else {
            let (fill, border, _) = control_face(
                colours,
                pinned,
                response.hovered(),
                response.is_pointer_button_down_on(),
                colours.slot,
                colours.text,
            );
            (fill, Stroke::new(if pinned { 1.5 } else { 1.0 }, border))
        };
        painter.rect_filled(cell, CornerRadius::same(4), fill);
        painter.rect_stroke(
            cell,
            CornerRadius::same(4),
            stroke,
            egui::StrokeKind::Inside,
        );
        if followed {
            painter.hline(
                (cell.left() + 6.0)..=(cell.right() - 6.0),
                cell.bottom() - 4.0,
                Stroke::new(2.0, colour),
            );
        }
        painter.text(
            egui::pos2(cell.center().x, cell.top() + 4.0),
            Align2::CENTER_TOP,
            row.map(|row| row.name).unwrap_or(name),
            font(Face::Mono, TypeRole::TunerString),
            if !active || ghost {
                colours.text3
            } else {
                colours.text
            },
        );
        let cents = row
            .filter(|row| row.sounding)
            .map(|row| signed_cents(row.cents))
            .unwrap_or_else(|| "—".to_owned());
        painter.text(
            egui::pos2(cell.center().x, cell.top() + 30.0),
            Align2::CENTER_TOP,
            match row {
                Some(row) => format!("{:.1} Hz", row.target_hz),
                None => "—".to_owned(),
            },
            font(Face::Mono, TypeRole::GridHeader),
            colours.text3,
        );
        painter.text(
            egui::pos2(cell.center().x, cell.top() + 44.0),
            Align2::CENTER_TOP,
            cents,
            font(Face::Mono, TypeRole::GridHeader),
            if row.is_some_and(|row| row.sounding) {
                colour
            } else {
                colours.text3
            },
        );
        let mark = row
            .filter(|row| row.sounding && row.harmonic_of.is_none())
            .map(|row| row.cents);
        string_track(painter, cell, mark, view.tolerance.cents(), colour, colours);
        painter.text(
            egui::pos2(cell.center().x, cell.top() + 78.0),
            Align2::CENTER_TOP,
            if ghost {
                t!("tuner.strings.harmonic").into_owned()
            } else if row.is_some() {
                state_text(state)
            } else {
                "—".to_owned()
            },
            font(Face::Sans, TypeRole::GridHeader),
            colour,
        );
        if ghost {
            painter.text(
                egui::pos2(cell.right() - 6.0, cell.top() + 4.0),
                Align2::RIGHT_TOP,
                "H",
                font(Face::SansMedium, TypeRole::GridHeader),
                colours.text3,
            );
        }
        if !ghost {
            palette_focus(ui, &response, cell);
        }
    }
}

/// A cell's name stays the same while its reading changes: the string and
/// the pin action.
fn string_cell_name(name: &str, pinned: bool) -> String {
    if pinned {
        t!("tuner.strings.unpin", string = name).into_owned()
    } else {
        t!("tuner.strings.pin", string = name).into_owned()
    }
}

fn string_track(
    painter: &egui::Painter,
    cell: Rect,
    cents: Option<f32>,
    tolerance: f32,
    mark: Color32,
    colours: &Palette,
) {
    let track = Rect::from_min_max(
        egui::pos2(cell.left() + 8.0, cell.top() + 58.0),
        egui::pos2(cell.right() - 8.0, cell.top() + 68.0),
    );
    if track.width() < 4.0 {
        return;
    }
    painter.rect_filled(track, CornerRadius::same(2), colours.well);
    let mid = track.center().x;
    let half = track.width() * 0.5;
    let band = half * (tolerance / 50.0).clamp(0.0, 1.0);
    painter.rect_filled(
        Rect::from_min_max(
            egui::pos2(mid - band, track.top()),
            egui::pos2(mid + band, track.bottom()),
        ),
        CornerRadius::same(2),
        colours.path[2],
    );
    painter.vline(
        mid,
        (track.top() - 2.0)..=(track.bottom() + 2.0),
        Stroke::new(1.0, colours.text),
    );
    if let Some(cents) = cents {
        let x = mid + mark_fraction(cents) * half;
        painter.rect_filled(
            Rect::from_center_size(egui::pos2(x, track.center().y), Vec2::new(3.0, 14.0)),
            0,
            mark,
        );
    }
}

fn idle_panel(ui: &mut egui::Ui, state: EngineState, actions: &mut Actions, colours: &Palette) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 150.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(4), colours.strip);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, colours.line),
        egui::StrokeKind::Inside,
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Center)),
    );
    child.set_clip_rect(rect);
    let (label, colour) = match state {
        EngineState::Starting => (engine_state_label(state), colours.accent_text),
        EngineState::Stopping => (engine_state_label(state), colours.warn),
        _ => (t!("tuner.idle.start_hint"), colours.text2),
    };
    let can_start = matches!(state, EngineState::Idle | EngineState::Error);
    child.add_space(if can_start { 38.0 } else { 62.0 });
    child.label(
        RichText::new(label)
            .font(font(Face::SansMedium, TypeRole::Title))
            .color(colour),
    );
    if can_start {
        child.add_space(8.0);
        let response = child
            .scope(|ui| {
                // Solid accent stays the fill.  Hover and press only add
                // the light border, so the word on `bar` stays readable.
                let widgets = &mut ui.visuals_mut().widgets;
                let face = colours.accent;
                let rim = Stroke::new(1.0, colours.accent_text);
                widgets.inactive.bg_fill = face;
                widgets.inactive.weak_bg_fill = face;
                widgets.inactive.bg_stroke = Stroke::NONE;
                widgets.hovered.bg_fill = face;
                widgets.hovered.weak_bg_fill = face;
                widgets.hovered.bg_stroke = rim;
                // Focus uses the active face. The solid fill stays, or the
                // word in `bar` sits on the dark wash and disappears.
                widgets.active.bg_fill = face;
                widgets.active.weak_bg_fill = face;
                widgets.active.bg_stroke = rim;
                widgets.open.bg_fill = face;
                widgets.open.weak_bg_fill = face;
                widgets.open.bg_stroke = rim;
                ui.add(
                    egui::Button::new(
                        RichText::new(t!("common.start"))
                            .font(font(Face::SansMedium, TypeRole::Control))
                            .color(colours.bar),
                    )
                    .corner_radius(CornerRadius::same(4))
                    .min_size(Vec2::new(120.0, 32.0)),
                )
            })
            .inner;
        if response.clicked() {
            actions.start = true;
        }
    }
}

/// Below this inner width the bar splits into two rows.  One row needs
/// about 1120 pt at the default type size.
const BAR_ONE_ROW_MIN: f32 = 1180.0;

fn bottom_bar(
    ui: &mut egui::Ui,
    view: &View,
    active: bool,
    actions: &mut Actions,
    colours: &Palette,
    two_rows: bool,
) {
    egui::Frame::new()
        .fill(colours.strip)
        .stroke(Stroke::new(1.0, colours.line))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.spacing_mut().item_spacing.y = 8.0;
            if two_rows {
                ui.horizontal(|ui| {
                    for index in 0..4 {
                        bar_group(ui, index, view, actions, colours);
                    }
                });
                ui.horizontal(|ui| {
                    for index in 4..7 {
                        bar_group(ui, index, view, actions, colours);
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    for index in 0..7 {
                        bar_group(ui, index, view, actions, colours);
                    }
                });
            }
            if !active {
                ui.label(
                    RichText::new(t!("tuner.bar.gauge_starts"))
                        .font(font(Face::Sans, TypeRole::GridHeader))
                        .color(colours.text3),
                );
            }
        });
}

/// One group of the bottom bar.  Kept in one place so the narrow layout can
/// split the seven groups across rows without duplicating them.
fn bar_group(
    ui: &mut egui::Ui,
    index: usize,
    view: &View,
    actions: &mut Actions,
    colours: &Palette,
) {
    match index {
        0 => {
            group(ui, &t!("tuner.bar.tuning"), colours, |ui| {
                tuning_picker(ui, view, actions, colours);
            });
        }
        1 => {
            group(ui, "A4", colours, |ui| {
                let lower = t!("tuner.bar.a4_lower");
                let raise = t!("tuner.bar.a4_raise");
                let step = |ui: &mut egui::Ui, label: &str, name: &str| {
                    OutlineButton::new(label).name(name).show(ui).clicked()
                };
                if step(ui, "−", &lower) {
                    actions.reference_hz =
                        Some((view.reference_hz - 1.0).clamp(REFERENCE_MIN_HZ, REFERENCE_MAX_HZ));
                }
                ui.label(
                    RichText::new(format!("{:.0}", view.reference_hz))
                        .font(font(Face::MonoMedium, TypeRole::Control))
                        .color(colours.text),
                );
                if step(ui, "+", &raise) {
                    actions.reference_hz =
                        Some((view.reference_hz + 1.0).clamp(REFERENCE_MIN_HZ, REFERENCE_MAX_HZ));
                }
            });
        }
        2 => {
            group(ui, &t!("tuner.bar.tolerance"), colours, |ui| {
                let mut choice = TunerTolerance::ALL
                    .iter()
                    .position(|tolerance| *tolerance == view.tolerance)
                    .unwrap_or(1);
                let labels: Vec<&str> = TunerTolerance::ALL
                    .iter()
                    .map(|tolerance| tolerance.label())
                    .collect();
                if segmented(ui, &mut choice, &labels).changed() {
                    actions.tolerance = TunerTolerance::ALL.get(choice).copied();
                }
            });
        }
        3 => {
            group(ui, &t!("common.input"), colours, |ui| {
                let mut choice = TunerChannel::ALL
                    .iter()
                    .position(|channel| *channel == view.channel)
                    .unwrap_or(2);
                let labels: Vec<Cow<'static, str>> = TunerChannel::ALL
                    .iter()
                    .copied()
                    .map(channel_label)
                    .collect();
                let labels: Vec<&str> = labels.iter().map(|label| &**label).collect();
                if segmented(ui, &mut choice, &labels).changed() {
                    actions.channel = TunerChannel::ALL.get(choice).copied();
                }
            });
        }
        4 => {
            group(ui, &t!("tuner.bar.listen"), colours, |ui| {
                let mut single = view.listen == TunerListen::Single;
                if chip(ui, &mut single, &t!("tuner.listen.single")).changed() {
                    actions.listen = Some(TunerListen::Single);
                }
                let mut all = view.listen == TunerListen::All;
                let response = ui.add_enabled_ui(view.preset.is_some(), |ui| {
                    chip(ui, &mut all, &t!("tuner.listen.all"))
                });
                if response.inner.changed() {
                    actions.listen = Some(TunerListen::All);
                }
                if view.preset.is_none() {
                    response
                        .inner
                        .on_disabled_hover_text(t!("tuner.listen.all_disabled"));
                }
            });
        }
        5 => {
            group(ui, &t!("tuner.bar.mute"), colours, |ui| {
                let mut on = view.auto_mute;
                let label = if on {
                    t!("common.on")
                } else {
                    t!("common.off")
                };
                if chip(ui, &mut on, &label).changed() {
                    actions.auto_mute = Some(on);
                }
            });
        }
        6 => {
            group(ui, &t!("tuner.bar.display"), colours, |ui| {
                // `TunerDisplay` stores Strobe first.  The control lists
                // Needle first, so the index is not the enum's order.
                let mut choice = display_choice(view.display);
                let needle = t!("tuner.display.needle");
                let strobe = t!("tuner.display.strobe");
                if segmented(ui, &mut choice, &[&*needle, &*strobe]).changed() {
                    actions.display = Some(display_from_choice(choice));
                }
            });
        }
        _ => {}
    }
}

/// Sum is the one input choice that is a word; the channel letters stay.
fn channel_label(channel: TunerChannel) -> Cow<'static, str> {
    match channel {
        TunerChannel::Sum => t!("tuner.bar.input_sum"),
        TunerChannel::Left => Cow::Borrowed(TunerChannel::Left.label()),
        TunerChannel::Right => Cow::Borrowed(TunerChannel::Right.label()),
    }
}

/// Index into the Display control: 0 is the needle, 1 the strobe.
fn display_choice(display: TunerDisplay) -> usize {
    match display {
        TunerDisplay::Needle => 0,
        TunerDisplay::Strobe => 1,
    }
}

fn display_from_choice(choice: usize) -> TunerDisplay {
    if choice == 0 {
        TunerDisplay::Needle
    } else {
        TunerDisplay::Strobe
    }
}

fn group(ui: &mut egui::Ui, label: &str, colours: &Palette, add: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(RichText::new(label).font(small_font()).color(colours.text3));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            add(ui);
        });
    });
}

/// A label in the bottom bar's scale.  Kept apart from the content font so a
/// long bar never grows taller.
fn small_font() -> egui::FontId {
    font(Face::Sans, TypeRole::GridHeader)
}

fn tuning_picker(ui: &mut egui::Ui, view: &View, actions: &mut Actions, colours: &Palette) {
    let selected = match view.tuning() {
        Some(tuning) => format!("{} · {}", group_prefix(tuning.group), tuning.name),
        None => t!("tuner.picker.chromatic").into_owned(),
    };
    egui::ComboBox::from_id_salt("tuner_tuning")
        .width(220.0)
        .height(380.0)
        .selected_text(
            RichText::new(selected)
                .font(font(Face::Sans, TypeRole::Control))
                .color(colours.text),
        )
        .show_ui(ui, |ui| {
            ui.set_min_width(260.0);
            if ui
                .selectable_label(view.preset.is_none(), t!("tuner.picker.chromatic_any"))
                .clicked()
            {
                actions.preset = Some(None);
            }
            for group in TuningGroup::ALL {
                ui.add_space(3.0);
                ui.label(
                    RichText::new(group_header(group))
                        .font(font(Face::SansMedium, TypeRole::GridHeader))
                        .color(colours.text3),
                );
                for (index, tuning) in TUNINGS
                    .iter()
                    .enumerate()
                    .filter(|(_, item)| item.group == group)
                {
                    let label = format!("{} · {}", tuning.name, tuning.strings[0].0);
                    if ui
                        .selectable_label(view.preset == Some(index), label)
                        .clicked()
                    {
                        actions.preset = Some(Some(index));
                    }
                }
            }
        });
}

/// Flat and sharp share one hue.  Within this many cents they use the
/// warning colour; past it they use the error colour.
const PITCH_WARN_CENTS: f32 = 25.0;

fn state_colour(colours: &Palette, state: TuneState, cents: f32) -> Color32 {
    match state {
        TuneState::Centered | TuneState::InTune => colours.path[2],
        TuneState::Flat | TuneState::Sharp => {
            if cents.abs() <= PITCH_WARN_CENTS {
                colours.warn
            } else {
                colours.error
            }
        }
        TuneState::Silent => colours.text3,
    }
}

fn state_text(state: TuneState) -> String {
    match state {
        TuneState::Centered => t!("tuner.state.centered").into_owned(),
        TuneState::InTune => t!("tuner.state.in_tune").into_owned(),
        TuneState::Flat => t!("tuner.state.tune_up").into_owned(),
        TuneState::Sharp => t!("tuner.state.tune_down").into_owned(),
        TuneState::Silent => t!("tuner.state.listening").into_owned(),
    }
}

/// Absolute cents the readout prints as 0.0.  The strobe holds on a wider
/// band, so a tenth of a cent can still be a still disc.
const DISPLAYED_ZERO_CENTS: f32 = 0.05;

/// Where a cents mark sits on a ±50 track.  0 is the centre, −1 the left
/// edge, +1 the right edge.  Values outside ±50 clamp, and a non-finite
/// reading sits at the centre.
fn mark_fraction(cents: f32) -> f32 {
    if !cents.is_finite() {
        0.0
    } else {
        (cents / 50.0).clamp(-1.0, 1.0)
    }
}

pub(super) fn signed_cents(cents: f32) -> String {
    if !cents.is_finite() {
        return "—".to_owned();
    }
    if cents.abs() < DISPLAYED_ZERO_CENTS {
        "0.0".to_owned()
    } else if cents > 0.0 {
        format!("+{cents:.1}")
    } else {
        format!("−{:.1}", cents.abs())
    }
}

fn counts_in_tune(sounding: bool, ghost: bool, state: TuneState) -> bool {
    sounding && !ghost && matches!(state, TuneState::Centered | TuneState::InTune)
}

fn tuning_count(frame: &TunerFrame, total: usize) -> (usize, usize) {
    let tuned = frame
        .strings
        .iter()
        .filter(|row| counts_in_tune(row.sounding, row.harmonic_of.is_some(), row.state))
        .count();
    (tuned, total)
}

fn group_prefix(group: TuningGroup) -> Cow<'static, str> {
    match group {
        TuningGroup::Guitar6 => t!("tuner.picker.group_guitar"),
        TuningGroup::Extended => t!("tuner.picker.group_extended"),
        TuningGroup::Bass => t!("tuner.picker.group_bass"),
    }
}

fn group_header(group: TuningGroup) -> Cow<'static, str> {
    match group {
        TuningGroup::Guitar6 => t!("tuner.picker.header_guitar"),
        TuningGroup::Extended => t!("tuner.picker.header_extended"),
        TuningGroup::Bass => t!("tuner.picker.header_bass"),
    }
}

#[cfg(test)]
mod tests;

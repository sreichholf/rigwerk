//! The measured loopback panel.  A measurement and the estimate are never
//! shown as one value.

use eframe::egui;
use egui::{Align, Align2, Color32, CornerRadius, Layout, Margin, RichText, Stroke, Vec2};

use crate::app::calibration::CalibrationPhase;
use crate::app::latency::{output_mode_phrase, utc_stamp, LoopbackKind};
use crate::app::screen::format_ms;
use crate::app::settings::rate_label;
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, with_alpha, Palette, TypeRole};
use crate::ui::widgets::{micro_label, mono, progress_line, segmented_hinted};

impl RigWerkApp {
    pub(crate) fn calibration_window(&mut self, ctx: &egui::Context) {
        if !self.calibration.open {
            return;
        }
        let colours = palette(ctx);
        let quiet = colours.text2;
        let mut close = false;
        let mut start = false;
        let mut cancel = false;
        let measuring = self.calibration.is_measuring();
        let escape =
            ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if escape {
            close = true;
        }
        let conditions = self.latency_conditions();
        let output_mode = output_mode_phrase(self.output_mode());
        let blocker = self.calibration_blocker();
        let budget = self.latency_budget();
        let measured = self.measured_latency.clone();
        let stale = measured
            .as_ref()
            .and_then(|measured| measured.stale_reason(&conditions));
        let progress = self.calibration_progress();
        let phase = self.calibration.phase.clone();
        // The loopback the measurement started with, not a tab clicked during
        // it.  The tabs are disabled while it runs.
        let loopback = match &phase {
            CalibrationPhase::Measuring { loopback, .. } => *loopback,
            _ => self.calibration.loopback,
        };
        let output_step = self.output_step();

        egui::Window::new(t!("widgets.calibration.title"))
            .id(egui::Id::unique("rigwerk_calibration"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .movable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(520.0)
            .frame(
                egui::Frame::new()
                    .fill(colours.strip)
                    .stroke(Stroke::new(1.0, colours.line2))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::same(18))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 10],
                        blur: 28,
                        spread: 0,
                        color: Color32::from_black_alpha(120),
                    }),
            )
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), egui::Sense::hover());
                    ui.painter().rect_filled(
                        rect,
                        CornerRadius::same(9),
                        with_alpha(colours.accent, 14),
                    );
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(9),
                        Stroke::new(1.0, with_alpha(colours.accent, 38)),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "RT",
                        font(Face::Mono, TypeRole::Micro),
                        colours.accent_text,
                    );
                    ui.add_space(2.0);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(t!("widgets.calibration.heading"))
                                .font(font(Face::Sans, TypeRole::Heading))
                                .color(colours.text)
                                .strong(),
                        );
                        ui.label(
                            RichText::new(t!("widgets.calibration.intro"))
                                .font(font(Face::Sans, TypeRole::Secondary))
                                .color(colours.text2),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                        if small_button(ui, &t!("common.close"), quiet, quiet) {
                            close = true;
                        }
                    });
                });
                ui.add_space(12.0);

                ui.label(micro_label(
                    &t!("widgets.calibration.loopback"),
                    colours.text3,
                ));
                ui.add_space(4.0);
                ui.add_enabled_ui(!measuring, |ui| {
                    let kinds = [LoopbackKind::Cable, LoopbackKind::Microphone];
                    let hints = [
                        LoopbackKind::Cable.advice(),
                        LoopbackKind::Microphone.advice(),
                    ];
                    let hint_refs = [hints[0].as_ref(), hints[1].as_ref()];
                    let mut pick =
                        usize::from(self.calibration.loopback == LoopbackKind::Microphone);
                    let cable = t!("widgets.calibration.cable");
                    let microphone = t!("widgets.calibration.microphone");
                    if segmented_hinted(ui, &mut pick, &[&cable, &microphone], &hint_refs).changed()
                    {
                        self.calibration.loopback = kinds[pick];
                    }
                });
                ui.add_space(5.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(loopback.advice())
                            .font(font(Face::Sans, TypeRole::Secondary))
                            .color(colours.text2),
                    )
                    .wrap(),
                );
                ui.add_space(12.0);

                egui::Frame::new()
                    .fill(colours.bg)
                    .stroke(Stroke::new(1.0, colours.line2))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.set_width(496.0);
                        let input = format!(
                            "{} · {} · {} smp",
                            conditions.input_name,
                            rate_label(conditions.input_rate),
                            conditions.input_buffer
                        );
                        condition_row(ui, &t!("common.input"), &input, colours);
                        let live_size = output_step
                            .map(|(frames, ms)| {
                                t!(
                                    "widgets.calibration.live_size",
                                    frames = frames,
                                    time = format_ms(ms)
                                )
                            })
                            .unwrap_or_default();
                        let output = format!(
                            "{} · {} · {} smp{live_size}",
                            conditions.output_name,
                            rate_label(conditions.output_rate),
                            conditions.output_step
                        );
                        condition_row(ui, &t!("common.output"), &output, colours);
                        condition_row(ui, &t!("common.mode"), &output_mode, colours);
                        let resolution = (conditions.input_buffer as f32
                            / conditions.input_rate.max(1) as f32)
                            .max(
                                conditions.output_step as f32
                                    / conditions.output_rate.max(1) as f32,
                            )
                            * 1000.0;
                        let resolution_note = t!(
                            "widgets.calibration.resolution_note",
                            ms = format_ms(resolution)
                        );
                        condition_row(
                            ui,
                            &t!("widgets.calibration.resolution"),
                            &resolution_note,
                            colours,
                        );
                    });
                ui.add_space(12.0);

                if measuring {
                    let percent = format!("{}%", (progress * 100.0).round() as i32);
                    progress_line(
                        ui,
                        &t!("widgets.calibration.progress"),
                        &percent,
                        progress,
                        colours.warn,
                    );
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(t!("widgets.calibration.measuring_note"))
                                .font(font(Face::Sans, TypeRole::Secondary))
                                .color(colours.warn),
                        )
                        .wrap(),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if panel_button(ui, &t!("common.cancel"), quiet, quiet) {
                            cancel = true;
                        }
                    });
                } else {
                    if let CalibrationPhase::Failed { reason } = &phase {
                        egui::Frame::new()
                            .fill(with_alpha(colours.warn, 10))
                            .stroke(Stroke::new(1.0, with_alpha(colours.warn, 45)))
                            .corner_radius(CornerRadius::same(9))
                            .inner_margin(Margin::symmetric(12, 9))
                            .show(ui, |ui| {
                                ui.set_width(496.0);
                                ui.label(
                                    RichText::new(t!("widgets.calibration.failed"))
                                        .font(font(Face::Sans, TypeRole::Secondary))
                                        .color(colours.warn)
                                        .strong(),
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(reason.text())
                                            .font(font(Face::Sans, TypeRole::Secondary))
                                            .color(colours.text2),
                                    )
                                    .wrap(),
                                );
                            });
                        ui.add_space(10.0);
                    }
                    if let Some(measured) = &measured {
                        measured_summary(
                            ui,
                            measured,
                            stale.as_ref(),
                            budget.estimate_ms,
                            budget.estimate_gap.as_ref(),
                            colours,
                        );
                        ui.add_space(12.0);
                    }
                    ui.horizontal(|ui| {
                        let label = if measured.is_some()
                            || matches!(phase, CalibrationPhase::Failed { .. })
                        {
                            t!("widgets.calibration.measure_again")
                        } else {
                            t!("common.measure")
                        };
                        if panel_button(ui, &label, colours.accent, colours.accent_text) {
                            start = true;
                        }
                        ui.add_space(6.0);
                        if panel_button(ui, &t!("common.close"), quiet, quiet) {
                            close = true;
                        }
                    });
                    if let Some(reason) = blocker.as_ref() {
                        ui.add_space(8.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(reason.text())
                                    .font(font(Face::Sans, TypeRole::Secondary))
                                    .color(colours.text3),
                            )
                            .wrap(),
                        );
                    } else {
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(t!("widgets.calibration.result_note"))
                                .font(font(Face::Sans, TypeRole::Secondary))
                                .color(colours.text3),
                        );
                    }
                }
            });

        // A start and a close in the same frame must not close a measurement
        // that just began.  The start wins.
        if start && self.calibration_blocker().is_none() {
            self.start_calibration();
            self.calibration.open = true;
        } else if close {
            if measuring {
                // Closing the panel must not leave the output ducked.
                self.cancel_calibration();
            }
            self.calibration.open = false;
        } else if cancel {
            self.cancel_calibration();
        }
    }
}

/// The estimate covers a different leg, so the two are never subtracted.
fn measured_summary(
    ui: &mut egui::Ui,
    measured: &crate::app::latency::MeasuredLatency,
    stale: Option<&crate::app::latency::StaleReason>,
    estimate_ms: f32,
    estimate_gap: Option<&crate::app::budget::EstimateGap>,
    colours: &Palette,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format_ms(measured.latency_ms))
                .font(font(Face::Mono, TypeRole::Display))
                .color(if stale.is_some() {
                    colours.warn
                } else {
                    colours.ok_text
                }),
        );
        ui.vertical(|ui| {
            ui.add_space(6.0);
            ui.label(
                RichText::new(t!(
                    "widgets.calibration.measured_loopback",
                    kind = measured.loopback.label()
                ))
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text),
            );
            let confidence = format!("{:.0}", measured.confidence * 100.0);
            ui.label(
                RichText::new(t!(
                    "widgets.calibration.samples",
                    samples = measured.samples,
                    rate = rate_label(measured.input_rate),
                    confidence = confidence,
                    stamp = utc_stamp(measured.measured_at)
                ))
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text2),
            );
        });
    });
    ui.add_space(6.0);
    ui.add(
        egui::Label::new(
            RichText::new(measured.summary_text(stale))
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(if stale.is_some() {
                    colours.warn
                } else {
                    colours.text2
                }),
        )
        .wrap(),
    );
    ui.add_space(4.0);
    let estimate = match estimate_gap {
        Some(gap) => t!(
            "widgets.calibration.estimate_stale",
            ms = format_ms(estimate_ms),
            gap = gap.text()
        ),
        None => t!("widgets.calibration.estimate", ms = format_ms(estimate_ms)),
    };
    ui.add(
        egui::Label::new(
            RichText::new(estimate)
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
        )
        .wrap(),
    );
    ui.add_space(4.0);
    ui.add(
        egui::Label::new(
            RichText::new(crate::app::budget::legs_note_text())
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
        )
        .wrap(),
    );
}

fn condition_row(ui: &mut egui::Ui, label: &str, value: &str, colours: &Palette) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [64.0, 14.0],
            egui::Label::new(mono(label, colours.text3, TypeRole::Micro)),
        );
        ui.add(
            egui::Label::new(
                RichText::new(value)
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.text),
            )
            .wrap(),
        );
    });
}

/// `frame` and `text` differ: `accent` is a fill and `accent_text` reads
/// on the light theme.
fn small_button(ui: &mut egui::Ui, label: &str, frame: Color32, text: Color32) -> bool {
    ui.scope(|ui| {
        tinted_visuals(ui, frame);
        ui.add(
            egui::Button::new(
                RichText::new(label)
                    .font(font(Face::Sans, TypeRole::Control))
                    .color(text),
            )
            .corner_radius(CornerRadius::same(7)),
        )
    })
    .inner
    .clicked()
}

fn panel_button(ui: &mut egui::Ui, label: &str, frame: Color32, text: Color32) -> bool {
    ui.scope(|ui| {
        tinted_visuals(ui, frame);
        ui.add(
            egui::Button::new(
                RichText::new(label)
                    .font(font(Face::Sans, TypeRole::Control))
                    .color(text),
            )
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(110.0, 30.0)),
        )
    })
    .inner
    .clicked()
}

/// Hover keeps the tint and draws `frame` solid.  A button fill would
/// replace both with the outline face.
fn tinted_visuals(ui: &mut egui::Ui, frame: Color32) {
    let fill = with_alpha(frame, 14);
    let rest = Stroke::new(1.0, with_alpha(frame, 45));
    let hover = Stroke::new(1.0, frame);
    let widgets = &mut ui.visuals_mut().widgets;
    for widget in [&mut widgets.inactive, &mut widgets.noninteractive] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = rest;
    }
    for widget in [&mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = hover;
    }
}

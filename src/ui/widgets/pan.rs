//! The path pan: a knob with a centre detent on the strips and the board,
//! a slider filled from the centre in the path sheet.  Double-click
//! centres either.  The app clamps; this only reports the value.

use std::f32::consts::FRAC_PI_4;

use eframe::egui;
use egui::{Color32, Sense, Shape, Stroke, Vec2};

use super::palette_focus;
use super::slider::{key_steps, slider_access};
use super::{styled_slider, SliderStyle};
use crate::ui::theme::{palette, pedal_material as material};

/// The knob's square, and so the room a layout gives it.
pub(crate) const PAN_KNOB_W: f32 = 24.0;
const ARC_R: f32 = 10.5;
const BODY_R: f32 = 7.5;
/// The sweep each side of the top: 135°.
const SWEEP: f32 = 3.0 * FRAC_PI_4;
const DRAG_PER_PT: f32 = 0.01;
const FINE_PER_PT: f32 = 0.002;
const KEY_STEP: f32 = 0.05;
const FINE_KEY_STEP: f32 = 0.01;

/// `C`, `L40`, `R80`: the pan in hundredths of a side.
pub(crate) fn format_pan(pan: f32) -> String {
    let hundredths = (pan * 100.0).round() as i32;
    match hundredths {
        0 => "C".to_owned(),
        side if side < 0 => format!("L{}", -side),
        side => format!("R{side}"),
    }
}

/// The unrounded pan after a drag of `delta`: right and up both turn it
/// clockwise.  A drag keeps this between frames; rounding each frame's
/// delta would swallow a slow one.
pub(super) fn dragged_pan(exact: f32, delta: Vec2, fine: bool) -> f32 {
    let per_pt = if fine { FINE_PER_PT } else { DRAG_PER_PT };
    (exact + (delta.x - delta.y) * per_pt).clamp(-1.0, 1.0)
}

/// Whole wheel steps out of `carried` plus `lines`, and what is left over.
/// A trackpad sends fractions of a line.
pub(super) fn wheel_steps(carried: f32, lines: f32) -> (f32, f32) {
    let total = carried + lines;
    let steps = total.trunc();
    (steps, total - steps)
}

fn step_to(pan: f32, step: f32) -> f32 {
    ((pan / step).round() * step).clamp(-1.0, 1.0)
}

pub(crate) fn pan_knob(ui: &mut egui::Ui, pan: &mut f32, name: &str) -> egui::Response {
    let colours = palette(ui.ctx());
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::splat(PAN_KNOB_W), Sense::click_and_drag());
    *pan = pan.clamp(-1.0, 1.0);
    let before = *pan;
    let fine = ui.input(|input| input.modifiers.shift);
    if response.double_clicked() {
        *pan = 0.0;
    } else if response.dragged() {
        let exact_id = response.id.with("exact");
        let from = if response.drag_started() {
            *pan
        } else {
            ui.data(|data| data.get_temp(exact_id)).unwrap_or(*pan)
        };
        let exact = dragged_pan(from, response.drag_delta(), fine);
        ui.data_mut(|data| data.insert_temp(exact_id, exact));
        *pan = step_to(exact, FINE_PER_PT * 5.0);
    }
    if response.hovered() {
        let lines = ui.input(|input| {
            input
                .events
                .iter()
                .map(|event| match event {
                    egui::Event::MouseWheel { unit, delta, .. } => match unit {
                        egui::MouseWheelUnit::Point => delta.y / 50.0,
                        _ => delta.y,
                    },
                    _ => 0.0,
                })
                .sum::<f32>()
        });
        // The wheel turns the knob, not the board or strips around it.  egui
        // spreads a notch's scroll over the next frames, so clear every one.
        ui.input_mut(|input| input.smooth_scroll_delta = Vec2::ZERO);
        if lines != 0.0 {
            let wheel_id = response.id.with("wheel");
            let carried = ui.data(|data| data.get_temp(wheel_id)).unwrap_or(0.0);
            let (steps, rest) = wheel_steps(carried, lines);
            ui.data_mut(|data| data.insert_temp(wheel_id, rest));
            if steps != 0.0 {
                let step = if fine { FINE_KEY_STEP } else { KEY_STEP };
                *pan = step_to(*pan + steps * step, step);
            }
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    // Arrows need focus; a screen reader's set value does not.
    let (steps, key_fine, set_value) = key_steps(ui, &response, false);
    if steps != 0 {
        let step = if key_fine { FINE_KEY_STEP } else { KEY_STEP };
        *pan = step_to(*pan + steps as f32 * step, step);
    }
    if let Some(requested) = set_value {
        *pan = step_to(requested as f32, FINE_KEY_STEP);
    }
    if *pan != before {
        response.mark_changed();
    }

    let painter = ui.painter();
    let centre = rect.center();
    let at = |turn: f32, radius: f32| centre + Vec2::new(turn.sin(), -turn.cos()) * radius;
    let arc = |from: f32, to: f32| -> Vec<egui::Pos2> {
        let segments = ((to - from).abs() / 0.12).ceil().max(1.0) as usize;
        (0..=segments)
            .map(|index| at(from + (to - from) * index as f32 / segments as f32, ARC_R))
            .collect()
    };
    painter.add(Shape::line(
        arc(-SWEEP, SWEEP),
        Stroke::new(1.5, colours.line2),
    ));
    let turn = *pan * SWEEP;
    if turn.abs() > 0.01 {
        painter.add(Shape::line(
            arc(0.0, turn),
            Stroke::new(2.0, colours.accent),
        ));
    }
    painter.circle_filled(at(0.0, ARC_R + 0.25), 1.25, colours.text3);

    let grip = if response.is_pointer_button_down_on() {
        material::FADER_GRIP.lerp_to_gamma(material::INK, 0.22)
    } else if response.hovered() {
        material::FADER_GRIP.lerp_to_gamma(material::SWITCH_CAP, 0.22)
    } else {
        material::FADER_GRIP
    };
    painter.circle_filled(centre + Vec2::Y, BODY_R, colours.shadow);
    painter.circle_filled(centre, BODY_R, grip);
    painter.circle_stroke(centre, BODY_R - 0.5, Stroke::new(1.0, material::SWITCH_RIM));
    painter.line_segment(
        [at(turn, 2.0), at(turn, BODY_R - 1.5)],
        Stroke::new(1.5, material::CREAM_INK),
    );
    palette_focus(ui, &response, rect);

    slider_access(
        ui,
        &response,
        name,
        f64::from(*pan),
        -1.0,
        1.0,
        f64::from(FINE_KEY_STEP),
        &format_pan(*pan),
    );
    response.on_hover_text(t!("widgets.pan.hint"))
}

pub(crate) fn pan_slider(
    ui: &mut egui::Ui,
    pan: &mut f32,
    width: f32,
    colour: Color32,
    name: &str,
) -> egui::Response {
    let style = SliderStyle::named(colour, name)
        .value(format_pan(*pan))
        .width(width)
        .bipolar();
    let mut response = styled_slider(ui, pan, -1.0, 1.0, 0.01, style);
    if response.double_clicked() {
        *pan = 0.0;
        response.mark_changed();
    }
    response.on_hover_text(t!("widgets.pan.hint"))
}

#[cfg(test)]
mod tests;

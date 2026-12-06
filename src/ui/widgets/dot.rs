//! The path dot.  Filled, the path is playing; a ring is the same path
//! with nothing playing.

use eframe::egui;
use egui::{Sense, Stroke, Vec2};

use crate::ui::theme::palette;
use crate::ui::widgets::finish_clickable_surface;

pub(crate) fn path_dot(
    ui: &mut egui::Ui,
    colour_index: u8,
    filled: bool,
    label: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::click());
    let colours = palette(ui.ctx());
    let colour = colours.path[colour_index as usize % colours.path.len()];
    if filled {
        ui.painter().circle_filled(rect.center(), 4.0, colour);
    } else {
        ui.painter()
            .circle_stroke(rect.center(), 3.5, Stroke::new(1.5, colour));
    }
    if response.hovered() {
        ui.painter()
            .circle_stroke(rect.center(), 6.0, Stroke::new(1.0, colour));
    }
    let enabled = ui.is_enabled();
    finish_clickable_surface(
        ui,
        &response,
        rect,
        egui::Role::Button,
        enabled,
        label,
        Some(filled),
        None,
    );
    response
}

#[cfg(test)]
mod tests;

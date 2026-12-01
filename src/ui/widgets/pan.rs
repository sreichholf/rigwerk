//! The path pan: a slider filled from the centre.  Double-click centres
//! it.  The app clamps; this only reports the value.

use eframe::egui;
use egui::Color32;

use crate::ui::widgets::{styled_slider, SliderStyle};

pub(crate) const PAN_HINT: &str =
    "Where this path sits between left and right. Double-click for the centre.";

/// `C`, `L40`, `R80`: the pan in hundredths of a side.
pub(crate) fn format_pan(pan: f32) -> String {
    let hundredths = (pan * 100.0).round() as i32;
    match hundredths {
        0 => "C".to_owned(),
        side if side < 0 => format!("L{}", -side),
        side => format!("R{side}"),
    }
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
    response.on_hover_text(PAN_HINT)
}

#[cfg(test)]
mod tests;

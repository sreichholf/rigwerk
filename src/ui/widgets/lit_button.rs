//! A lit push-button: a matte cap with a lamp above its letter, raised on
//! a hard shadow.  Names nothing: the caller sets `row_info` and the hover.

use eframe::egui;
use egui::{CornerRadius, Rect, Sense, Stroke, Vec2};

use super::{fit_text, palette_focus};
use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, pedal_material as material, with_alpha, TypeRole};

pub(crate) fn lit_button(ui: &mut egui::Ui, on: bool, label: &str, size: Vec2) -> egui::Response {
    let colours = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let pressed = response.is_pointer_button_down_on();
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(3), colours.shadow);
    // Raised by the 1.5 pt of shadow under it; a press closes that gap.
    let cap = if pressed {
        rect.with_min_y(rect.top() + 1.0)
    } else {
        rect.with_max_y(rect.bottom() - 1.5)
    };
    let grip = if pressed {
        material::FADER_GRIP.lerp_to_gamma(material::INK, 0.22)
    } else if response.hovered() {
        material::FADER_GRIP.lerp_to_gamma(material::SWITCH_CAP, 0.22)
    } else {
        material::FADER_GRIP
    };
    painter.rect_filled(cap, CornerRadius::same(3), grip);
    // The grip alone is under 3:1 on the dark panels; the rim is the edge.
    painter.rect_stroke(
        cap,
        CornerRadius::same(3),
        Stroke::new(1.0, material::SWITCH_RIM),
        egui::StrokeKind::Inside,
    );

    let lamp = Rect::from_center_size(
        egui::pos2(cap.center().x, cap.top() + 4.5),
        Vec2::new(10.0, 2.5),
    );
    painter.rect_filled(lamp.expand(0.75), CornerRadius::same(1), material::INK);
    if on {
        painter.rect_filled(
            lamp.expand(2.0),
            CornerRadius::same(2),
            with_alpha(colours.accent, 44),
        );
        painter.rect_filled(lamp, CornerRadius::same(1), colours.accent);
    }
    let text_font = font(Face::SansMedium, TypeRole::Body);
    let shown = fit_text(ui, label, &text_font, (size.x - 8.0).max(0.0));
    painter.text(
        egui::pos2(cap.center().x, cap.center().y + 2.5),
        egui::Align2::CENTER_CENTER,
        shown,
        text_font,
        material::CREAM_INK,
    );
    palette_focus(ui, &response, rect);
    response
}

/// The width a lit button needs for `label`.
pub(crate) fn lit_button_width(ui: &egui::Ui, label: &str) -> f32 {
    super::text_width(ui, label, &font(Face::SansMedium, TypeRole::Body)) + 20.0
}

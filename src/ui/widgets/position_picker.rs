//! A stage's position: one button that opens the slots the stage allows.
//! The chosen slot's explanation sits under it in the sheet.

use eframe::egui;
use egui::{pos2, Align2, Color32, CornerRadius, Sense, Stroke, StrokeKind, Vec2};
use rigwerk_audio::StagePlacement;

use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, TypeRole};
use crate::ui::widgets::{palette_focus, popover, row_info};

/// The segmented control's height: the gate sheet stacks the two.
const BUTTON_H: f32 = 32.0;
const MENU_W: f32 = 360.0;

/// One choice in the picker: a slot and what it is for on this stage.
pub(crate) struct PositionOption {
    pub(crate) placement: StagePlacement,
    /// The stage's own wording for the slot: the gate reads *After effects*,
    /// the compressor *After the cab*, for the same gap.
    pub(crate) label: &'static str,
    pub(crate) hint: &'static str,
}

/// Draws `current` as a full-width button and opens `options` on a click.
pub(crate) fn position_picker(
    ui: &mut egui::Ui,
    current: &mut StagePlacement,
    options: &[PositionOption],
) {
    let colours = palette(ui.ctx());
    let label = options
        .iter()
        .find(|option| option.placement == *current)
        .map_or("Position", |option| option.label);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), BUTTON_H), Sense::click());
    let fill = if response.hovered() {
        colours.line
    } else {
        colours.slot
    };
    ui.painter().rect_filled(rect, CornerRadius::same(4), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, colours.line2),
        StrokeKind::Inside,
    );
    ui.painter().text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font(Face::Sans, TypeRole::Control),
        colours.text,
    );
    let caret = egui::Rect::from_center_size(
        pos2(rect.right() - 16.0, rect.center().y),
        Vec2::new(8.0, 5.0),
    );
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            pos2(caret.left(), caret.top()),
            pos2(caret.right(), caret.top()),
            pos2(caret.center().x, caret.bottom()),
        ],
        colours.text2,
        Stroke::NONE,
    ));
    row_info(
        &response,
        egui::Role::Button,
        true,
        "Stage position",
        None,
        Some(label.to_owned()),
    );
    palette_focus(ui, &response, rect);

    popover(ui, &response, |ui| {
        ui.set_min_width(MENU_W);
        for option in options {
            if option_row(ui, option, *current == option.placement) {
                *current = option.placement;
                ui.close();
            }
        }
    });
}

/// One menu row: the slot's label, its hint under it, and the selected or
/// hovered fill.  Returns whether it was clicked.
fn option_row(ui: &mut egui::Ui, option: &PositionOption, selected: bool) -> bool {
    let colours = palette(ui.ctx());
    let label_font = font(Face::Sans, TypeRole::Body);
    let hint_font = font(Face::Sans, TypeRole::Secondary);
    let width = ui.available_width();
    let label_h = ui.fonts_mut(|fonts| fonts.row_height(&label_font));
    let hint = ui.painter().layout(
        option.hint.to_owned(),
        hint_font,
        colours.text3,
        width - 20.0,
    );
    let height = 8.0 + label_h + 2.0 + hint.size().y + 8.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let response = ui.interact(
        rect,
        ui.scope_id().with(("position", option.label)),
        Sense::click(),
    );
    let fill = if selected {
        colours.accent_bg
    } else if response.hovered() {
        colours.line
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(4), fill);
    }
    ui.painter().text(
        pos2(rect.left() + 10.0, rect.top() + 8.0),
        Align2::LEFT_TOP,
        option.label,
        label_font,
        if selected {
            colours.accent_text
        } else {
            colours.text
        },
    );
    ui.painter().galley(
        pos2(rect.left() + 10.0, rect.top() + 8.0 + label_h + 2.0),
        hint,
        colours.text3,
    );
    row_info(
        &response,
        egui::Role::RadioButton,
        true,
        option.label,
        Some(selected),
        None,
    );
    response.clicked()
}

#[cfg(test)]
mod tests;

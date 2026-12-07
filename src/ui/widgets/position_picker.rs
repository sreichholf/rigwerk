//! A stage's position: one button that opens the slots the stage allows.
//! The chosen slot's explanation sits under it in the sheet.

use std::borrow::Cow;

use eframe::egui;
use egui::{pos2, Align2, Color32, CornerRadius, Sense, Stroke, StrokeKind, Vec2};
use rigwerk_audio::StagePlacement;

use crate::app::chain::{ChainStage, PlacementSpot};
use crate::ui::fonts::Face;
use crate::ui::theme::{control_face, font, palette, TypeRole};
use crate::ui::widgets::{palette_focus, popover, row_info};

/// The segmented control's height: the gate sheet stacks the two.
const BUTTON_H: f32 = 32.0;
const MENU_W: f32 = 360.0;

/// One choice in the picker: a slot and what it is for on this stage.
pub(crate) struct PositionOption {
    pub(crate) placement: StagePlacement,
    /// From [`position_label`], so equal placements read alike in every
    /// sheet.
    pub(crate) label: String,
    pub(crate) hint: Cow<'static, str>,
}

/// *Before the pre EQ*, *After the cab*, *At the output*.
pub(crate) fn position_label(spot: PlacementSpot) -> String {
    match spot {
        PlacementSpot::Before(stage) => before_label(stage).into_owned(),
        PlacementSpot::After(stage) => after_label(stage).into_owned(),
        PlacementSpot::AtInput => t!("widgets.position.at_input").into_owned(),
        PlacementSpot::AtOutput => t!("widgets.position.at_output").into_owned(),
    }
}

fn before_label(stage: ChainStage) -> Cow<'static, str> {
    match stage {
        ChainStage::Double => t!("widgets.position.before.double"),
        ChainStage::Pitch => t!("widgets.position.before.pitch"),
        ChainStage::Comp => t!("widgets.position.before.comp"),
        ChainStage::PreEq => t!("widgets.position.before.pre_eq"),
        ChainStage::Gate => t!("widgets.position.before.gate"),
        ChainStage::Nam(_) => t!("widgets.position.before.nam"),
        ChainStage::Effect(_) => t!("common.before_effects"),
        ChainStage::Cab => t!("widgets.position.before.cab"),
        ChainStage::PostEq => t!("widgets.position.before.post_eq"),
    }
}

fn after_label(stage: ChainStage) -> Cow<'static, str> {
    match stage {
        ChainStage::Double => t!("widgets.position.after.double"),
        ChainStage::Pitch => t!("widgets.position.after.pitch"),
        ChainStage::Comp => t!("widgets.position.after.comp"),
        ChainStage::PreEq => t!("widgets.position.after.pre_eq"),
        ChainStage::Gate => t!("widgets.position.after.gate"),
        ChainStage::Nam(_) => t!("widgets.position.after.nam"),
        ChainStage::Effect(_) => t!("common.after_effects"),
        ChainStage::Cab => t!("widgets.position.after.cab"),
        ChainStage::PostEq => t!("widgets.position.after.post_eq"),
    }
}

/// A move's log line.  The log stays English, whatever the interface language.
pub(crate) fn moved_log(stage: &str, spot: PlacementSpot) -> String {
    let label = match spot {
        PlacementSpot::Before(row) => format!("Before {}", log_row_name(row)),
        PlacementSpot::After(row) => format!("After {}", log_row_name(row)),
        PlacementSpot::AtInput => "At the input".to_owned(),
        PlacementSpot::AtOutput => "At the output".to_owned(),
    };
    let mut chars = label.chars();
    let first = chars.next().map(|c| c.to_ascii_lowercase());
    format!(
        "{stage} now sits {}{}.",
        first.unwrap_or_default(),
        chars.as_str()
    )
}

fn log_row_name(stage: ChainStage) -> &'static str {
    match stage {
        ChainStage::Double => "Double",
        ChainStage::Pitch => "Pitch",
        ChainStage::Comp => "the compressor",
        ChainStage::PreEq => "the pre EQ",
        ChainStage::Gate => "the gate",
        ChainStage::Nam(_) => "NAM",
        ChainStage::Effect(_) => "effects",
        ChainStage::Cab => "the cab",
        ChainStage::PostEq => "the post EQ",
    }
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
        .map_or_else(
            || t!("widgets.position.heading"),
            |option| Cow::Borrowed(option.label.as_str()),
        );
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), BUTTON_H), Sense::click());
    let (fill, stroke, ink) = control_face(
        colours,
        false,
        response.hovered(),
        response.is_pointer_button_down_on(),
        colours.slot,
        colours.text,
    );
    ui.painter().rect_filled(rect, CornerRadius::same(4), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    ui.painter().text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        &label,
        font(Face::Sans, TypeRole::Control),
        ink,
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
        t!("widgets.position.name"),
        None,
        Some(label.into_owned()),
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
        option.hint.to_string(),
        hint_font,
        colours.text3,
        width - 20.0,
    );
    let height = 8.0 + label_h + 2.0 + hint.size().y + 8.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let response = ui.interact(
        rect,
        ui.scope_id().with(("position", option.label.as_str())),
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
        &option.label,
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
        &option.label,
        Some(selected),
        None,
    );
    response.clicked()
}

#[cfg(test)]
mod tests;

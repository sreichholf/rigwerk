//! A segmented control for exclusive choices.  Left and right arrows move
//! the choice while a segment has focus.

use eframe::egui;
use egui::{CornerRadius, Rect, Sense, Stroke, Vec2};

use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, TypeRole};
use crate::ui::widgets::{palette_focus, row_info, text_width};

const HEIGHT: f32 = 32.0;

/// Paints `options` and writes the chosen index into `selected`.
pub(crate) fn segmented(
    ui: &mut egui::Ui,
    selected: &mut usize,
    options: &[&str],
) -> egui::Response {
    paint(ui, selected, options, Hover::Text(&[]))
}

/// [`segmented`] with a hover text per option; a hint that only repeats its
/// label is dropped, as a segment without a hint gets no tooltip.
pub(crate) fn segmented_hinted(
    ui: &mut egui::Ui,
    selected: &mut usize,
    options: &[&str],
    hints: &[&str],
) -> egui::Response {
    paint(ui, selected, options, Hover::Text(hints))
}

/// [`segmented`] whose hover card `tip` draws for the option's index.
pub(crate) fn segmented_with_tips(
    ui: &mut egui::Ui,
    selected: &mut usize,
    options: &[&str],
    tip: &dyn Fn(&mut egui::Ui, usize),
) -> egui::Response {
    paint(ui, selected, options, Hover::Card(tip))
}

enum Hover<'a> {
    Text(&'a [&'a str]),
    Card(&'a dyn Fn(&mut egui::Ui, usize)),
}

fn paint(
    ui: &mut egui::Ui,
    selected: &mut usize,
    options: &[&str],
    hover: Hover<'_>,
) -> egui::Response {
    if options.is_empty() {
        return ui.allocate_response(Vec2::ZERO, Sense::hover());
    }
    *selected = (*selected).min(options.len() - 1);

    let text_font = font(Face::Sans, TypeRole::Control);
    let widths: Vec<f32> = options
        .iter()
        .map(|option| text_width(ui, option, &text_font) + 24.0)
        .collect();
    let width = widths.iter().sum::<f32>().max(HEIGHT);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());

    let colours = palette(ui.ctx());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(4), colours.slot);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, colours.line2),
        egui::StrokeKind::Inside,
    );

    let selected_before = *selected;
    let mut responses: Vec<egui::Response> = Vec::with_capacity(options.len());
    let mut ids = Vec::with_capacity(options.len());
    let mut focus_to: Option<usize> = None;
    let mut x = rect.left();
    for (index, option) in options.iter().enumerate() {
        let segment =
            Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(widths[index], HEIGHT));
        x += widths[index];
        let id = ui.scope_id().with(("segment", index, *option));
        ids.push(id);
        let on = index == *selected;
        // One tab stop: only the chosen segment takes focus.
        let sense = if on { Sense::click() } else { Sense::CLICK };
        let mut response = ui.interact(segment, id, sense);
        let pressed = response.is_pointer_button_down_on();
        let hovered = response.hovered();
        // The accent fill is the choice, or the press that selects it.
        // Hover only lights that segment's border, so the group does not
        // look chosen.
        if on || pressed {
            ui.painter().rect_filled(
                segment.shrink(1.0),
                CornerRadius::same(3),
                colours.accent_bg,
            );
        }
        let border = if pressed {
            Some(colours.accent)
        } else if hovered {
            Some(if on {
                colours.accent_text
            } else {
                colours.accent
            })
        } else {
            None
        };
        if let Some(border) = border {
            ui.painter().rect_stroke(
                segment.shrink(1.0),
                CornerRadius::same(3),
                Stroke::new(1.0, border),
                egui::StrokeKind::Inside,
            );
        }
        if index > 0 {
            ui.painter().vline(
                segment.left(),
                rect.y_range(),
                Stroke::new(1.0, colours.line),
            );
        }
        ui.painter().text(
            segment.center(),
            egui::Align2::CENTER_CENTER,
            *option,
            text_font.clone(),
            if on {
                colours.accent_text
            } else {
                colours.text
            },
        );
        if response.clicked() {
            *selected = index;
            focus_to = Some(index);
        }
        if let Some(target) = arrows(ui, &response, index, options.len()) {
            *selected = target;
            focus_to = Some(target);
        }
        row_info(
            &response,
            egui::Role::RadioButton,
            ui.is_enabled(),
            *option,
            Some(on),
            None,
        );
        palette_focus(ui, &response, segment);
        response = match hover {
            Hover::Text(hints) => match hint(hints, index, option) {
                Some(text) => response.on_hover_text(text),
                None => response,
            },
            Hover::Card(tip) => response.on_hover_ui(|ui| tip(ui, index)),
        };
        responses.push(response);
    }
    // The group keeps the selected segment's id, so a caller's
    // `request_focus` on the returned response lands on the choice.
    let mut response = responses[*selected].clone();
    for (index, other) in responses.iter().enumerate() {
        if index != *selected {
            response = response.union(other.clone());
        }
    }
    if *selected != selected_before {
        response.mark_changed();
    }
    // A segment that gains focus cannot set its arrow lock filter until its
    // next frame, so the focus has to follow the choice here.
    if let Some(target) = focus_to {
        ui.memory_mut(|memory| memory.request_focus(ids[target]));
    }
    response
}

/// The tooltip for the option at `index`: a hint only when it says more than
/// the label, which the segment already shows.
fn hint<'a>(hints: &[&'a str], index: usize, option: &'a str) -> Option<&'a str> {
    hints
        .get(index)
        .copied()
        .filter(|hint| !hint.trim().is_empty() && *hint != option)
}

fn arrows(ui: &egui::Ui, response: &egui::Response, index: usize, count: usize) -> Option<usize> {
    if !response.has_focus() {
        return None;
    }
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            response.id,
            egui::EventFilter {
                horizontal_arrows: true,
                ..Default::default()
            },
        );
    });
    let (left, right) = ui.input(|input| {
        (
            input.key_pressed(egui::Key::ArrowLeft),
            input.key_pressed(egui::Key::ArrowRight),
        )
    });
    if left || right {
        // The pair belongs to the group even at an end: a segment that just
        // gained focus has no lock filter yet, so the pass would otherwise
        // move focus past it.
        ui.memory_mut(|memory| memory.move_focus(egui::FocusDirection::None));
    }
    if right && index + 1 < count {
        Some(index + 1)
    } else if left && index > 0 {
        Some(index - 1)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;

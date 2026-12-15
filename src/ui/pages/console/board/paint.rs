use eframe::egui;
use egui::{pos2, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

use super::geom::Stroke as Cable;
use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, with_alpha, Palette, TypeRole};

/// The rails on the board's floor.
const RAIL_FIRST: f32 = 22.0;
const RAIL_STEP: f32 = 23.0;

/// One point, snapped so a hairline does not straddle two rows.
fn hairline(painter: &egui::Painter, rect: Rect, y: f32, colour: Color32) {
    painter.hline(rect.x_range(), y.round() + 0.5, Stroke::new(1.0, colour));
}

pub(super) fn card(ui: &egui::Ui, rect: Rect, fill: Color32, line: Color32, radius: u8) {
    let radius = CornerRadius::same(radius);
    ui.painter().rect_filled(rect, radius, fill);
    outline(ui, rect, line, radius);
}

pub(super) fn card_shape(rect: Rect, fill: Color32, line: Color32, radius: u8) -> egui::Shape {
    egui::Shape::Rect(egui::epaint::RectShape::new(
        rect,
        CornerRadius::same(radius),
        fill,
        Stroke::new(1.0, line),
        egui::StrokeKind::Inside,
    ))
}

pub(super) fn outline(ui: &egui::Ui, rect: Rect, line: Color32, radius: CornerRadius) {
    ui.painter().rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, line),
        egui::StrokeKind::Inside,
    );
}

/// A jack: a ring where a cable meets a card or a well edge.
pub(super) fn socket(ui: &egui::Ui, at: Pos2, radius: f32, ring: Color32, fill: Color32) {
    ui.painter().circle_filled(at, radius, fill);
    ui.painter()
        .circle_stroke(at, radius, Stroke::new(2.0, ring));
}

/// A shared terminal: a rounded jack wide enough for its fanned cables.
pub(super) fn terminal(ui: &egui::Ui, at: Pos2, height: f32, ring: Color32, fill: Color32) {
    let rect = Rect::from_min_max(
        egui::pos2(at.x - 6.0, at.y - height * 0.5),
        egui::pos2(at.x + 4.0, at.y + height * 0.5),
    );
    ui.painter().rect_filled(rect, CornerRadius::same(4), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(2.0, ring),
        egui::StrokeKind::Inside,
    );
}

/// The recessed floor under a row's header, with the mock's rails.
pub(super) fn tier(ui: &egui::Ui, rect: Rect, colours: &Palette, radius: CornerRadius) {
    if !rect.is_positive() {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, radius, colours.well);
    hairline(painter, rect, rect.top(), colours.line);
    let mut y = rect.top() + RAIL_FIRST;
    while y < rect.bottom() - 0.5 {
        hairline(painter, rect, y, with_alpha(colours.text3, 18));
        y += RAIL_STEP;
    }
}

/// The band the middle of a two-tier row drops into: one step darker than
/// the floor, with a shadow under its top edge so the floor reads above it.
pub(super) fn lower_tier(ui: &egui::Ui, rect: Rect, colours: &Palette, radius: CornerRadius) {
    if !rect.is_positive() {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, radius, colours.floor_low);
    let shade = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 8.0));
    let dark = Color32::from_black_alpha(110);
    let clear = colours.floor_low.gamma_multiply(0.0);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(shade.left_top(), dark);
    mesh.colored_vertex(shade.right_top(), dark);
    mesh.colored_vertex(shade.left_bottom(), clear);
    mesh.colored_vertex(shade.right_bottom(), clear);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(egui::Shape::mesh(mesh));
    hairline(painter, rect, rect.top(), colours.line);
}

/// The middle well's band.  Its sides are the row's own border, because the
/// well spans the whole row and the cables enter at its edge.
pub(super) fn well_band(ui: &egui::Ui, rect: Rect, colours: &Palette) {
    if !rect.is_positive() {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::ZERO, with_alpha(colours.slot, 45));
    hairline(painter, rect, rect.top(), colours.line2);
    hairline(painter, rect, rect.bottom() + 2.0, colours.line2);
}

/// The mock's hard bottom edge and soft drop shadow, so a pedal sits on the
/// floor instead of being printed on it.
pub(super) fn pedal_shadow(
    painter: &egui::Painter,
    rect: Rect,
    colours: &Palette,
    radius: CornerRadius,
) {
    let shadow = egui::epaint::Shadow {
        offset: [0, 5],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(70),
    };
    painter.add(shadow.as_shape(rect, radius));
    painter.rect_filled(
        Rect::from_min_max(
            pos2(rect.left(), rect.top() + 2.0),
            rect.max + Vec2::new(0.0, 2.0),
        ),
        radius,
        colours.shadow,
    );
}

pub(super) fn group_tag(ui: &egui::Ui, at: Pos2, text: &str) {
    let colours = palette(ui.ctx());
    ui.painter().text(
        at,
        egui::Align2::LEFT_BOTTOM,
        text,
        font(Face::Sans, TypeRole::GridHeader),
        // The tags sit on the well floor, where text3 does not reach 4.5:1.
        colours.text2,
    );
}

pub(super) fn paint_cable(
    ui: &egui::Ui,
    clip: Rect,
    points: &[Pos2],
    cable: &Cable,
    colours: &Palette,
) {
    if points.len() < 2 {
        return;
    }
    let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
    let over = match cable.colour {
        Some(index) => {
            let base = colours.path[index as usize % colours.path.len()];
            let alpha = if cable.muted {
                0.5
            } else {
                0.85 + 0.15 * cable.level
            };
            base.gamma_multiply(alpha)
        }
        None => colours.text2,
    };
    let under = Stroke::new(6.0, colours.bar);
    let over = Stroke::new(3.0, over);
    if cable.muted {
        for dash in dashes(points, 2.0, 6.0) {
            paint_stroke(&painter, dash.clone(), under);
            paint_stroke(&painter, dash, over);
        }
    } else {
        paint_stroke(&painter, points.to_vec(), under);
        paint_stroke(&painter, points.to_vec(), over);
    }
}

/// egui's open lines have flat ends, so a circle caps each end.
fn paint_stroke(painter: &egui::Painter, points: Vec<Pos2>, stroke: Stroke) {
    if let (Some(first), Some(last)) = (points.first().copied(), points.last().copied()) {
        let radius = stroke.width * 0.5;
        painter.circle_filled(first, radius, stroke.color);
        if (first - last).length() > 0.5 {
            painter.circle_filled(last, radius, stroke.color);
        }
    }
    painter.add(egui::Shape::line(points, stroke));
}

fn dashes(points: &[Pos2], on: f32, off: f32) -> Vec<Vec<Pos2>> {
    if points.len() < 2 {
        return Vec::new();
    }
    let mut cum = Vec::with_capacity(points.len());
    cum.push(0.0);
    for pair in points.windows(2) {
        let next = cum.last().copied().unwrap_or(0.0) + (pair[1] - pair[0]).length();
        cum.push(next);
    }
    let total = *cum.last().unwrap_or(&0.0);
    if total < 0.4 {
        return vec![points.to_vec()];
    }
    let mut spans = Vec::new();
    let mut dist = 0.0;
    while dist < total - 0.05 && spans.len() < 10_000 {
        let end = (dist + on).min(total);
        if end - dist > 0.2 {
            spans.push(subpath(points, &cum, dist, end));
        }
        dist = end + off;
    }
    spans
}

fn point_at(points: &[Pos2], cum: &[f32], dist: f32) -> Pos2 {
    let total = *cum.last().unwrap_or(&0.0);
    let dist = dist.clamp(0.0, total);
    let mut index = cum.partition_point(|at| *at < dist);
    if index == 0 {
        return points[0];
    }
    index -= 1;
    if index + 1 >= points.len() {
        return *points.last().unwrap_or(&points[0]);
    }
    let span = (cum[index + 1] - cum[index]).max(1e-4);
    let t = ((dist - cum[index]) / span).clamp(0.0, 1.0);
    points[index] + (points[index + 1] - points[index]) * t
}

fn subpath(points: &[Pos2], cum: &[f32], start: f32, end: f32) -> Vec<Pos2> {
    let mut out = vec![point_at(points, cum, start)];
    for (index, point) in points.iter().enumerate().skip(1) {
        if cum[index] > start + 0.05 && cum[index] < end - 0.05 {
            out.push(*point);
        }
    }
    let last = point_at(points, cum, end);
    if out
        .last()
        .is_none_or(|point| (*point - last).length() > 0.05)
    {
        out.push(last);
    }
    out
}

//! The board body. Cables are the layout's polylines.

mod geom;

use eframe::egui;
use egui::{pos2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};

use crate::app::chain::chain_stages;
use crate::app::RigWerkApp;
use crate::audio::path_level_gain;
use crate::ui::theme::{palette, Palette};
use geom::{layout, Input, PathInput, Stroke as Cable, Tier};

const INPUT_W: f32 = 184.0;
const GUTTER: f32 = 96.0;
const SIDE_W: f32 = 240.0;
const MASTER_H: f32 = 120.0;
const OUTPUT_H: f32 = 72.0;
const OUTPUT_GAP: f32 = 10.0;
const CHANNEL_H: f32 = 36.0;

struct PathSnap {
    slot: usize,
    stages: Vec<crate::app::chain::ChainStage>,
    feeds: [bool; 2],
    sends: [f32; crate::audio::MAX_PATHS],
    is_return: bool,
    muted: bool,
    level: f32,
    colour: u8,
}

impl RigWerkApp {
    pub(crate) fn board_page(&mut self, ui: &mut egui::Ui) {
        let colours = palette(ui.ctx());
        let full = ui.available_rect_before_wrap();
        let slots = self.path_slots();
        let output_count = self.output_device_rows().len();
        let any_solo = self.any_solo();

        let input_card = Rect::from_min_size(
            pos2(full.left(), full.top()),
            Vec2::new(INPUT_W, full.height().max(1.0)),
        );
        let side_left = full.right() - SIDE_W;
        let path_w = (side_left - GUTTER - (input_card.right() + GUTTER)).max(480.0);
        let channels = channel_rects(&input_card);
        let master = Rect::from_min_size(pos2(side_left, full.top()), Vec2::new(SIDE_W, MASTER_H));
        let outputs = output_rects(&master, output_count);

        let mut snaps = Vec::with_capacity(slots.len());
        for &slot in &slots {
            let Some(snap) = self.path_snap(slot, any_solo) else {
                continue;
            };
            snaps.push(snap);
        }
        let paths = path_inputs(&snaps, path_w);
        let board = layout(&Input {
            input_card,
            channels,
            origin: pos2(input_card.right() + GUTTER, full.top()),
            paths,
            master,
            outputs: outputs.clone(),
        });

        paint_card(ui, input_card, colours.strip, colours.line, 4);
        for row in &board.rows {
            let fill = match row.tier {
                Tier::Collapsed => colours.slot,
                Tier::One | Tier::Two => colours.strip,
            };
            paint_card(ui, row.rect, fill, colours.line, 4);
            let painter = ui.painter().with_clip_rect(row.rect);
            for pedal in &row.pedals {
                paint_card_with(&painter, pedal.rect, colours.slot, colours.line, 8);
            }
        }
        paint_card(ui, master, colours.strip, colours.line, 4);
        for rect in &outputs {
            paint_card(ui, *rect, colours.strip, colours.line, 4);
        }
        for stroke in &board.strokes {
            paint_cable(ui, &board.points(stroke), stroke, colours);
        }
        ui.allocate_rect(full, Sense::hover());
    }

    fn path_snap(&self, slot: usize, any_solo: bool) -> Option<PathSnap> {
        let effects = self.engine_plugin_views(slot).len();
        let [left, right] = self.meters.path_levels[slot];
        let path = self.paths.get(slot)?.as_ref()?;
        let nam = path.nam_stack();
        Some(PathSnap {
            slot,
            stages: chain_stages(effects, path.mix.gate.slot, &nam, path.mix.is_return()),
            feeds: [
                path.mix.routes[0][0] || path.mix.routes[0][1],
                path.mix.routes[1][0] || path.mix.routes[1][1],
            ],
            sends: path.mix.sends,
            is_return: path.mix.is_return(),
            muted: !Self::mix_audible(&path.mix, any_solo),
            level: left.max(right).clamp(0.0, 1.0),
            colour: path.colour,
        })
    }
}

fn path_inputs(snaps: &[PathSnap], width: f32) -> Vec<PathInput> {
    snaps
        .iter()
        .enumerate()
        .map(|(index, snap)| {
            let mut sends = Vec::new();
            if !snap.is_return {
                for (other, target) in snaps.iter().enumerate() {
                    if other == index || !target.is_return {
                        continue;
                    }
                    if path_level_gain(snap.sends[target.slot]) > 0.0 {
                        sends.push(other);
                    }
                }
            }
            PathInput {
                stages: snap.stages.clone(),
                width,
                collapsed: false,
                feeds: snap.feeds,
                sends,
                is_return: snap.is_return,
                muted: snap.muted,
                level: snap.level,
                colour: snap.colour,
            }
        })
        .collect()
}

fn channel_rects(input: &Rect) -> Vec<Rect> {
    (0..2)
        .map(|index| {
            Rect::from_min_size(
                pos2(
                    input.left() + 12.0,
                    input.top() + 16.0 + index as f32 * (CHANNEL_H + 8.0),
                ),
                Vec2::new((input.width() - 24.0).max(1.0), CHANNEL_H),
            )
        })
        .collect()
}

fn output_rects(master: &Rect, count: usize) -> Vec<Rect> {
    let left = master.center().x + 12.0;
    let width = (master.right() - left).max(48.0);
    let top = master.bottom() + 16.0;
    (0..count)
        .map(|index| {
            Rect::from_min_size(
                pos2(left, top + index as f32 * (OUTPUT_H + OUTPUT_GAP)),
                Vec2::new(width, OUTPUT_H),
            )
        })
        .collect()
}

fn paint_card(ui: &egui::Ui, rect: Rect, fill: Color32, line: Color32, radius: u8) {
    paint_card_with(ui.painter(), rect, fill, line, radius);
}

fn paint_card_with(painter: &egui::Painter, rect: Rect, fill: Color32, line: Color32, radius: u8) {
    let radius = CornerRadius::same(radius);
    painter.rect_filled(rect, radius, fill);
    painter.rect_stroke(
        rect,
        radius,
        Stroke::new(1.0, line),
        egui::StrokeKind::Inside,
    );
}

fn paint_cable(ui: &egui::Ui, points: &[Pos2], cable: &Cable, colours: &Palette) {
    if points.len() < 2 {
        return;
    }
    let over = match cable.colour {
        Some(index) => {
            let base = colours.path[index as usize % colours.path.len()];
            let alpha = if cable.muted {
                0.45
            } else {
                0.55 + 0.45 * cable.level
            };
            base.gamma_multiply(alpha)
        }
        None => colours.text2,
    };
    let under = Stroke::new(6.0, colours.bar);
    let over = Stroke::new(3.0, over);
    if cable.muted {
        for dash in dashes(points, 2.0, 6.0) {
            paint_stroke(ui.painter(), dash.clone(), under);
            paint_stroke(ui.painter(), dash, over);
        }
    } else {
        paint_stroke(ui.painter(), points.to_vec(), under);
        paint_stroke(ui.painter(), points.to_vec(), over);
    }
}

/// egui's open lines have flat ends. A circle of half the width is the round cap.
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

/// `2` on, `6` off, measured along the polyline.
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

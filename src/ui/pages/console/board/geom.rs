//! Centre lines for the board cables. The painter strokes these points
//! and does not measure a widget a second time.
//!
//! A stroke's first point is its start port and its last point is its
//! end port. Cable width is not part of the layout.

use egui::{pos2, Pos2, Rect, Vec2};

use crate::app::chain::ChainStage;
use rigwerk_audio::StagePlacement;

/// Pedal size. The jack sits on the vertical centre of this rect.
const PEDAL_H: f32 = 148.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PedalMetrics {
    pub(super) width: f32,
    pub(super) height: f32,
    pub(super) wire: f32,
    pub(super) lead: f32,
}

pub(super) const REGULAR: PedalMetrics = PedalMetrics {
    width: 96.0,
    height: PEDAL_H,
    wire: 18.0,
    lead: 14.0,
};

pub(super) const NARROW: PedalMetrics = PedalMetrics {
    width: 70.0,
    height: PEDAL_H,
    wire: 12.0,
    lead: 8.0,
};

/// The widest upper band: Double, Pitch, Pre EQ, Comp, Gate.
const MAX_UPPER_PEDALS: usize = 5;

impl PedalMetrics {
    /// A row's pedal set: regular while the widest upper band fits, narrow
    /// while it fits with narrow pedals, and a proportional fallback below
    /// that so no upper pedal can paint outside the row.
    pub(super) fn for_width(width: f32) -> Self {
        let width = if width.is_finite() {
            width
        } else {
            f32::INFINITY
        };
        if REGULAR.upper_band(MAX_UPPER_PEDALS) <= width + 0.5 {
            return REGULAR;
        }
        if NARROW.upper_band(MAX_UPPER_PEDALS) <= width + 0.5 {
            return NARROW;
        }
        if width <= 0.0 {
            return NARROW;
        }
        let scale = (width / NARROW.upper_band(MAX_UPPER_PEDALS)).clamp(0.0, 1.0);
        Self {
            width: (NARROW.width * scale).max(1.0),
            height: PEDAL_H,
            wire: NARROW.wire * scale,
            lead: NARROW.lead * scale,
        }
    }

    fn upper_band(self, count: usize) -> f32 {
        if count == 0 {
            0.0
        } else {
            self.lead * 2.0 + group_width(self, count)
        }
    }
}
/// Between path rows. A send crosses the centre of this gap.
const ROW_GAP: f32 = 16.0;
const HEADER: f32 = 40.0;
const PAD: f32 = 8.0;
/// Room above the pedals for the *Amp* / *Effects* tags on a one-tier row.
const TAG_PAD: f32 = 20.0;
/// Between the upper pedals and the lower well.
const TIER_GAP: f32 = 16.0;
/// Quarter-circle on an orthogonal corner.
const CORNER: f32 = 14.0;
/// Semicircle hop. A vertical run shorter than [`SHORT_RUN`] does not use one.
const HOP_R: f32 = 5.0;
const SHORT_RUN: f32 = 16.0;
/// One lane per path, starting just outside the path cards.
const LANE: f32 = 16.0;
/// The master's bus runs in this margin inside the output column.
const MASTER_BUS_INSET: f32 = 10.0;
/// Cables fan out where they meet a shared terminal.
const INPUT_FAN: f32 = 8.0;
const MASTER_FAN: f32 = 10.0;
/// A jack's vertical drop moves this far into the gap first.
const CLEARANCE: f32 = 10.0;
/// The well's inlet sits inside its left edge, clear of the first pedal.
pub(super) const WELL_EDGE: f32 = 4.0;

/// What the layout needs. Rects and stage lists, not a live app.
pub(crate) struct Input {
    pub input_card: Rect,
    pub channels: Vec<Rect>,
    /// Top-left of the path column.
    pub origin: Pos2,
    pub paths: Vec<PathInput>,
    pub master: Rect,
    pub outputs: Vec<Rect>,
}

pub(crate) struct PathInput {
    pub stages: Vec<ChainStage>,
    /// The gate's and the compressor's slots, so a tier never depends on which
    /// neighbouring rows *Hide disabled* left in `stages`.
    pub gate: StagePlacement,
    pub compressor: StagePlacement,
    pub width: f32,
    pub collapsed: bool,
    /// `routes[input][0] || routes[input][1]`, one flag per input channel.
    pub feeds: [bool; 2],
    /// Indexes into [`Input::paths`] this path sends to.
    pub sends: Vec<usize>,
    pub is_return: bool,
    pub muted: bool,
    /// Current meter level, 0–1. The painter turns it into cable alpha.
    pub level: f32,
    pub colour: u8,
    /// Lower-well offset in points.  The layout clamps it to
    /// [`PathRow::middle_scroll_max`].
    pub(crate) middle_scroll: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tier {
    One,
    Two,
    Collapsed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Band {
    Front,
    Middle,
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PedalKind {
    Stage(ChainStage),
    AddEffect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

/// A point a stroke may start or end on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Port {
    /// Channel, then the path it feeds.
    Input(usize, usize),
    Inlet(usize),
    Outlet(usize),
    MiddleIn(usize),
    MiddleOut(usize),
    /// One socket per path on the master's left edge.
    MasterIn(usize),
    MasterOut,
    Output(usize),
    /// The master bus at one output's inlet y.
    Bus(usize),
    Jack(usize, usize, Side),
}

pub(crate) struct Pedal {
    pub rect: Rect,
    pub(crate) kind: PedalKind,
    pub(crate) band: Band,
}

pub(crate) struct PathRow {
    pub rect: Rect,
    pub tier: Tier,
    pub pedals: Vec<Pedal>,
    /// Unshifted overflow of the middle band, kept because the scroll moves
    /// the pedal rects it was measured from.
    middle_scroll_max: f32,
    /// The scroll the layout applied, after clamping.
    shift: f32,
    /// The back pedals sit in the lower well because the upper tier is too
    /// narrow for both ends.
    back_in_well: bool,
}

impl PathRow {
    pub(crate) fn header(&self) -> Rect {
        Rect::from_min_max(
            self.rect.min,
            pos2(self.rect.right(), self.rect.top() + HEADER),
        )
    }

    pub(crate) fn middle_well(&self) -> Option<Rect> {
        (self.tier == Tier::Two).then(|| {
            let top = lower_top(self.rect);
            Rect::from_min_max(
                pos2(self.rect.left(), top),
                pos2(self.rect.right(), top + PEDAL_H),
            )
        })
    }

    /// Zero when the middle band fits the well, else its overflow at scroll 0.
    pub(crate) fn middle_scroll_max(&self) -> f32 {
        self.middle_scroll_max
    }

    pub(crate) fn back_in_well(&self) -> bool {
        self.back_in_well
    }
}

pub(crate) struct Ports {
    /// `[channel][path]`, fanned around the channel's centre.
    pub inputs: Vec<Vec<Pos2>>,
    pub inlets: Vec<Pos2>,
    pub outlets: Vec<Pos2>,
    pub middle_in: Vec<Option<Pos2>>,
    pub middle_out: Vec<Option<Pos2>>,
    /// One socket per path, fanned around the master's centre.
    pub master_in: Vec<Pos2>,
    pub master_out: Pos2,
    pub outputs: Vec<Pos2>,
    pub bus: Vec<Pos2>,
    /// Left and right jack of each pedal, in row order.
    pub jacks: Vec<Vec<(Pos2, Pos2)>>,
}

impl Ports {
    pub(crate) fn resolve(&self, port: Port) -> Pos2 {
        match port {
            Port::Input(channel, path) => self.inputs[channel][path],
            Port::Inlet(index) => self.inlets[index],
            Port::Outlet(index) => self.outlets[index],
            Port::MiddleIn(index) => self.middle_in[index].unwrap_or(Pos2::ZERO),
            Port::MiddleOut(index) => self.middle_out[index].unwrap_or(Pos2::ZERO),
            Port::MasterIn(path) => self.master_in[path],
            Port::MasterOut => self.master_out,
            Port::Output(index) => self.outputs[index],
            Port::Bus(index) => self.bus[index],
            Port::Jack(path, pedal, side) => {
                let (left, right) = self.jacks[path][pedal];
                match side {
                    Side::Left => left,
                    Side::Right => right,
                }
            }
        }
    }
}

pub(crate) struct Stroke {
    pub start: Port,
    pub end: Port,
    /// Points between the ports. Corners and hops live here.
    pub interior: Vec<Pos2>,
    pub muted: bool,
    pub level: f32,
    pub colour: Option<u8>,
}

pub(crate) struct Board {
    pub rows: Vec<PathRow>,
    pub ports: Ports,
    pub strokes: Vec<Stroke>,
}

impl Board {
    /// The stroke, with the start port first and the end port last.
    pub(crate) fn points(&self, stroke: &Stroke) -> Vec<Pos2> {
        let mut points = Vec::with_capacity(stroke.interior.len() + 2);
        points.push(self.ports.resolve(stroke.start));
        points.extend(stroke.interior.iter().copied());
        let end = self.ports.resolve(stroke.end);
        if points
            .last()
            .is_none_or(|point| (*point - end).length() > 0.05)
        {
            points.push(end);
        } else if let Some(last) = points.last_mut() {
            *last = end;
        }
        points
    }
}

struct Groups {
    front: Vec<ChainStage>,
    middle: Vec<ChainStage>,
    back: Vec<ChainStage>,
}

/// Front and back stay on the upper tier. The middle, including a post
/// NAM and *+ Add effect*, drops as one group when the row is too narrow.
fn split_stages(stages: &[ChainStage], gate: StagePlacement, compressor: StagePlacement) -> Groups {
    let mut front = Vec::new();
    let mut middle = Vec::new();
    let mut back = Vec::new();
    for stage in stages {
        match stage {
            // Double sits ahead of Pitch. A return's list has neither.
            ChainStage::Double | ChainStage::Pitch | ChainStage::PreEq => front.push(*stage),
            // The slot decides the tier, not the neighbours: *Hide disabled*
            // can take the pre EQ or the cab out of the list.
            ChainStage::Comp => match compressor {
                StagePlacement::Input | StagePlacement::BeforeEffects => front.push(*stage),
                StagePlacement::AfterEffects => middle.push(*stage),
                StagePlacement::Output => back.push(*stage),
            },
            ChainStage::Gate => match gate {
                StagePlacement::BeforeEffects => front.push(*stage),
                StagePlacement::Output | StagePlacement::Input | StagePlacement::AfterEffects => {
                    back.push(*stage)
                }
            },
            ChainStage::Nam(_) | ChainStage::Effect(_) => middle.push(*stage),
            ChainStage::Cab | ChainStage::PostEq => back.push(*stage),
        }
    }
    Groups {
        front,
        middle,
        back,
    }
}

fn group_width(metrics: PedalMetrics, count: usize) -> f32 {
    if count == 0 {
        0.0
    } else {
        count as f32 * metrics.width + (count - 1) as f32 * metrics.wire
    }
}

fn one_tier_width(metrics: PedalMetrics, front: usize, middle: usize, back: usize) -> f32 {
    let mut width = metrics.lead;
    let mut groups = 0usize;
    for count in [front, middle, back] {
        if count == 0 {
            continue;
        }
        if groups > 0 {
            width += metrics.wire;
        }
        width += group_width(metrics, count);
        groups += 1;
    }
    width + metrics.lead
}

/// Both ends fit side by side on the upper tier, with a wire between.
fn upper_fits(metrics: PedalMetrics, front: usize, back: usize, width: f32) -> bool {
    let gap = if front > 0 && back > 0 {
        metrics.wire
    } else {
        0.0
    };
    metrics.lead * 2.0 + group_width(metrics, front) + gap + group_width(metrics, back)
        <= width + 0.5
}

fn row_height(tier: Tier) -> f32 {
    match tier {
        Tier::Collapsed => HEADER,
        Tier::One => HEADER + TAG_PAD + PEDAL_H + PAD,
        Tier::Two => HEADER + PAD + PEDAL_H + TIER_GAP + PEDAL_H + PAD,
    }
}

fn tag_pad(tier: Tier) -> f32 {
    if tier == Tier::One {
        TAG_PAD
    } else {
        PAD
    }
}

fn upper_top(rect: Rect, tier: Tier) -> f32 {
    rect.top() + HEADER + tag_pad(tier)
}

fn lower_top(rect: Rect) -> f32 {
    upper_top(rect, Tier::Two) + PEDAL_H + TIER_GAP
}

fn jack_y(top: f32) -> f32 {
    top + PEDAL_H * 0.5
}

fn channel_y(rect: Rect) -> f32 {
    upper_top(rect, Tier::Two) + PEDAL_H + TIER_GAP * 0.5
}

fn pedal(metrics: PedalMetrics, x: f32, top: f32, kind: PedalKind, band: Band) -> Pedal {
    Pedal {
        rect: Rect::from_min_size(pos2(x, top), Vec2::new(metrics.width, metrics.height)),
        kind,
        band,
    }
}

fn stage_kinds(stages: &[ChainStage]) -> Vec<PedalKind> {
    stages.iter().copied().map(PedalKind::Stage).collect()
}

fn place_band(
    metrics: PedalMetrics,
    out: &mut Vec<Pedal>,
    x: &mut f32,
    top: f32,
    kinds: &[PedalKind],
    band: Band,
) {
    for (index, kind) in kinds.iter().enumerate() {
        if index > 0 {
            *x += metrics.wire;
        }
        out.push(pedal(metrics, *x, top, *kind, band));
        *x += metrics.width;
    }
}

fn place_row(row: &PathRow, groups: &Groups, metrics: PedalMetrics) -> Vec<Pedal> {
    if row.tier == Tier::Collapsed {
        return Vec::new();
    }
    let rect = row.rect;
    let mut pedals = Vec::new();
    let upper = row.header().bottom() + tag_pad(row.tier);
    let front = stage_kinds(&groups.front);
    let mut middle = stage_kinds(&groups.middle);
    middle.push(PedalKind::AddEffect);
    let back = stage_kinds(&groups.back);
    if row.tier == Tier::One {
        let mut x = rect.left() + metrics.lead;
        place_band(metrics, &mut pedals, &mut x, upper, &front, Band::Front);
        if !front.is_empty() {
            x += metrics.wire;
        }
        place_band(metrics, &mut pedals, &mut x, upper, &middle, Band::Middle);
        if !back.is_empty() {
            x = rect.right() - metrics.lead - group_width(metrics, back.len());
            place_band(metrics, &mut pedals, &mut x, upper, &back, Band::Back);
        }
        return pedals;
    }
    let mut x = rect.left() + metrics.lead;
    place_band(metrics, &mut pedals, &mut x, upper, &front, Band::Front);
    if !row.back_in_well && !back.is_empty() {
        x = rect.right() - metrics.lead - group_width(metrics, back.len());
        place_band(metrics, &mut pedals, &mut x, upper, &back, Band::Back);
    }
    let lower = lower_top(rect);
    let mut x = rect.left() + metrics.lead;
    place_band(metrics, &mut pedals, &mut x, lower, &middle, Band::Middle);
    if row.back_in_well && !back.is_empty() {
        x += metrics.wire;
        place_band(metrics, &mut pedals, &mut x, lower, &back, Band::Back);
    }
    pedals
}

/// The last well pedal's right edge is the unshifted stop.
fn middle_overflow(rect: Rect, pedals: &[Pedal], back_in_well: bool, metrics: PedalMetrics) -> f32 {
    let Some(last) = pedals
        .iter()
        .filter(|pedal| pedal.band == Band::Middle || (back_in_well && pedal.band == Band::Back))
        .max_by(|left, right| left.rect.left().total_cmp(&right.rect.left()))
    else {
        return 0.0;
    };
    (last.rect.right() - (rect.right() - metrics.lead)).max(0.0)
}

/// The upper tier and the well ports stay put.
fn scroll_middle(pedals: &mut [Pedal], shift: f32, back_in_well: bool) {
    if shift <= 0.0 {
        return;
    }
    for pedal in pedals
        .iter_mut()
        .filter(|pedal| pedal.band == Band::Middle || (back_in_well && pedal.band == Band::Back))
    {
        pedal.rect = pedal.rect.translate(Vec2::new(-shift, 0.0));
    }
}

fn jack_pair(pedal: &Pedal) -> (Pos2, Pos2) {
    let y = pedal.rect.center().y;
    (pos2(pedal.rect.left(), y), pos2(pedal.rect.right(), y))
}

fn dedup(points: Vec<Pos2>) -> Vec<Pos2> {
    let mut out: Vec<Pos2> = Vec::with_capacity(points.len());
    for point in points {
        if out
            .last()
            .is_none_or(|have| (*have - point).length() > 0.25)
        {
            out.push(point);
        }
    }
    out
}

fn is_vertical(a: Pos2, b: Pos2) -> bool {
    (a.x - b.x).abs() < 0.4 && (a.y - b.y).abs() > 1.0
}

fn is_horizontal(a: Pos2, b: Pos2) -> bool {
    (a.y - b.y).abs() < 0.4 && (a.x - b.x).abs() > 1.0
}

/// A 14 pt quarter circle, shrunk when the two runs cannot hold it.
fn corner_arc(prev: Pos2, corner: Pos2, next: Pos2) -> Option<Vec<Pos2>> {
    if !((is_horizontal(prev, corner) && is_vertical(corner, next))
        || (is_vertical(prev, corner) && is_horizontal(corner, next)))
    {
        return None;
    }
    let in_dir = corner - prev;
    let out_dir = next - corner;
    let in_len = in_dir.length();
    let out_len = out_dir.length();
    let radius = (in_len * 0.5).min(out_len * 0.5).min(CORNER);
    if radius < 1.0 {
        return None;
    }
    let v1 = in_dir / in_len;
    let v2 = out_dir / out_len;
    let start = corner - v1 * radius;
    // The centre sits one radius in from the corner along both runs.
    let centre = start + v2 * radius;
    const STEPS: usize = 6;
    let mut points = Vec::with_capacity(STEPS + 1);
    for step in 0..=STEPS {
        let angle = step as f32 / STEPS as f32 * std::f32::consts::FRAC_PI_2;
        let offset = (-v2) * angle.cos() + v1 * angle.sin();
        points.push(centre + offset * radius);
    }
    Some(points)
}

fn round_corners(poly: Vec<Pos2>) -> Vec<Pos2> {
    if poly.len() < 3 {
        return poly;
    }
    let mut out = vec![poly[0]];
    for index in 1..poly.len() - 1 {
        if let Some(arc) = corner_arc(poly[index - 1], poly[index], poly[index + 1]) {
            let skip = usize::from(
                out.last()
                    .is_some_and(|point| (*point - arc[0]).length() < 0.2),
            );
            out.extend(arc.into_iter().skip(skip));
        } else {
            out.push(poly[index]);
        }
    }
    let last = *poly.last().unwrap_or(&poly[0]);
    if out
        .last()
        .is_none_or(|point| (*point - last).length() > 0.2)
    {
        out.push(last);
    }
    out
}

struct Hop {
    at: Pos2,
    vertical: bool,
    sign: f32,
}

fn hop_arc(hop: &Hop) -> Vec<Pos2> {
    const STEPS: usize = 6;
    let mut points = Vec::with_capacity(STEPS + 1);
    for step in 0..=STEPS {
        let angle =
            -std::f32::consts::FRAC_PI_2 + step as f32 / STEPS as f32 * std::f32::consts::PI;
        if hop.vertical {
            points.push(pos2(
                hop.at.x + hop.sign * HOP_R * angle.cos(),
                hop.at.y + HOP_R * angle.sin(),
            ));
        } else {
            points.push(pos2(
                hop.at.x + HOP_R * angle.sin(),
                hop.at.y + hop.sign * HOP_R * angle.cos(),
            ));
        }
    }
    points
}

fn on_segment(a: Pos2, b: Pos2, point: Pos2) -> bool {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1.0 {
        return false;
    }
    let t = (point - a).dot(ab) / len2;
    if !(0.02..=0.98).contains(&t) {
        return false;
    }
    let closest = a + ab * t;
    (closest - point).length() < 0.8
}

fn insert_hops(poly: &[Pos2], hops: &[Hop]) -> Vec<Pos2> {
    if poly.is_empty() {
        return Vec::new();
    }
    let mut out = vec![poly[0]];
    for pair in poly.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let mut here: Vec<&Hop> = hops
            .iter()
            .filter(|hop| on_segment(start, end, hop.at))
            .collect();
        here.sort_by(|left, right| {
            (left.at - start)
                .length()
                .total_cmp(&(right.at - start).length())
        });
        for hop in here {
            let mut arc = hop_arc(hop);
            if (arc[0] - start).length() > (*arc.last().unwrap_or(&arc[0]) - start).length() {
                arc.reverse();
            }
            let skip = usize::from(
                out.last()
                    .is_some_and(|point| (*point - arc[0]).length() < 0.2),
            );
            out.extend(arc.into_iter().skip(skip));
        }
        if out.last().is_none_or(|point| (*point - end).length() > 0.2) {
            out.push(end);
        }
    }
    out
}

struct Hit {
    a: usize,
    b: usize,
    at: Pos2,
    a_vertical: bool,
}

fn interior_cross(
    vertical0: Pos2,
    vertical1: Pos2,
    horizontal0: Pos2,
    horizontal1: Pos2,
) -> Option<Pos2> {
    let x = vertical0.x;
    let y = horizontal0.y;
    let (y0, y1) = (vertical0.y.min(vertical1.y), vertical0.y.max(vertical1.y));
    let (x0, x1) = (
        horizontal0.x.min(horizontal1.x),
        horizontal0.x.max(horizontal1.x),
    );
    if x > x0 + 0.5 && x < x1 - 0.5 && y > y0 + 0.5 && y < y1 - 0.5 {
        Some(pos2(x, y))
    } else {
        None
    }
}

fn hits(polys: &[Vec<Pos2>]) -> Vec<Hit> {
    let mut found = Vec::new();
    for left in 0..polys.len() {
        for right in left + 1..polys.len() {
            for left_seg in polys[left].windows(2) {
                for right_seg in polys[right].windows(2) {
                    let hit = if is_vertical(left_seg[0], left_seg[1])
                        && is_horizontal(right_seg[0], right_seg[1])
                    {
                        interior_cross(left_seg[0], left_seg[1], right_seg[0], right_seg[1])
                            .map(|at| (at, true))
                    } else if is_horizontal(left_seg[0], left_seg[1])
                        && is_vertical(right_seg[0], right_seg[1])
                    {
                        interior_cross(right_seg[0], right_seg[1], left_seg[0], left_seg[1])
                            .map(|at| (at, false))
                    } else {
                        None
                    };
                    if let Some((at, a_vertical)) = hit {
                        found.push(Hit {
                            a: left,
                            b: right,
                            at,
                            a_vertical,
                        });
                    }
                }
            }
        }
    }
    found
}

fn segment_len_through(poly: &[Pos2], at: Pos2, vertical: bool) -> f32 {
    for pair in poly.windows(2) {
        let aligned = if vertical {
            is_vertical(pair[0], pair[1])
        } else {
            is_horizontal(pair[0], pair[1])
        };
        if aligned && on_segment(pair[0], pair[1], at) {
            return (pair[1] - pair[0]).length();
        }
    }
    f32::MAX
}

struct GutterCable {
    path: usize,
    start: Port,
    end: Port,
    poly: Vec<Pos2>,
}

fn lane_x(column_left: f32, column_right: f32, lane: usize, right_side: bool) -> f32 {
    let step = LANE * (lane as f32 + 1.0);
    if right_side {
        column_right + step
    } else {
        column_left - step
    }
}

fn master_poly(outlet: Pos2, inlet: Pos2, lane_x: f32) -> Vec<Pos2> {
    dedup(vec![
        outlet,
        pos2(lane_x, outlet.y),
        pos2(lane_x, inlet.y),
        inlet,
    ])
}

fn input_poly(from: Pos2, inlet: Pos2, lane_x: f32) -> Vec<Pos2> {
    dedup(vec![
        from,
        pos2(lane_x, from.y),
        pos2(lane_x, inlet.y),
        inlet,
    ])
}

fn send_poly(outlet: Pos2, inlet: Pos2, right_x: f32, left_x: f32, gap_y: f32) -> Vec<Pos2> {
    dedup(vec![
        outlet,
        pos2(right_x, outlet.y),
        pos2(right_x, gap_y),
        pos2(left_x, gap_y),
        pos2(left_x, inlet.y),
        inlet,
    ])
}

/// The gap the send crosses: the one touching the return, on the
/// sender's side, so the stroke stays off both cards.
fn send_gap(rows: &[PathRow], sender: usize, return_path: usize) -> f32 {
    let row = &rows[return_path];
    if return_path > sender {
        row.rect.top() - ROW_GAP * 0.5
    } else {
        row.rect.bottom() + ROW_GAP * 0.5
    }
}

fn away_from_cards(x: f32, column_left: f32, column_right: f32) -> f32 {
    if x >= column_right - 1.0 {
        1.0
    } else if x <= column_left + 1.0 {
        -1.0
    } else if (x - column_right).abs() < (x - column_left).abs() {
        1.0
    } else {
        -1.0
    }
}

/// Positive y is down, so `1` bulges toward the bottom of the screen.  A
/// centred gap is the same distance from both cards.  The upper edge wins
/// that tie so the arc does not climb into the card above the gap.
/// Inside a row that same edge is the near side of the card, and the sign
/// flips so the arc leaves through it instead of bulging further in.
fn away_from_rows(y: f32, rows: &[PathRow]) -> f32 {
    let mut best_dist = f32::MAX;
    let mut best_edge = y;
    let mut row_top = f32::NAN;
    let mut row_bottom = f32::NAN;
    for row in rows {
        for edge in [row.rect.top(), row.rect.bottom()] {
            let dist = (y - edge).abs();
            let closer = dist < best_dist - 0.01;
            let tied_upper = (dist - best_dist).abs() <= 0.01 && edge < best_edge;
            if closer || tied_upper {
                best_dist = dist;
                best_edge = edge;
                row_top = row.rect.top();
                row_bottom = row.rect.bottom();
            }
        }
    }
    let away = if best_edge <= y { 1.0 } else { -1.0 };
    if y > row_top && y < row_bottom {
        -away
    } else {
        away
    }
}

fn next_free(lanes: &[usize], path: usize, start: usize) -> usize {
    let mut lane = start;
    while lanes
        .iter()
        .enumerate()
        .any(|(index, taken)| index != path && *taken == lane)
    {
        lane += 1;
    }
    lane
}

/// Lane 0 is the track nearest the path cards, so a row's own vertical
/// run stays clear of the horizontal runs further along the column.
/// A vertical shorter than [`SHORT_RUN`] cannot hold a hop, so that
/// path takes the next free lane and the runs are built again.
fn settle_lanes(
    cables: &mut [GutterCable],
    lanes: &mut [usize],
    rebuild: impl Fn(&mut [GutterCable], &[usize]),
) {
    rebuild(cables, lanes);
    for _ in 0..lanes.len() + 4 {
        let polys: Vec<Vec<Pos2>> = cables.iter().map(|cable| cable.poly.clone()).collect();
        let mut bumped = false;
        for hit in hits(&polys) {
            let (vertical, horizontal) = if hit.a_vertical {
                (hit.a, hit.b)
            } else {
                (hit.b, hit.a)
            };
            let vertical_path = cables[vertical].path;
            let horizontal_path = cables[horizontal].path;
            if lanes[vertical_path] <= lanes[horizontal_path] {
                continue;
            }
            let length = segment_len_through(&cables[vertical].poly, hit.at, true);
            if length >= SHORT_RUN {
                continue;
            }
            // `next_free` treats this path's own lane as open, so a search
            // that starts on it returns the lane the run already has.
            let lane = next_free(lanes, vertical_path, lanes[vertical_path] + 1);
            if lane != lanes[vertical_path] {
                lanes[vertical_path] = lane;
                rebuild(cables, lanes);
                bumped = true;
                break;
            }
        }
        if !bumped {
            break;
        }
    }
}

fn hops_for(
    cables: &[GutterCable],
    lanes: &[usize],
    rows: &[PathRow],
    column_left: f32,
    column_right: f32,
) -> Vec<Vec<Hop>> {
    let polys: Vec<Vec<Pos2>> = cables.iter().map(|cable| cable.poly.clone()).collect();
    let mut hops: Vec<Vec<Hop>> = (0..cables.len()).map(|_| Vec::new()).collect();
    for hit in hits(&polys) {
        let (vertical, horizontal) = if hit.a_vertical {
            (hit.a, hit.b)
        } else {
            (hit.b, hit.a)
        };
        let further_is_vertical = lanes[cables[vertical].path] > lanes[cables[horizontal].path];
        // The arc is wider than a short run.  The lane pass moves that
        // cable.  A crossing that is still there stays straight.
        if further_is_vertical {
            let length = segment_len_through(&cables[vertical].poly, hit.at, true);
            if length < SHORT_RUN {
                continue;
            }
        }
        let cable = if further_is_vertical {
            vertical
        } else {
            horizontal
        };
        // The cable in the lane further from the cards is the one that bulges.
        let sign = if further_is_vertical {
            away_from_cards(hit.at.x, column_left, column_right)
        } else {
            away_from_rows(hit.at.y, rows)
        };
        hops[cable].push(Hop {
            at: hit.at,
            vertical: further_is_vertical,
            sign,
        });
    }
    hops
}

fn finish(full: Vec<Pos2>, start: Port, end: Port, path: &PathInput) -> Stroke {
    let mut interior = full;
    if !interior.is_empty() {
        interior.remove(0);
    }
    if !interior.is_empty() {
        interior.pop();
    }
    Stroke {
        start,
        end,
        interior,
        muted: path.muted,
        level: path.level.clamp(0.0, 1.0),
        colour: Some(path.colour),
    }
}

fn push_run(strokes: &mut Vec<Stroke>, full: Vec<Pos2>, start: Port, end: Port, path: &PathInput) {
    if full.len() < 2 {
        return;
    }
    if (full[0] - *full.last().unwrap_or(&full[0])).length() < 0.5 && full.len() == 2 {
        return;
    }
    strokes.push(finish(full, start, end, path));
}

fn index_of(pedals: &[Pedal], band: Band, last: bool) -> Option<usize> {
    let mut found = None;
    for (index, pedal) in pedals.iter().enumerate() {
        if pedal.band == band {
            found = Some(index);
            if !last {
                return found;
            }
        }
    }
    found
}

fn sorted_indexes(row: &PathRow, band: Option<Band>) -> Vec<usize> {
    let mut indexes: Vec<usize> = (0..row.pedals.len())
        .filter(|&index| band.is_none_or(|band| row.pedals[index].band == band))
        .collect();
    indexes.sort_by(|&left, &right| {
        row.pedals[left]
            .rect
            .left()
            .total_cmp(&row.pedals[right].rect.left())
    });
    indexes
}

fn wire_jacks(
    strokes: &mut Vec<Stroke>,
    row_index: usize,
    row: &PathRow,
    indexes: &[usize],
    path: &PathInput,
) {
    for pair in indexes.windows(2) {
        push_run(
            strokes,
            vec![
                jack_pair(&row.pedals[pair[0]]).1,
                jack_pair(&row.pedals[pair[1]]).0,
            ],
            Port::Jack(row_index, pair[0], Side::Right),
            Port::Jack(row_index, pair[1], Side::Left),
            path,
        );
    }
}

/// The elbow is fixed on the well's right edge.  A jack already past
/// that edge belongs to the scroll and is not drawn back to it.
fn reach_middle_out(
    strokes: &mut Vec<Stroke>,
    row_index: usize,
    row: &PathRow,
    ports: &Ports,
    path: &PathInput,
) {
    let Some(edge) = ports.middle_out[row_index] else {
        return;
    };
    let indexes = sorted_indexes(row, Some(Band::Middle));
    if indexes.is_empty() {
        return;
    }
    let mut ended = false;
    for pair in indexes.windows(2) {
        let from = jack_pair(&row.pedals[pair[0]]).1;
        let to = jack_pair(&row.pedals[pair[1]]).0;
        if from.x <= edge.x + 0.5 && to.x > edge.x + 0.5 {
            push_run(
                strokes,
                vec![from, edge],
                Port::Jack(row_index, pair[0], Side::Right),
                Port::MiddleOut(row_index),
                path,
            );
            ended = true;
        } else {
            push_run(
                strokes,
                vec![from, to],
                Port::Jack(row_index, pair[0], Side::Right),
                Port::Jack(row_index, pair[1], Side::Left),
                path,
            );
        }
    }
    if ended {
        return;
    }
    let Some(&last) = indexes.last() else {
        return;
    };
    let from = jack_pair(&row.pedals[last]).1;
    if from.x <= edge.x + 0.5 {
        push_run(
            strokes,
            vec![from, edge],
            Port::Jack(row_index, last, Side::Right),
            Port::MiddleOut(row_index),
            path,
        );
    } else if let Some(&visible) = indexes
        .iter()
        .rev()
        .find(|&&index| jack_pair(&row.pedals[index]).1.x <= edge.x + 0.5)
    {
        // The edge cuts through a pedal; the run still ends on the socket.
        push_run(
            strokes,
            vec![jack_pair(&row.pedals[visible]).1, edge],
            Port::Jack(row_index, visible, Side::Right),
            Port::MiddleOut(row_index),
            path,
        );
    }
}

fn internal_strokes(
    row_index: usize,
    row: &PathRow,
    path: &PathInput,
    ports: &Ports,
    strokes: &mut Vec<Stroke>,
) {
    if row.tier == Tier::Collapsed {
        return;
    }
    if row.tier == Tier::One {
        // The three bands share a jack y.  The back pedals are right-aligned,
        // so the wire into them is the long gap, not a new joint.
        wire_jacks(strokes, row_index, row, &sorted_indexes(row, None), path);
    } else {
        wire_jacks(
            strokes,
            row_index,
            row,
            &sorted_indexes(row, Some(Band::Front)),
            path,
        );
        if row.back_in_well {
            if index_of(&row.pedals, Band::Back, false).is_some() {
                let well: Vec<usize> = {
                    let mut indexes: Vec<usize> = (0..row.pedals.len())
                        .filter(|&index| {
                            matches!(row.pedals[index].band, Band::Middle | Band::Back)
                        })
                        .collect();
                    indexes.sort_by(|&left, &right| {
                        row.pedals[left]
                            .rect
                            .left()
                            .total_cmp(&row.pedals[right].rect.left())
                    });
                    indexes
                };
                wire_jacks(strokes, row_index, row, &well, path);
            } else {
                reach_middle_out(strokes, row_index, row, ports, path);
            }
        } else {
            wire_jacks(
                strokes,
                row_index,
                row,
                &sorted_indexes(row, Some(Band::Back)),
                path,
            );
            reach_middle_out(strokes, row_index, row, ports, path);
        }
    }
    let inlet = Port::Inlet(row_index);
    let outlet = Port::Outlet(row_index);
    let first = if row.tier == Tier::Two {
        index_of(&row.pedals, Band::Front, false)
    } else {
        index_of(&row.pedals, Band::Front, false)
            .or_else(|| index_of(&row.pedals, Band::Middle, false))
            .or_else(|| index_of(&row.pedals, Band::Back, false))
    };
    let last = if row.tier == Tier::Two {
        index_of(&row.pedals, Band::Back, true)
    } else {
        index_of(&row.pedals, Band::Back, true)
            .or_else(|| index_of(&row.pedals, Band::Middle, true))
            .or_else(|| index_of(&row.pedals, Band::Front, true))
    };
    if let Some(index) = first {
        let jack = jack_pair(&row.pedals[index]).0;
        push_run(
            strokes,
            vec![pos2(row.rect.left(), jack.y), jack],
            inlet,
            Port::Jack(row_index, index, Side::Left),
            path,
        );
    }
    if let Some(index) = last {
        let jack = jack_pair(&row.pedals[index]).1;
        push_run(
            strokes,
            vec![jack, pos2(row.rect.right(), jack.y)],
            Port::Jack(row_index, index, Side::Right),
            outlet,
            path,
        );
    }
    if row.tier != Tier::Two {
        return;
    }
    let (Some(middle_in), Some(middle_out)) =
        (ports.middle_in[row_index], ports.middle_out[row_index])
    else {
        return;
    };
    let y = channel_y(row.rect);
    let (start, from) = match index_of(&row.pedals, Band::Front, true) {
        Some(index) => (
            Port::Jack(row_index, index, Side::Right),
            jack_pair(&row.pedals[index]).1,
        ),
        None => (inlet, ports.inlets[row_index]),
    };
    let clear = pos2(from.x + CLEARANCE, from.y);
    let full = round_corners(dedup(vec![
        from,
        clear,
        pos2(clear.x, y),
        pos2(middle_in.x, y),
        middle_in,
    ]));
    push_run(strokes, full, start, Port::MiddleIn(row_index), path);
    if let Some(index) = index_of(&row.pedals, Band::Middle, false) {
        let jack = jack_pair(&row.pedals[index]).0;
        if jack.x > middle_in.x + 0.5 {
            push_run(
                strokes,
                vec![middle_in, jack],
                Port::MiddleIn(row_index),
                Port::Jack(row_index, index, Side::Left),
                path,
            );
        }
    }
    let outlet_at = ports.outlets[row_index];
    match index_of(&row.pedals, Band::Back, false) {
        Some(index) if !row.back_in_well => {
            let to = jack_pair(&row.pedals[index]).0;
            let inner = pos2(to.x - CLEARANCE, y);
            let full = round_corners(dedup(vec![
                middle_out,
                pos2(middle_out.x, y),
                inner,
                pos2(inner.x, to.y),
                to,
            ]));
            push_run(
                strokes,
                full,
                Port::MiddleOut(row_index),
                Port::Jack(row_index, index, Side::Left),
                path,
            );
        }
        // A folded outlet already sits at the well's jack height.
        None => {
            let full = if (outlet_at.y - middle_out.y).abs() < 0.5 {
                vec![middle_out, outlet_at]
            } else {
                let inner = pos2(outlet_at.x - CLEARANCE, y);
                round_corners(dedup(vec![
                    middle_out,
                    pos2(middle_out.x, y),
                    inner,
                    pos2(inner.x, outlet_at.y),
                    outlet_at,
                ]))
            };
            push_run(strokes, full, Port::MiddleOut(row_index), outlet, path);
        }
        Some(_) => {}
    }
}

fn bus_strokes(ports: &Ports) -> Vec<Stroke> {
    let mut strokes = Vec::new();
    let Some(last) = ports.bus.len().checked_sub(1) else {
        return strokes;
    };
    strokes.push(Stroke {
        start: Port::MasterOut,
        end: Port::Bus(last),
        interior: Vec::new(),
        muted: false,
        level: 0.0,
        colour: None,
    });
    for index in 0..ports.outputs.len() {
        let from = ports.bus[index];
        let to = ports.outputs[index];
        if (from - to).length() < 0.5 {
            continue;
        }
        strokes.push(Stroke {
            start: Port::Bus(index),
            end: Port::Output(index),
            interior: Vec::new(),
            muted: false,
            level: 0.0,
            colour: None,
        });
    }
    strokes
}

fn gutter_cables(rows: &[PathRow], ports: &Ports, input: &Input) -> Vec<GutterCable> {
    let mut cables = Vec::new();
    for (index, path) in input.paths.iter().enumerate() {
        if !path.is_return {
            for (channel, feeds) in path.feeds.iter().copied().enumerate() {
                if !feeds || channel >= ports.inputs.len() {
                    continue;
                }
                cables.push(GutterCable {
                    path: index,
                    start: Port::Input(channel, index),
                    end: Port::Inlet(index),
                    poly: Vec::new(),
                });
            }
        }
        cables.push(GutterCable {
            path: index,
            start: Port::Outlet(index),
            end: Port::MasterIn(index),
            poly: Vec::new(),
        });
        if path.is_return {
            continue;
        }
        for &target in &path.sends {
            if target == index || target >= rows.len() || !input.paths[target].is_return {
                continue;
            }
            cables.push(GutterCable {
                path: index,
                start: Port::Outlet(index),
                end: Port::Inlet(target),
                poly: Vec::new(),
            });
        }
    }
    cables
}

fn fill_polys(
    cables: &mut [GutterCable],
    lanes: &[usize],
    ports: &Ports,
    rows: &[PathRow],
    column_left: f32,
    column_right: f32,
) {
    for cable in cables.iter_mut() {
        let lane = lanes[cable.path];
        cable.poly = match (cable.start, cable.end) {
            (Port::Input(channel, sender), Port::Inlet(path)) => input_poly(
                ports.inputs[channel][sender],
                ports.inlets[path],
                lane_x(column_left, column_right, lane, false),
            ),
            (Port::Outlet(path), Port::MasterIn(master)) => master_poly(
                ports.outlets[path],
                ports.master_in[master],
                lane_x(column_left, column_right, lane, true),
            ),
            (Port::Outlet(path), Port::Inlet(target)) => {
                let gap = send_gap(rows, path, target);
                send_poly(
                    ports.outlets[path],
                    ports.inlets[target],
                    lane_x(column_left, column_right, lane, true),
                    lane_x(column_left, column_right, lane, false),
                    gap,
                )
            }
            _ => Vec::new(),
        };
    }
}

fn row_fits_without_scroll(path: &PathInput, metrics: PedalMetrics) -> bool {
    if path.collapsed {
        return true;
    }
    let split = split_stages(&path.stages, path.gate, path.compressor);
    let front = split.front.len();
    let middle = split.middle.len() + 1;
    let back = split.back.len();
    let fits = |count: usize| metrics.upper_band(count) <= path.width + 0.5;
    if !upper_fits(metrics, front, back, path.width) {
        fits(front) && fits(middle + back)
    } else {
        fits(front) && fits(middle) && fits(back)
    }
}

/// One row's pedals: regular when they fit without horizontal scroll,
/// narrow before the well scrolls, and the fitted fallback below the narrow
/// width.
fn row_metrics(path: &PathInput) -> PedalMetrics {
    if NARROW.upper_band(MAX_UPPER_PEDALS) > path.width + 0.5 {
        return PedalMetrics::for_width(path.width);
    }
    if row_fits_without_scroll(path, REGULAR) {
        REGULAR
    } else {
        NARROW
    }
}

pub(crate) fn layout(input: &Input) -> Board {
    let mut y = input.origin.y;
    let mut rows = Vec::with_capacity(input.paths.len());
    for path in &input.paths {
        let metrics = row_metrics(path);
        let split = split_stages(&path.stages, path.gate, path.compressor);
        let middle = split.middle.len() + usize::from(!path.collapsed);
        let tier = if path.collapsed {
            Tier::Collapsed
        } else if one_tier_width(metrics, split.front.len(), middle, split.back.len())
            <= path.width + 0.5
        {
            Tier::One
        } else {
            Tier::Two
        };
        let back_in_well = tier == Tier::Two
            && !upper_fits(metrics, split.front.len(), split.back.len(), path.width);
        let rect = Rect::from_min_size(
            pos2(input.origin.x, y),
            Vec2::new(path.width, row_height(tier)),
        );
        y += rect.height() + ROW_GAP;
        let mut row = PathRow {
            rect,
            tier,
            pedals: Vec::new(),
            middle_scroll_max: 0.0,
            shift: 0.0,
            back_in_well,
        };
        let pedals = place_row(&row, &split, metrics);
        row.pedals = pedals;
        row.middle_scroll_max = if tier == Tier::Two {
            middle_overflow(rect, &row.pedals, back_in_well, metrics)
        } else {
            0.0
        };
        let shift = path.middle_scroll.max(0.0).min(row.middle_scroll_max());
        row.shift = shift;
        scroll_middle(&mut row.pedals, shift, back_in_well);
        rows.push(row);
    }

    let mut inlets = Vec::with_capacity(rows.len());
    let mut outlets = Vec::with_capacity(rows.len());
    let mut middle_in = Vec::with_capacity(rows.len());
    let mut middle_out = Vec::with_capacity(rows.len());
    let mut jacks = Vec::with_capacity(rows.len());
    for row in &rows {
        let y = if row.tier == Tier::Collapsed {
            row.rect.center().y
        } else {
            jack_y(upper_top(row.rect, row.tier))
        };
        let outlet_y = if row.back_in_well {
            row.pedals
                .iter()
                .filter(|pedal| pedal.band == Band::Middle || pedal.band == Band::Back)
                .max_by(|left, right| left.rect.left().total_cmp(&right.rect.left()))
                .map_or(y, |pedal| pedal.rect.center().y)
        } else {
            y
        };
        inlets.push(pos2(row.rect.left(), y));
        outlets.push(pos2(row.rect.right(), outlet_y));
        let lower = row.middle_well();
        middle_in.push(lower.map(|well| pos2(row.rect.left() + WELL_EDGE, well.center().y)));
        middle_out.push(lower.map(|well| pos2(row.rect.right() - WELL_EDGE, well.center().y)));
        jacks.push(row.pedals.iter().map(jack_pair).collect());
    }

    let path_count = input.paths.len();
    let feeds: Vec<Vec<usize>> = (0..input.channels.len())
        .map(|channel| {
            input
                .paths
                .iter()
                .enumerate()
                .filter(|(_, path)| path.feeds.get(channel).copied().unwrap_or(false))
                .map(|(index, _)| index)
                .collect()
        })
        .collect();
    let inputs: Vec<Vec<Pos2>> = input
        .channels
        .iter()
        .enumerate()
        .map(|(channel, rect)| {
            let users = &feeds[channel];
            (0..path_count)
                .map(|path| {
                    let offset = users
                        .iter()
                        .position(|&user| user == path)
                        .map_or(0.0, |rank| {
                            (rank as f32 - users.len().saturating_sub(1) as f32 * 0.5) * INPUT_FAN
                        });
                    pos2(input.input_card.right(), rect.center().y + offset)
                })
                .collect()
        })
        .collect();
    let master_in: Vec<Pos2> = (0..path_count)
        .map(|path| {
            let offset = (path as f32 - path_count.saturating_sub(1) as f32 * 0.5) * MASTER_FAN;
            pos2(input.master.left(), input.master.center().y + offset)
        })
        .collect();
    let master_out = pos2(
        input.master.left() + MASTER_BUS_INSET,
        input.master.bottom(),
    );
    let outputs: Vec<Pos2> = input
        .outputs
        .iter()
        .map(|output| pos2(output.left(), output.center().y))
        .collect();
    let bus: Vec<Pos2> = outputs
        .iter()
        .map(|output| pos2(master_out.x, output.y))
        .collect();
    let ports = Ports {
        inputs,
        inlets,
        outlets,
        middle_in,
        middle_out,
        master_in,
        master_out,
        outputs,
        bus,
        jacks,
    };

    let column_left = input.origin.x;
    let column_right = input
        .paths
        .iter()
        .map(|path| path.width)
        .fold(0.0, f32::max)
        + column_left;

    let mut strokes = Vec::new();
    for (index, (row, path)) in rows.iter().zip(&input.paths).enumerate() {
        internal_strokes(index, row, path, &ports, &mut strokes);
    }

    let mut cables = gutter_cables(&rows, &ports, input);
    let mut lanes: Vec<usize> = (0..input.paths.len()).collect();
    settle_lanes(&mut cables, &mut lanes, |cables, lanes| {
        fill_polys(cables, lanes, &ports, &rows, column_left, column_right);
    });
    let hops = hops_for(&cables, &lanes, &rows, column_left, column_right);
    for (cable, hops) in cables.iter().zip(hops) {
        let shaped = round_corners(insert_hops(&cable.poly, &hops));
        if shaped.len() < 2 {
            continue;
        }
        let path = &input.paths[cable.path];
        strokes.push(finish(shaped, cable.start, cable.end, path));
    }
    strokes.extend(bus_strokes(&ports));

    Board {
        rows,
        ports,
        strokes,
    }
}

#[cfg(test)]
mod tests;

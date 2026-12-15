use egui::{pos2, Pos2, Rect, Vec2};

use super::{Band, Board, Input, PathInput, PedalKind, Port, Side, Tier};
use rigwerk_audio::StagePlacement;

fn long_chain() -> Vec<crate::app::chain::ChainStage> {
    use crate::app::chain::ChainStage;
    vec![
        ChainStage::Pitch,
        ChainStage::PreEq,
        ChainStage::Gate,
        ChainStage::Nam(0),
        ChainStage::Effect(0),
        ChainStage::Effect(1),
        ChainStage::Cab,
        ChainStage::PostEq,
    ]
}

fn post_nam_chain() -> Vec<crate::app::chain::ChainStage> {
    use crate::app::chain::ChainStage;
    vec![
        ChainStage::Pitch,
        ChainStage::PreEq,
        ChainStage::Nam(0),
        ChainStage::Effect(0),
        ChainStage::Nam(1),
        ChainStage::Cab,
        ChainStage::PostEq,
    ]
}

fn return_chain() -> Vec<crate::app::chain::ChainStage> {
    use crate::app::chain::ChainStage;
    vec![
        ChainStage::PreEq,
        ChainStage::Nam(0),
        ChainStage::Cab,
        ChainStage::PostEq,
    ]
}

fn path(
    stages: Vec<crate::app::chain::ChainStage>,
    width: f32,
    collapsed: bool,
    feeds: [bool; 2],
    sends: Vec<usize>,
    is_return: bool,
) -> PathInput {
    PathInput {
        stages,
        gate: StagePlacement::BeforeEffects,
        compressor: StagePlacement::Input,
        width,
        collapsed,
        feeds,
        sends,
        is_return,
        muted: false,
        level: 0.0,
        colour: 0,
        middle_scroll: 0.0,
    }
}

fn fixture(paths: Vec<PathInput>) -> (Input, Board) {
    let input_card = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(184.0, 1200.0));
    let channels = vec![
        Rect::from_min_size(pos2(12.0, 26.0), Vec2::new(160.0, 28.0)),
        Rect::from_min_size(pos2(12.0, 70.0), Vec2::new(160.0, 28.0)),
    ];
    let column_right = 280.0 + paths.iter().map(|path| path.width).fold(0.0, f32::max);
    let master = Rect::from_min_size(pos2(column_right + 96.0, 0.0), Vec2::new(256.0, 120.0));
    let out_left = master.center().x + 14.0;
    let outputs = vec![
        Rect::from_min_size(pos2(out_left, 160.0), Vec2::new(100.0, 80.0)),
        Rect::from_min_size(pos2(out_left, 260.0), Vec2::new(100.0, 80.0)),
    ];
    let input = Input {
        input_card,
        channels,
        origin: pos2(280.0, 0.0),
        paths,
        master,
        outputs,
    };
    let board = super::layout(&input);
    (input, board)
}

fn on_span(a: Pos2, b: Pos2, point: Pos2) -> bool {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1e-4 {
        return (point - a).length() < 0.5;
    }
    let t = (point - a).dot(ab) / len2;
    if !(0.0..=1.0).contains(&t) {
        return (point - a).length() < 0.5 || (point - b).length() < 0.5;
    }
    (a + ab * t - point).length() < 0.5
}

fn sorted_band(row: &super::PathRow, band: super::Band) -> Vec<usize> {
    let mut indexes: Vec<usize> = row
        .pedals
        .iter()
        .enumerate()
        .filter(|(_, pedal)| pedal.band == band)
        .map(|(index, _)| index)
        .collect();
    indexes.sort_by(|&left, &right| {
        row.pedals[left]
            .rect
            .left()
            .total_cmp(&row.pedals[right].rect.left())
    });
    indexes
}

fn joined(board: &Board, start: Port, end: Port) -> bool {
    board
        .strokes
        .iter()
        .any(|stroke| stroke.start == start && stroke.end == end)
}

fn assert_jacks(board: &Board) {
    for (path, row) in board.rows.iter().enumerate() {
        let mut tiers: Vec<f32> = Vec::new();
        for (index, pedal) in row.pedals.iter().enumerate() {
            let centre = pedal.rect.center().y;
            let (left, right) = board.ports.jacks[path][index];
            assert!((left.y - centre).abs() < 0.5);
            assert!((right.y - centre).abs() < 0.5);
            assert!((left.x - pedal.rect.left()).abs() < 0.5);
            assert!((right.x - pedal.rect.right()).abs() < 0.5);
            assert_eq!(
                board.ports.resolve(Port::Jack(path, index, Side::Left)),
                left
            );
            if tiers.iter().all(|y| (*y - centre).abs() > 0.5) {
                tiers.push(centre);
            }
        }
        let expected = match row.tier {
            Tier::Collapsed => 0,
            Tier::One => 1,
            Tier::Two => 2,
        };
        assert_eq!(tiers.len(), expected);
        if row.tier != Tier::Collapsed {
            let upper = tiers.iter().copied().fold(f32::MAX, f32::min);
            assert!((board.ports.inlets[path].y - upper).abs() < 0.5);
            assert!((board.ports.outlets[path].y - upper).abs() < 0.5);
        }
    }
}

fn assert_edges(input: &Input, board: &Board) {
    for (index, channel) in input.channels.iter().enumerate() {
        let ports = &board.ports.inputs[index];
        assert!(ports
            .iter()
            .all(|port| (port.x - input.input_card.right()).abs() < 0.5));
        let centre = ports.iter().map(|port| port.y).sum::<f32>() / ports.len() as f32;
        assert!((centre - channel.center().y).abs() < 0.5);
    }
    for (index, row) in board.rows.iter().enumerate() {
        let inlet = board.ports.inlets[index];
        let outlet = board.ports.outlets[index];
        assert!((inlet.x - row.rect.left()).abs() < 0.5);
        assert!((outlet.x - row.rect.right()).abs() < 0.5);
        if row.back_in_well() {
            let last = row
                .pedals
                .iter()
                .filter(|pedal| matches!(pedal.band, super::Band::Middle | super::Band::Back))
                .max_by(|left, right| left.rect.left().total_cmp(&right.rect.left()))
                .expect("a folded row has a well");
            assert!((outlet.y - last.rect.center().y).abs() < 0.5);
        } else {
            assert!((inlet.y - outlet.y).abs() < 0.5);
        }
        if row.tier == Tier::Collapsed {
            assert!((inlet.y - row.rect.center().y).abs() < 0.5);
        }
        if let Some(middle_in) = board.ports.middle_in[index] {
            let first = row
                .pedals
                .iter()
                .find(|pedal| pedal.band == super::Band::Middle)
                .unwrap();
            assert!((middle_in.y - first.rect.center().y).abs() < 0.5);
            assert!((middle_in.x - (row.rect.left() + super::WELL_EDGE)).abs() < 0.5);
            let middle_out = board.ports.middle_out[index].unwrap();
            assert!((middle_out.x - (row.rect.right() - super::WELL_EDGE)).abs() < 0.5);
            assert!((middle_out.y - middle_in.y).abs() < 0.5);
        }
    }
    let master_in = &board.ports.master_in;
    assert!(master_in
        .iter()
        .all(|port| (port.x - input.master.left()).abs() < 0.5));
    let centre = master_in.iter().map(|port| port.y).sum::<f32>() / master_in.len() as f32;
    assert!((centre - input.master.center().y).abs() < 0.5);
    let master_out = board.ports.resolve(Port::MasterOut);
    assert!((master_out.x - (input.master.left() + super::MASTER_BUS_INSET)).abs() < 0.5);
    assert!((master_out.y - input.master.bottom()).abs() < 0.5);
    for (index, output) in input.outputs.iter().enumerate() {
        let port = board.ports.resolve(Port::Output(index));
        assert!((port.x - output.left()).abs() < 0.5);
        assert!((port.y - output.center().y).abs() < 0.5);
        let bus = board.ports.resolve(Port::Bus(index));
        assert!((bus.x - master_out.x).abs() < 0.5);
        assert!((bus.y - port.y).abs() < 0.5);
    }
}

fn shares_axis(a: Pos2, b: Pos2) -> bool {
    (a.x - b.x).abs() < 0.05 || (a.y - b.y).abs() < 0.05
}

fn axis_dir(a: Pos2, b: Pos2) -> (i8, i8) {
    let delta = b - a;
    (
        if delta.x.abs() < 0.25 {
            0
        } else {
            delta.x.signum() as i8
        },
        if delta.y.abs() < 0.25 {
            0
        } else {
            delta.y.signum() as i8
        },
    )
}

fn assert_quarter(points: &[Pos2], start: usize, end: usize) {
    assert!(start > 0 && end + 1 < points.len());
    let incoming = points[start] - points[start - 1];
    let outgoing = points[end + 1] - points[end];
    let v1 = incoming.normalized();
    let v2 = outgoing.normalized();
    assert!(
        v1.x.abs().min(v1.y.abs()) < 0.05 && v2.x.abs().min(v2.y.abs()) < 0.05,
        "corner runs are orthogonal: {v1:?} -> {v2:?} at {start}..{end}"
    );
    assert!(
        (v1.dot(v2)).abs() < 0.05,
        "quarter turn: {v1:?} -> {v2:?} at {start}..{end}"
    );
    let corner = if v1.x.abs() < 0.05 {
        pos2(points[start].x, points[end].y)
    } else {
        pos2(points[end].x, points[start].y)
    };
    let radius = (points[start] - corner).length();
    let centre = corner - v1 * radius + v2 * radius;
    for point in &points[start..=end] {
        let sampled = (*point - centre).length();
        assert!(
            (sampled - radius).abs() < 0.5,
            "sample {point:?} is {sampled} from {centre:?}, want {radius}"
        );
    }
}

fn assert_elbow_polyline(points: &[Pos2]) {
    let mut previous: Option<(i8, i8)> = None;
    let mut index = 0;
    let mut arcs = 0;
    let mut horizontal = false;
    let mut vertical = false;
    while index + 1 < points.len() {
        if shares_axis(points[index], points[index + 1]) {
            let dir = axis_dir(points[index], points[index + 1]);
            if let Some(earlier) = previous {
                assert_eq!(earlier, dir, "sharp corner at {:?}", points[index]);
            }
            previous = Some(dir);
            let span = (points[index + 1] - points[index]).length();
            horizontal |= dir.0 != 0 && span > 8.0;
            vertical |= dir.1 != 0 && span > 8.0;
            index += 1;
            continue;
        }
        let arc_start = index;
        while index + 1 < points.len() && !shares_axis(points[index], points[index + 1]) {
            index += 1;
        }
        assert_quarter(points, arc_start, index);
        arcs += 1;
        previous = None;
    }
    assert!(
        (2..=3).contains(&arcs),
        "two quarter-circle corners, plus the clearance stub"
    );
    assert!(horizontal, "horizontal run");
    assert!(vertical, "vertical run");
}

fn assert_elbows(board: &Board) {
    for (index, row) in board.rows.iter().enumerate() {
        let into = board
            .strokes
            .iter()
            .find(|stroke| stroke.end == Port::MiddleIn(index));
        let out_of = board
            .strokes
            .iter()
            .find(|stroke| stroke.start == Port::MiddleOut(index));
        if row.tier == Tier::Two {
            let into = into.expect("elbow ends on middle in");
            let out_of = out_of.expect("elbow starts on middle out");
            assert_elbow_polyline(&board.points(into));
            assert_elbow_polyline(&board.points(out_of));
            let front = sorted_band(row, super::Band::Front);
            let back = sorted_band(row, super::Band::Back);
            for &from in &front {
                for &to in &back {
                    assert!(!joined(
                        board,
                        Port::Jack(index, from, Side::Right),
                        Port::Jack(index, to, Side::Left),
                    ));
                }
            }
        } else {
            assert!(into.is_none());
            assert!(out_of.is_none());
            assert!(board.ports.middle_in[index].is_none());
            assert!(board.ports.middle_out[index].is_none());
        }
    }
}

fn segment_hit(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> Option<Pos2> {
    let den = (b.x - a.x) * (d.y - c.y) - (b.y - a.y) * (d.x - c.x);
    if den.abs() < 1e-4 {
        return None;
    }
    let t = ((c.x - a.x) * (d.y - c.y) - (c.y - a.y) * (d.x - c.x)) / den;
    let u = ((c.x - a.x) * (b.y - a.y) - (c.y - a.y) * (b.x - a.x)) / den;
    if (0.02..0.98).contains(&t) && (0.02..0.98).contains(&u) {
        Some(pos2(a.x + t * (b.x - a.x), a.y + t * (b.y - a.y)))
    } else {
        None
    }
}

fn axis_aligned(a: Pos2, b: Pos2) -> bool {
    let delta = b - a;
    let len = delta.length();
    len < 0.3 || delta.x.abs().min(delta.y.abs()) / len < 0.2
}

fn hop_centre(points: &[Pos2]) -> Option<Pos2> {
    if points.len() < 3 {
        return None;
    }
    let start = points[0];
    let end = *points.last()?;
    let chord = (end - start).length();
    if !(9.0..=11.0).contains(&chord) {
        return None;
    }
    let mid = start + (end - start) * 0.5;
    let mut max_dev = 0.0f32;
    for point in &points[1..points.len() - 1] {
        max_dev = max_dev.max((*point - mid).length());
    }
    (4.0..=6.0).contains(&max_dev).then_some(mid)
}

fn hop_centres(points: &[Pos2]) -> Vec<Pos2> {
    let mut centres = Vec::new();
    let mut index = 0;
    while index + 1 < points.len() {
        if axis_aligned(points[index], points[index + 1]) {
            index += 1;
            continue;
        }
        let start = index;
        while index + 1 < points.len() && !axis_aligned(points[index], points[index + 1]) {
            index += 1;
        }
        if let Some(centre) = hop_centre(&points[start..=index]) {
            centres.push(centre);
        }
        index += 1;
    }
    centres
}

fn assert_crossings(board: &Board, expect_hop: bool) {
    let polys: Vec<Vec<Pos2>> = board
        .strokes
        .iter()
        .map(|stroke| board.points(stroke))
        .collect();
    let centres: Vec<Pos2> = polys
        .iter()
        .flat_map(|points| hop_centres(points))
        .collect();
    if expect_hop {
        assert!(!centres.is_empty());
    }
    for (left, poly) in polys.iter().enumerate() {
        for other in polys.iter().skip(left + 1) {
            for a in poly.windows(2) {
                for b in other.windows(2) {
                    let Some(hit) = segment_hit(a[0], a[1], b[0], b[1]) else {
                        continue;
                    };
                    let hopped = centres
                        .iter()
                        .any(|centre| (*centre - hit).length() <= 5.75);
                    assert!(hopped, "unhopped crossing at {hit:?}");
                }
            }
        }
    }
}

#[test]
fn one_tier_joins_every_adjacent_jack() {
    let (_, board) = one_row(1600.0, false);
    assert_eq!(board.rows[0].tier, Tier::One);
    let row = &board.rows[0];
    let mut order: Vec<usize> = (0..row.pedals.len()).collect();
    order.sort_by(|&left, &right| {
        row.pedals[left]
            .rect
            .left()
            .total_cmp(&row.pedals[right].rect.left())
    });
    for pair in order.windows(2) {
        let start = Port::Jack(0, pair[0], Side::Right);
        let end = Port::Jack(0, pair[1], Side::Left);
        let stroke = board
            .strokes
            .iter()
            .find(|stroke| stroke.start == start && stroke.end == end)
            .expect("adjacent jacks");
        let from = board.ports.resolve(start);
        let to = board.ports.resolve(end);
        for point in &stroke.interior {
            assert!(
                on_span(from, to, *point),
                "interior {point:?} off {from:?} -> {to:?}"
            );
        }
    }
    let front = sorted_band(row, super::Band::Front);
    let middle = sorted_band(row, super::Band::Middle);
    let back = sorted_band(row, super::Band::Back);
    let after_front = board
        .ports
        .resolve(Port::Jack(0, *front.last().unwrap(), Side::Right));
    let before_middle = board.ports.resolve(Port::Jack(0, middle[0], Side::Left));
    let after_add = board
        .ports
        .resolve(Port::Jack(0, *middle.last().unwrap(), Side::Right));
    let before_cab = board.ports.resolve(Port::Jack(0, back[0], Side::Left));
    assert!((after_front - before_middle).length() > 1.0);
    assert!((after_add - before_cab).length() > (after_front - before_middle).length() + 1.0);
}

#[test]
fn the_middle_run_ends_on_middle_out() {
    let (_, board) = one_row(900.0, false);
    assert_reaches_middle_out(&board, 0);
    assert_last_middle_jack_reaches_middle_out(&board, 0);

    let (_, overflow) = fixture(vec![path(
        overflowing_middle(),
        703.0,
        false,
        [true, false],
        vec![],
        false,
    )]);
    assert_eq!(overflow.rows[0].tier, Tier::Two);
    assert_reaches_middle_out(&overflow, 0);
    let edge = overflow.ports.middle_out[0].unwrap();
    let middle = sorted_band(&overflow.rows[0], super::Band::Middle);
    let mut kept = false;
    for pair in middle.windows(2) {
        let from = overflow.ports.jacks[0][pair[0]].1;
        let to = overflow.ports.jacks[0][pair[1]].0;
        let stroke_to_jack = joined(
            &overflow,
            Port::Jack(0, pair[0], Side::Right),
            Port::Jack(0, pair[1], Side::Left),
        );
        if from.x > edge.x + 0.5 && to.x > edge.x + 0.5 {
            kept = true;
            assert!(stroke_to_jack);
        }
    }
    assert!(kept);
    let run = overflow
        .strokes
        .iter()
        .find(|stroke| stroke.end == Port::MiddleOut(0))
        .expect("the run reaches the well socket");
    assert!(overflow.ports.resolve(run.start).x <= edge.x + 0.5);
}

fn assert_last_middle_jack_reaches_middle_out(board: &Board, index: usize) {
    let middle = sorted_band(&board.rows[index], super::Band::Middle);
    let last_middle = *middle.last().expect("middle pedal");
    let start = Port::Jack(index, last_middle, Side::Right);
    let end = Port::MiddleOut(index);
    let from = board.ports.resolve(start);
    let to = board.ports.resolve(end);
    assert!(
        from.x <= to.x + 0.5,
        "last middle jack {from:?} is past the well edge {to:?}"
    );
    let stroke = board
        .strokes
        .iter()
        .find(|stroke| stroke.start == start && stroke.end == end)
        .expect("last middle right jack reaches middle out");
    assert!((from.y - to.y).abs() < 0.5);
    for point in board.points(stroke) {
        assert!(
            on_span(from, to, point),
            "point {point:?} off the run {from:?} -> {to:?}"
        );
    }
    assert!(
        !joined(board, Port::MiddleIn(index), Port::MiddleOut(index)),
        "middle in is not wired to middle out"
    );
}

fn assert_reaches_middle_out(board: &Board, index: usize) {
    let middle_out = board.ports.middle_out[index].expect("middle out");
    let stroke = board
        .strokes
        .iter()
        .find(|stroke| stroke.end == Port::MiddleOut(index))
        .expect("a stroke ends on middle out");
    let anchor = stroke
        .interior
        .last()
        .copied()
        .unwrap_or_else(|| board.ports.resolve(stroke.start));
    assert!((anchor.y - middle_out.y).abs() < 0.5);
    assert!(anchor.x <= middle_out.x + 0.5);
    assert!(board
        .strokes
        .iter()
        .any(|stroke| stroke.start == Port::MiddleOut(index)));
}

fn overflowing_middle() -> Vec<crate::app::chain::ChainStage> {
    use crate::app::chain::ChainStage;
    let mut stages = vec![
        ChainStage::Pitch,
        ChainStage::PreEq,
        ChainStage::Gate,
        ChainStage::Nam(0),
    ];
    for index in 0..8 {
        stages.push(ChainStage::Effect(index));
    }
    stages.push(ChainStage::Cab);
    stages.push(ChainStage::PostEq);
    stages
}

/// Seven upper pedals: four front and three back, so the back folds into the
/// well even with narrow pedals.
fn folding_row(width: f32, scroll: f32) -> (Input, Board) {
    use crate::app::chain::ChainStage;
    let mut only = path(
        vec![
            ChainStage::Double,
            ChainStage::Pitch,
            ChainStage::PreEq,
            ChainStage::Comp,
            ChainStage::Nam(0),
            ChainStage::Effect(0),
            ChainStage::Gate,
            ChainStage::Cab,
            ChainStage::PostEq,
        ],
        width,
        false,
        [true, false],
        vec![],
        false,
    );
    only.gate = StagePlacement::Output;
    only.middle_scroll = scroll;
    fixture(vec![only])
}

#[test]
fn jacks_on_one_tier_share_the_pedal_centre() {
    let (_, wide) = one_row(1600.0, false);
    assert_jacks(&wide);
    assert_eq!(wide.rows[0].tier, Tier::One);
    assert_eq!(wide.rows[0].pedals.len(), long_chain().len() + 1);

    let (_, narrow) = one_row(900.0, false);
    assert_jacks(&narrow);
    assert_eq!(narrow.rows[0].tier, Tier::Two);
    let mut upper = 0;
    let mut lower = 0;
    let split = narrow.rows[0].pedals[0].rect.center().y;
    for pedal in &narrow.rows[0].pedals {
        if (pedal.rect.center().y - split).abs() < 0.5 {
            upper += 1;
        } else {
            lower += 1;
        }
    }
    // Pitch, Pre EQ, Gate, Cab, Post EQ stay up. NAM, two effects
    // and the add control drop together.
    assert_eq!(upper, 5);
    assert_eq!(lower, 4);
}

#[test]
fn a_post_nam_stays_with_the_middle() {
    let stages = post_nam_chain();
    let (_, board) = fixture(vec![path(
        stages,
        800.0,
        false,
        [true, false],
        vec![],
        false,
    )]);
    assert_eq!(board.rows[0].tier, Tier::Two);
    let upper_y = board.rows[0].pedals[0].rect.center().y;
    let mut upper = 0;
    let mut lower = 0;
    for pedal in &board.rows[0].pedals {
        if (pedal.rect.center().y - upper_y).abs() < 0.5 {
            upper += 1;
        } else {
            lower += 1;
        }
    }
    assert_eq!(upper, 4);
    assert_eq!(lower, 4);
}

#[test]
fn a_two_tier_elbow_meets_the_middle_ports() {
    let (_, narrow) = one_row(900.0, false);
    let (_, wide) = one_row(1600.0, false);
    assert_elbows(&narrow);
    assert_elbows(&wide);
}

#[test]
fn ports_sit_on_the_named_card_edges() {
    let (input, board) = rig();
    assert_edges(&input, &board);
    let (input, collapsed) = one_row(1600.0, true);
    assert_edges(&input, &collapsed);
}

#[test]
fn cables_cross_only_at_a_hop() {
    let (_, board) = rig();
    assert_crossings(&board, true);
    let (_, plain) = one_row(1600.0, false);
    assert_crossings(&plain, false);
}

#[test]
fn a_return_has_no_input_cable_and_a_send_ends_on_its_inlet() {
    let (_, board) = rig();
    let return_path = 2;
    let sender = 0;
    assert!(board.strokes.iter().all(|stroke| {
        stroke.end != Port::Inlet(return_path) || !matches!(stroke.start, Port::Input(_, _))
    }));
    let send = board
        .strokes
        .iter()
        .find(|stroke| {
            stroke.start == Port::Outlet(sender) && stroke.end == Port::Inlet(return_path)
        })
        .expect("send");
    let gap_y = if return_path > sender {
        (board.rows[return_path - 1].rect.bottom() + board.rows[return_path].rect.top()) * 0.5
    } else {
        (board.rows[return_path].rect.bottom() + board.rows[return_path + 1].rect.top()) * 0.5
    };
    let column_left = board.rows[sender].rect.left();
    let column_right = board
        .rows
        .iter()
        .map(|row| row.rect.right())
        .fold(column_left, f32::max);
    assert!(send
        .interior
        .iter()
        .any(|point| (point.y - gap_y).abs() < 0.5));
    assert!(send
        .interior
        .iter()
        .any(|point| point.x > column_right + 0.5));
    assert!(send
        .interior
        .iter()
        .any(|point| point.x < column_left - 0.5));
    assert!(board
        .strokes
        .iter()
        .any(|stroke| stroke.start == Port::Input(0, 0) && stroke.end == Port::Inlet(0)));
    assert!(board
        .strokes
        .iter()
        .any(|stroke| matches!(stroke.end, Port::MasterIn(_))));
    assert!(board
        .strokes
        .iter()
        .any(|stroke| matches!(stroke.end, Port::Output(_))));
}

#[test]
fn a_horizontal_hop_in_the_send_gap_leaves_the_nearer_card() {
    // The sender is two lanes out from the path whose vertical crosses the
    // gap.  One lane is inside the end margin, so that crossing is not a hop.
    let (_, board) = fixture(vec![
        path(return_chain(), 900.0, false, [true, false], vec![], true),
        path(long_chain(), 900.0, false, [true, false], vec![], false),
        path(long_chain(), 900.0, false, [false, false], vec![], false),
        path(long_chain(), 900.0, false, [true, false], vec![0], false),
    ]);
    let mut found = false;
    for stroke in &board.strokes {
        let points = board.points(stroke);
        let mut index = 0;
        while index + 1 < points.len() {
            if shares_axis(points[index], points[index + 1]) {
                index += 1;
                continue;
            }
            let start = index;
            while index + 1 < points.len() && !shares_axis(points[index], points[index + 1]) {
                index += 1;
            }
            let arc = &points[start..=index];
            let chord = *arc.last().unwrap() - arc[0];
            if chord.y.abs() < 0.5 && (9.0..=11.0).contains(&chord.x.abs()) {
                let centre = arc[0] + chord * 0.5;
                if let Some((above, below)) = gap_around(&board.rows, centre.y) {
                    found = true;
                    for point in arc {
                        let radius = (*point - centre).length();
                        assert!((radius - 5.0).abs() < 0.75, "radius {radius} at {point:?}");
                    }
                    let d_above = centre.y - above;
                    let d_below = below - centre.y;
                    if d_above <= d_below + 0.25 {
                        for point in arc {
                            assert!(
                                (point.y - above).abs() + 0.05 >= d_above,
                                "arc {point:?} climbs toward the card above {centre:?}"
                            );
                        }
                    }
                    if d_below + 0.25 < d_above {
                        for point in arc {
                            assert!(
                                (point.y - below).abs() + 0.05 >= d_below,
                                "arc {point:?} climbs toward the card below {centre:?}"
                            );
                        }
                    }
                }
            }
            index += 1;
        }
    }
    assert!(found, "horizontal hop in the send gap");
}

fn gap_around(rows: &[super::PathRow], y: f32) -> Option<(f32, f32)> {
    for pair in rows.windows(2) {
        let above = pair[0].rect.bottom();
        let below = pair[1].rect.top();
        if y > above + 0.5 && y < below - 0.5 {
            return Some((above, below));
        }
    }
    None
}

#[test]
fn one_tier_two_tiers_and_a_collapsed_header() {
    let (_, wide) = one_row(1600.0, false);
    assert_eq!(wide.rows[0].tier, Tier::One);
    assert!(!wide.rows[0].pedals.is_empty());

    let (_, narrow) = one_row(900.0, false);
    assert_eq!(narrow.rows[0].tier, Tier::Two);

    let (_, collapsed) = one_row(1600.0, true);
    assert_eq!(collapsed.rows[0].tier, Tier::Collapsed);
    assert!(collapsed.rows[0].pedals.is_empty());
    assert!(collapsed.ports.jacks[0].is_empty());
    assert!((collapsed.ports.inlets[0].y - collapsed.rows[0].rect.center().y).abs() < 0.5);
    assert!(collapsed.rows[0].rect.height() < wide.rows[0].rect.height());
    assert!(narrow.rows[0].rect.height() > wide.rows[0].rect.height());
}

#[test]
fn a_horizontal_hop_inside_a_row_bulges_out() {
    let (_, board) = rig();
    let mut found = false;
    for stroke in &board.strokes {
        let points = board.points(stroke);
        let mut index = 0;
        while index + 1 < points.len() {
            if shares_axis(points[index], points[index + 1]) {
                index += 1;
                continue;
            }
            let start = index;
            while index + 1 < points.len() && !shares_axis(points[index], points[index + 1]) {
                index += 1;
            }
            let arc = &points[start..=index];
            let chord = *arc.last().unwrap() - arc[0];
            if chord.y.abs() >= 0.5 || !(9.0..=11.0).contains(&chord.x.abs()) {
                index += 1;
                continue;
            }
            let centre = arc[0] + chord * 0.5;
            let Some(row) = board
                .rows
                .iter()
                .find(|row| centre.y > row.rect.top() && centre.y < row.rect.bottom())
            else {
                index += 1;
                continue;
            };
            found = true;
            let top = row.rect.top();
            let bottom = row.rect.bottom();
            let nearer_top = centre.y - top <= bottom - centre.y;
            let centre_dist = if nearer_top {
                centre.y - top
            } else {
                bottom - centre.y
            };
            let mut bulged = false;
            for point in arc {
                let outside = if nearer_top {
                    point.y <= top + 0.05
                } else {
                    point.y >= bottom - 0.05
                };
                let dist = if nearer_top {
                    point.y - top
                } else {
                    bottom - point.y
                };
                assert!(
                    outside || dist <= centre_dist + 0.05,
                    "hop {point:?} bulges into the row from {centre:?}"
                );
                if outside || dist < centre_dist - 0.5 {
                    bulged = true;
                }
            }
            assert!(bulged, "hop at {centre:?} stays on the wire");
            index += 1;
        }
    }
    assert!(found, "horizontal hop inside a path row");
}

fn lane_x_of(points: &[Pos2], mid_y: f32) -> f32 {
    points
        .iter()
        .min_by(|left, right| (left.y - mid_y).abs().total_cmp(&(right.y - mid_y).abs()))
        .expect("cable")
        .x
}

#[test]
fn a_short_vertical_run_takes_the_next_lane() {
    // The second path's input run is shorter than 16 pt and, on the lane it
    // starts in, crosses the first path's horizontal.  That run has to move
    // out instead of growing a hop.
    let column_left = 280.0;
    let input_card = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(184.0, 400.0));
    let channels = vec![
        Rect::from_min_size(pos2(12.0, 56.0), Vec2::new(160.0, 28.0)),
        Rect::from_min_size(pos2(12.0, 60.0), Vec2::new(160.0, 28.0)),
    ];
    let width = 400.0;
    let column_right = column_left + width;
    let master = Rect::from_min_size(pos2(column_right + 96.0, 340.0), Vec2::new(256.0, 120.0));
    let board = super::layout(&Input {
        input_card,
        channels,
        origin: pos2(column_left, 0.0),
        paths: vec![
            path(return_chain(), width, true, [false, true], vec![], false),
            path(return_chain(), width, true, [true, false], vec![], false),
        ],
        master,
        outputs: vec![],
    });
    let vertical = board
        .strokes
        .iter()
        .find(|stroke| stroke.start == Port::Input(0, 1) && stroke.end == Port::Inlet(1))
        .expect("short input run");
    let horizontal = board
        .strokes
        .iter()
        .find(|stroke| stroke.start == Port::Input(1, 0) && stroke.end == Port::Inlet(0))
        .expect("crossing horizontal");
    let vertical_points = board.points(vertical);
    let horizontal_points = board.points(horizontal);
    let run = (board.ports.resolve(vertical.start).y - board.ports.resolve(vertical.end).y).abs();
    assert!(run > 1.0 && run < 16.0, "vertical run is {run}");
    let mid_y = (board.ports.resolve(vertical.start).y + board.ports.resolve(vertical.end).y) * 0.5;
    let vertical_x = lane_x_of(&vertical_points, mid_y);
    let horizontal_y = board.ports.resolve(horizontal.start).y;
    let horizontal_mid = (horizontal_y + board.ports.resolve(horizontal.end).y) * 0.5;
    let horizontal_x = lane_x_of(&horizontal_points, horizontal_mid);
    assert!(
        (vertical_x - column_left).abs() > (horizontal_x - column_left).abs() + 0.5,
        "vertical lane {vertical_x} is not further out than {horizontal_x}"
    );
    let centres = hop_centres(&vertical_points);
    assert!(
        centres.iter().all(|centre| {
            (centre.y - horizontal_y).abs() > 1.0 || (centre.x - vertical_x).abs() > 8.0
        }),
        "short run is hopped at {centres:?}"
    );
    for left in vertical_points.windows(2) {
        for right in horizontal_points.windows(2) {
            assert!(
                segment_hit(left[0], left[1], right[0], right[1]).is_none(),
                "short run still crosses at {:?}",
                segment_hit(left[0], left[1], right[0], right[1])
            );
        }
    }
}

#[test]
fn double_stays_on_the_upper_tier_ahead_of_pitch() {
    use crate::app::chain::ChainStage;
    let groups = super::split_stages(
        &[
            ChainStage::Double,
            ChainStage::Pitch,
            ChainStage::PreEq,
            ChainStage::Nam(0),
            ChainStage::Cab,
        ],
        StagePlacement::Output,
        StagePlacement::Input,
    );
    assert_eq!(
        groups.front,
        vec![ChainStage::Double, ChainStage::Pitch, ChainStage::PreEq]
    );
    assert_eq!(groups.middle, vec![ChainStage::Nam(0)]);
    assert_eq!(groups.back, vec![ChainStage::Cab]);
}

#[test]
fn the_compressor_pedal_sits_on_the_tier_its_placement_names() {
    use crate::app::chain::ChainStage;
    let input = super::split_stages(
        &[
            ChainStage::Double,
            ChainStage::Pitch,
            ChainStage::Comp,
            ChainStage::PreEq,
            ChainStage::Nam(0),
            ChainStage::Cab,
            ChainStage::Gate,
        ],
        StagePlacement::Output,
        StagePlacement::Input,
    );
    assert_eq!(
        input.front,
        vec![
            ChainStage::Double,
            ChainStage::Pitch,
            ChainStage::Comp,
            ChainStage::PreEq
        ]
    );
    assert_eq!(input.middle, vec![ChainStage::Nam(0)]);
    assert_eq!(input.back, vec![ChainStage::Cab, ChainStage::Gate]);

    let after = super::split_stages(
        &[
            ChainStage::Double,
            ChainStage::Pitch,
            ChainStage::PreEq,
            ChainStage::Nam(0),
            ChainStage::Effect(0),
            ChainStage::Comp,
            ChainStage::Cab,
            ChainStage::Gate,
        ],
        StagePlacement::Output,
        StagePlacement::AfterEffects,
    );
    assert_eq!(
        after.front,
        vec![ChainStage::Double, ChainStage::Pitch, ChainStage::PreEq]
    );
    assert_eq!(
        after.middle,
        vec![ChainStage::Nam(0), ChainStage::Effect(0), ChainStage::Comp]
    );
    assert_eq!(after.back, vec![ChainStage::Cab, ChainStage::Gate]);

    let output = super::split_stages(
        &[
            ChainStage::Double,
            ChainStage::Pitch,
            ChainStage::PreEq,
            ChainStage::Nam(0),
            ChainStage::Cab,
            ChainStage::Comp,
            ChainStage::Gate,
        ],
        StagePlacement::Output,
        StagePlacement::Output,
    );
    assert_eq!(
        output.back,
        vec![ChainStage::Cab, ChainStage::Comp, ChainStage::Gate],
        "the compressor stays ahead of the gate"
    );
}

#[test]
fn a_hidden_neighbour_does_not_move_a_pedal_tier() {
    use crate::app::chain::ChainStage;
    // *Hide disabled* leaves the pre EQ and the cab out of the list.
    let stages = [
        ChainStage::Pitch,
        ChainStage::Gate,
        ChainStage::Nam(0),
        ChainStage::Comp,
    ];
    let after = super::split_stages(
        &stages,
        StagePlacement::BeforeEffects,
        StagePlacement::AfterEffects,
    );
    assert_eq!(after.front, vec![ChainStage::Pitch, ChainStage::Gate]);
    assert_eq!(after.middle, vec![ChainStage::Nam(0), ChainStage::Comp]);

    let output = super::split_stages(
        &stages,
        StagePlacement::BeforeEffects,
        StagePlacement::Output,
    );
    assert_eq!(output.back, vec![ChainStage::Comp]);
}

fn one_row(width: f32, collapsed: bool) -> (Input, Board) {
    fixture(vec![path(
        long_chain(),
        width,
        collapsed,
        [true, true],
        vec![],
        false,
    )])
}

fn rig() -> (Input, Board) {
    fixture(vec![
        path(long_chain(), 900.0, false, [true, false], vec![2], false),
        path(long_chain(), 900.0, false, [true, true], vec![], false),
        path(return_chain(), 900.0, false, [true, true], vec![], true),
    ])
}

fn kinds_of(row: &super::PathRow, band: Band) -> Vec<PedalKind> {
    sorted_band(row, band)
        .into_iter()
        .map(|index| row.pedals[index].kind)
        .collect()
}

fn expected_kinds(
    stages: &[crate::app::chain::ChainStage],
) -> (Vec<PedalKind>, Vec<PedalKind>, Vec<PedalKind>) {
    let split = super::split_stages(stages, StagePlacement::BeforeEffects, StagePlacement::Input);
    let wrap = |stages: &[crate::app::chain::ChainStage]| -> Vec<PedalKind> {
        stages.iter().copied().map(PedalKind::Stage).collect()
    };
    let mut middle = wrap(&split.middle);
    middle.push(PedalKind::AddEffect);
    (wrap(&split.front), middle, wrap(&split.back))
}

fn scrolled_row(
    stages: Vec<crate::app::chain::ChainStage>,
    width: f32,
    scroll: f32,
) -> (Input, Board) {
    let mut only = path(stages, width, false, [true, false], vec![], false);
    only.middle_scroll = scroll;
    fixture(vec![only])
}

#[test]
fn pedals_carry_their_stage_and_band() {
    let stages = long_chain();
    let (front, middle, back) = expected_kinds(&stages);
    for width in [1600.0, 900.0] {
        let (_, board) = one_row(width, false);
        let row = &board.rows[0];
        assert_eq!(kinds_of(row, Band::Front), front);
        assert_eq!(kinds_of(row, Band::Middle), middle);
        assert_eq!(kinds_of(row, Band::Back), back);
        assert_eq!(
            row.pedals
                .iter()
                .filter(|pedal| pedal.kind == PedalKind::AddEffect)
                .count(),
            1
        );
        assert_eq!(
            kinds_of(row, Band::Middle).last(),
            Some(&PedalKind::AddEffect),
            "the add control ends the middle band"
        );
    }

    let (_, collapsed) = one_row(1600.0, true);
    assert!(collapsed.rows[0].pedals.is_empty());
    assert!(collapsed.rows[0]
        .pedals
        .iter()
        .all(|pedal| pedal.kind != PedalKind::AddEffect));
}

#[test]
fn the_header_band_and_the_lower_well_sit_on_the_row() {
    let (_, narrow) = one_row(900.0, false);
    let row = &narrow.rows[0];
    assert_eq!(row.tier, Tier::Two);

    let header = row.header();
    assert!((header.left() - row.rect.left()).abs() < 0.5);
    assert!((header.right() - row.rect.right()).abs() < 0.5);
    assert!((header.top() - row.rect.top()).abs() < 0.5);
    assert!((header.height() - super::HEADER).abs() < 0.5);

    let well = row.middle_well().expect("two tiers have a well");
    assert!((well.left() - row.rect.left()).abs() < 0.5);
    assert!((well.right() - row.rect.right()).abs() < 0.5);
    assert!((well.height() - super::PEDAL_H).abs() < 0.5);
    let first = &row.pedals[sorted_band(row, Band::Middle)[0]];
    assert!((well.top() - first.rect.top()).abs() < 0.5);
    assert!((well.center().y - first.rect.center().y).abs() < 0.5);
    assert!((well.center().y - narrow.ports.middle_in[0].unwrap().y).abs() < 0.5);

    let (_, wide) = one_row(1600.0, false);
    assert!(wide.rows[0].middle_well().is_none());
    let (_, collapsed) = one_row(1600.0, true);
    assert!(collapsed.rows[0].middle_well().is_none());
    assert!((collapsed.rows[0].header().height() - super::HEADER).abs() < 0.5);
}

#[test]
fn the_lower_well_scrolls_its_jacks_not_its_ports() {
    let scroll = 60.0;
    let (_, still) = scrolled_row(overflowing_middle(), 703.0, 0.0);
    let (_, moved) = scrolled_row(overflowing_middle(), 703.0, scroll);
    assert_eq!(still.rows[0].tier, Tier::Two);
    assert_eq!(moved.rows[0].tier, Tier::Two);
    assert!(still.rows[0].middle_scroll_max() >= scroll);

    for (index, (before, after)) in still.rows[0]
        .pedals
        .iter()
        .zip(&moved.rows[0].pedals)
        .enumerate()
    {
        let (before_left, before_right) = still.ports.jacks[0][index];
        let (after_left, after_right) = moved.ports.jacks[0][index];
        if before.band == Band::Middle {
            assert!((after.rect.left() - (before.rect.left() - scroll)).abs() < 0.01);
            assert!((after_left.x - (before_left.x - scroll)).abs() < 0.5);
            assert!((after_right.x - (before_right.x - scroll)).abs() < 0.5);
            assert!((after_left.y - before_left.y).abs() < 0.01);
        } else {
            assert_eq!(before.rect, after.rect);
            assert_eq!(before_left, after_left);
            assert_eq!(before_right, after_right);
        }
    }

    // At rest the ports are the end jacks; once scrolled there is no jack
    // at the edge, so the elbows meet the well's walls.
    let (still_in, moved_in) = (still.ports.middle_in[0], moved.ports.middle_in[0]);
    let (still_out, moved_out) = (still.ports.middle_out[0], moved.ports.middle_out[0]);
    assert_eq!(still_in, moved_in);
    assert_eq!(still_out, moved_out);
    assert!((still_in.unwrap().y - moved_in.unwrap().y).abs() < 0.01);
    assert!((still_out.unwrap().y - moved_out.unwrap().y).abs() < 0.01);
    assert_eq!(still.ports.inlets[0], moved.ports.inlets[0]);
    assert_eq!(still.ports.outlets[0], moved.ports.outlets[0]);

    let first = moved.ports.jacks[0][sorted_band(&moved.rows[0], Band::Middle)[0]].0;
    assert!(first.x < moved_in.unwrap().x);

    for board in [&still, &moved] {
        let into = board
            .strokes
            .iter()
            .find(|stroke| stroke.end == Port::MiddleIn(0))
            .expect("elbow ends on middle in");
        assert_elbow_polyline(&board.points(into));
        let out_of = board
            .strokes
            .iter()
            .find(|stroke| stroke.start == Port::MiddleOut(0))
            .expect("elbow starts on middle out");
        assert_elbow_polyline(&board.points(out_of));
    }
}

#[test]
fn the_lower_scroll_clamps_to_the_band() {
    let (_, zero) = scrolled_row(overflowing_middle(), 703.0, 0.0);
    let max = zero.rows[0].middle_scroll_max();
    assert!(max > 0.0);

    let (_, at_max) = scrolled_row(overflowing_middle(), 703.0, max);
    let (_, past) = scrolled_row(overflowing_middle(), 703.0, max + 500.0);
    for (left, right) in at_max.rows[0].pedals.iter().zip(&past.rows[0].pedals) {
        assert!((left.rect.left() - right.rect.left()).abs() < 0.01);
    }
    assert_eq!(at_max.ports.jacks, past.ports.jacks);

    let (_, under) = scrolled_row(overflowing_middle(), 703.0, -80.0);
    for (left, right) in zero.rows[0].pedals.iter().zip(&under.rows[0].pedals) {
        assert_eq!(left.rect, right.rect);
    }

    let add = at_max.rows[0]
        .pedals
        .iter()
        .find(|pedal| pedal.kind == PedalKind::AddEffect)
        .expect("add control");
    let edge = at_max.rows[0].rect.right() - super::NARROW.lead;
    assert!((add.rect.right() - edge).abs() < 0.5);
}

#[test]
fn a_middle_band_that_fits_does_not_scroll() {
    let (_, wide) = one_row(1600.0, false);
    assert_eq!(wide.rows[0].middle_scroll_max(), 0.0);

    // Two tiers because the whole row overflows, but the middle alone fits.
    let (_, narrow) = one_row(900.0, false);
    assert_eq!(narrow.rows[0].tier, Tier::Two);
    assert_eq!(narrow.rows[0].middle_scroll_max(), 0.0);

    let (_, collapsed) = one_row(1600.0, true);
    assert_eq!(collapsed.rows[0].middle_scroll_max(), 0.0);
}

#[test]
fn a_one_tier_row_ignores_the_middle_scroll() {
    let (_, still) = one_row(1600.0, false);
    let (_, moved) = scrolled_row(long_chain(), 1600.0, 120.0);
    assert_eq!(moved.rows[0].tier, Tier::One);
    assert_eq!(moved.rows[0].middle_scroll_max(), 0.0);
    for (before, after) in still.rows[0].pedals.iter().zip(&moved.rows[0].pedals) {
        assert_eq!(before.rect, after.rect);
    }
    assert_eq!(still.ports.jacks, moved.ports.jacks);
}

#[test]
fn a_narrow_row_folds_the_back_into_the_well() {
    let (input, board) = folding_row(424.0, 0.0);
    let row = &board.rows[0];
    assert_eq!(row.tier, Tier::Two);
    assert!(row.back_in_well(), "424 pt cannot hold both ends on top");
    let well = row.middle_well().expect("a folded row keeps the well");
    for pedal in &row.pedals {
        if pedal.band == Band::Front {
            assert!(pedal.rect.bottom() <= well.top() + 0.5);
        } else {
            assert!(pedal.rect.top() >= well.top() - 0.5);
        }
    }
    let first = &row.pedals[sorted_band(row, Band::Front)[0]];
    assert!((board.ports.inlets[0].y - first.rect.center().y).abs() < 0.5);
    let back = sorted_band(row, Band::Back);
    let last = &row.pedals[*back.last().expect("a back group")];
    assert!((board.ports.outlets[0].y - last.rect.center().y).abs() < 0.5);
    assert!(board.ports.inlets[0].y < board.ports.outlets[0].y);

    for pair in back.windows(2) {
        assert!(joined(
            &board,
            Port::Jack(0, pair[0], Side::Right),
            Port::Jack(0, pair[1], Side::Left),
        ));
    }
    assert_edges(&input, &board);
}

#[test]
fn the_last_pedals_lead_is_clipped_to_the_well() {
    let (_, board) = folding_row(424.0, 0.0);
    let row = &board.rows[0];
    assert_eq!(row.tier, Tier::Two);
    let well = row.middle_well().expect("a lower well");
    let whole = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(2000.0, 2000.0));
    let out_of = board
        .strokes
        .iter()
        .find(|stroke| stroke.end == Port::Outlet(0))
        .expect("the row outlet lead");
    assert_eq!(
        super::super::middle_stroke_clip(&board, out_of, whole),
        well
    );
    // The well's own inlet lead stays inside it.
    let into_well = board
        .strokes
        .iter()
        .find(|stroke| stroke.start == Port::MiddleIn(0))
        .expect("the well inlet lead");
    assert_eq!(
        super::super::middle_stroke_clip(&board, into_well, whole),
        well
    );
    // The front-to-well elbow still reaches out of the well.
    let into = board
        .strokes
        .iter()
        .find(|stroke| stroke.end == Port::MiddleIn(0))
        .expect("the inlet elbow");
    assert_eq!(super::super::middle_stroke_clip(&board, into, whole), whole);
}

#[test]
fn an_empty_front_lead_crosses_out_of_the_well() {
    use crate::app::chain::ChainStage;
    let mut row = path(
        vec![
            ChainStage::Nam(0),
            ChainStage::Effect(0),
            ChainStage::Cab,
            ChainStage::Gate,
            ChainStage::PostEq,
        ],
        320.0,
        false,
        [true, false],
        vec![],
        false,
    );
    // The fixture's gate is the post one; the helper defaults to the pre one.
    row.gate = StagePlacement::Output;
    let (_, board) = fixture(vec![row]);
    let row = &board.rows[0];
    assert_eq!(row.tier, Tier::Two);
    let well = row.middle_well().expect("a lower well");
    let whole = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(2000.0, 2000.0));
    let inlet = board
        .strokes
        .iter()
        .find(|stroke| stroke.start == Port::Inlet(0) && stroke.end == Port::MiddleIn(0))
        .expect("the inlet reaches the well socket");
    assert_eq!(
        super::super::middle_stroke_clip(&board, inlet, whole),
        whole
    );
    let inside = board
        .strokes
        .iter()
        .find(|stroke| stroke.start == Port::MiddleIn(0))
        .expect("the well's own inlet lead");
    assert_eq!(
        super::super::middle_stroke_clip(&board, inside, whole),
        well
    );
}

#[test]
fn an_empty_front_and_back_reach_the_well_sockets() {
    use crate::app::chain::ChainStage;
    let (_, board) = fixture(vec![path(
        vec![
            ChainStage::Nam(0),
            ChainStage::Effect(0),
            ChainStage::Effect(1),
            ChainStage::Effect(2),
            ChainStage::Effect(3),
            ChainStage::Effect(4),
        ],
        320.0,
        false,
        [true, false],
        vec![],
        false,
    )]);
    let row = &board.rows[0];
    assert_eq!(row.tier, Tier::Two);
    assert!(sorted_band(row, Band::Front).is_empty());
    assert!(sorted_band(row, Band::Back).is_empty());
    let middle_in = board.ports.middle_in[0].expect("the well's inlet socket");
    let middle_out = board.ports.middle_out[0].expect("the well's outlet socket");
    let inlet = board
        .strokes
        .iter()
        .find(|stroke| stroke.start == Port::Inlet(0) && stroke.end == Port::MiddleIn(0))
        .expect("the inlet ends on the well socket");
    assert!((board.points(inlet).last().copied().unwrap() - middle_in).length() < 0.5);
    let outlet = board
        .strokes
        .iter()
        .find(|stroke| stroke.start == Port::MiddleOut(0) && stroke.end == Port::Outlet(0))
        .expect("the well socket reaches the outlet");
    assert!((board.ports.resolve(outlet.start) - middle_out).length() < 0.5);
    assert!(
        (board.points(outlet).last().copied().unwrap() - board.ports.outlets[0]).length() < 0.5
    );
    let whole = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(2000.0, 2000.0));
    assert_eq!(
        super::super::middle_stroke_clip(&board, inlet, whole),
        whole
    );
    assert_eq!(
        super::super::middle_stroke_clip(&board, outlet, whole),
        whole
    );
}

#[test]
fn a_front_only_row_stays_connected_to_its_outlet() {
    use crate::app::chain::ChainStage;
    fn assert_clear(board: &Board, row: &super::PathRow, stroke: &super::Stroke) {
        for pair in board.points(stroke).windows(2) {
            for step in 0..=32 {
                let t = step as f32 / 32.0;
                let point = pair[0] + (pair[1] - pair[0]) * t;
                for pedal in &row.pedals {
                    assert!(
                        !pedal.rect.shrink(0.5).contains(point),
                        "the outlet crosses {:?} at {point:?}",
                        pedal.kind
                    );
                }
            }
        }
    }
    let (_, board) = fixture(vec![path(
        vec![
            ChainStage::Double,
            ChainStage::Pitch,
            ChainStage::PreEq,
            ChainStage::Comp,
            ChainStage::Gate,
        ],
        424.0,
        false,
        [true, false],
        vec![],
        false,
    )]);
    let row = &board.rows[0];
    assert_eq!(row.tier, Tier::Two);
    assert!(sorted_band(row, Band::Back).is_empty());
    let middle = sorted_band(row, Band::Middle);
    let last = *middle.last().expect("the well's last pedal");
    let jack = Port::Jack(0, last, Side::Right);
    let to_socket = board
        .strokes
        .iter()
        .find(|stroke| stroke.start == jack && stroke.end == Port::MiddleOut(0))
        .expect("the last well pedal reaches the out socket");
    assert_clear(&board, row, to_socket);
    let outlet = board
        .strokes
        .iter()
        .find(|stroke| stroke.start == Port::MiddleOut(0) && stroke.end == Port::Outlet(0))
        .expect("the out socket reaches the outlet");
    assert_clear(&board, row, outlet);
}

#[test]
fn the_last_pedals_lead_clips_at_any_scroll() {
    let (_, zero) = folding_row(424.0, 0.0);
    let max = zero.rows[0].middle_scroll_max();
    assert!(max > 0.0);
    let (_, board) = folding_row(424.0, max);
    let row = &board.rows[0];
    let well = row.middle_well().expect("a lower well");
    let whole = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(2000.0, 2000.0));
    let out_of = board
        .strokes
        .iter()
        .find(|stroke| stroke.end == Port::Outlet(0))
        .expect("the row outlet lead");
    assert_eq!(
        super::super::middle_stroke_clip(&board, out_of, whole),
        well
    );
}

#[test]
fn a_one_tier_rows_leads_keep_the_default_clip() {
    use crate::app::chain::ChainStage;
    let (_, board) = fixture(vec![path(
        vec![ChainStage::PreEq, ChainStage::Cab, ChainStage::PostEq],
        900.0,
        false,
        [true, false],
        vec![],
        false,
    )]);
    let row = &board.rows[0];
    assert_eq!(row.tier, Tier::One);
    let whole = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(2000.0, 2000.0));
    let inlet = board
        .strokes
        .iter()
        .find(|stroke| stroke.start == Port::Inlet(0))
        .expect("the row inlet lead");
    let out_of = board
        .strokes
        .iter()
        .find(|stroke| stroke.end == Port::Outlet(0))
        .expect("the row outlet lead");
    assert_eq!(
        super::super::middle_stroke_clip(&board, inlet, whole),
        whole
    );
    assert_eq!(
        super::super::middle_stroke_clip(&board, out_of, whole),
        whole
    );
}

#[test]
fn board_metrics_are_regular_then_narrow_then_fitted() {
    use super::{PedalMetrics, NARROW, REGULAR};
    assert_eq!(PedalMetrics::for_width(640.0), REGULAR);
    assert_eq!(PedalMetrics::for_width(580.0), REGULAR);
    assert_eq!(PedalMetrics::for_width(579.0), NARROW);
    assert_eq!(PedalMetrics::for_width(427.0), NARROW);
    assert_eq!(PedalMetrics::for_width(414.0), NARROW);
    let tight = PedalMetrics::for_width(320.0);
    assert!(tight.width < NARROW.width);
    assert!(tight.lead > 0.0 && tight.wire > 0.0);
}

#[test]
fn narrow_and_tight_boards_keep_upper_pedals_inside_the_row() {
    use crate::app::chain::ChainStage;

    let five_front = vec![
        ChainStage::Double,
        ChainStage::Pitch,
        ChainStage::PreEq,
        ChainStage::Comp,
        ChainStage::Gate,
        ChainStage::Nam(0),
        ChainStage::Effect(0),
        ChainStage::Cab,
        ChainStage::PostEq,
    ];
    for width in [640.0, 580.0, 427.0, 400.0, 320.0] {
        let (_, board) = fixture(vec![path(
            five_front.clone(),
            width,
            false,
            [true, false],
            vec![],
            false,
        )]);
        let row = &board.rows[0];
        let well = row.middle_well();
        for pedal in &row.pedals {
            let in_well = well.is_some()
                && (pedal.band == Band::Middle || (row.back_in_well() && pedal.band == Band::Back));
            if !in_well {
                assert!(
                    pedal.rect.left() >= row.rect.left() - 0.5
                        && pedal.rect.right() <= row.rect.right() + 0.5,
                    "width {width}: {:?} outside row: {:?} in {:?}",
                    pedal.kind,
                    pedal.rect,
                    row.rect
                );
                assert!(
                    pedal.rect.top() >= row.rect.top() - 0.5
                        && pedal.rect.bottom() <= row.rect.bottom() + 0.5,
                    "width {width}: {:?} outside row vertically",
                    pedal.kind
                );
            }
        }
        let front = sorted_band(row, Band::Front);
        assert_eq!(front.len(), 5, "width {width}: the five front pedals stay");
        for index in front {
            let rect = row.pedals[index].rect;
            assert!(
                rect.left() >= row.rect.left() - 0.5 && rect.right() <= row.rect.right() + 0.5,
                "width {width}: front pedal at {rect:?} in {:?}",
                row.rect
            );
        }
    }
}

#[test]
fn narrow_pedals_prevent_a_horizontal_scroll_at_the_minimum_width() {
    use crate::app::chain::ChainStage;
    let stages = vec![
        ChainStage::Double,
        ChainStage::Pitch,
        ChainStage::Comp,
        ChainStage::PreEq,
        ChainStage::Nam(0),
        ChainStage::Effect(0),
        ChainStage::Gate,
        ChainStage::Cab,
        ChainStage::PostEq,
    ];
    let mut only = path(stages, 640.0, false, [true, false], vec![], false);
    only.gate = StagePlacement::Output;
    let (_, board) = fixture(vec![only]);
    let row = &board.rows[0];
    assert_eq!(row.tier, Tier::Two);
    assert!(!row.back_in_well(), "narrow pedals keep the back on top");
    assert_eq!(row.middle_scroll_max(), 0.0);
    assert!(row
        .pedals
        .iter()
        .all(|pedal| (pedal.rect.width() - super::NARROW.width).abs() < 0.5));
}

#[test]
fn a_short_row_keeps_regular_pedals_in_a_medium_column() {
    use crate::app::chain::ChainStage;
    let simple = path(
        vec![ChainStage::PreEq, ChainStage::Nam(0), ChainStage::Cab],
        500.0,
        false,
        [true, false],
        vec![],
        false,
    );
    let (_, board) = fixture(vec![simple]);
    let row = &board.rows[0];
    assert!(row
        .pedals
        .iter()
        .all(|pedal| (pedal.rect.width() - super::REGULAR.width).abs() < 0.5));
}

#[test]
fn each_path_row_chooses_its_own_pedal_metrics() {
    use crate::app::chain::ChainStage;
    let simple = path(
        vec![
            ChainStage::Double,
            ChainStage::Pitch,
            ChainStage::Nam(0),
            ChainStage::Cab,
        ],
        640.0,
        false,
        [true, false],
        vec![],
        false,
    );
    let complex_stages = vec![
        ChainStage::Double,
        ChainStage::Pitch,
        ChainStage::Comp,
        ChainStage::PreEq,
        ChainStage::Nam(0),
        ChainStage::Effect(0),
        ChainStage::Gate,
        ChainStage::Cab,
        ChainStage::PostEq,
    ];
    let mut complex = path(complex_stages, 640.0, false, [true, false], vec![], false);
    complex.gate = StagePlacement::Output;
    let (_, board) = fixture(vec![simple, complex]);
    let simple_row = &board.rows[0];
    let complex_row = &board.rows[1];
    assert!(simple_row
        .pedals
        .iter()
        .all(|pedal| (pedal.rect.width() - super::REGULAR.width).abs() < 0.5));
    assert!(complex_row
        .pedals
        .iter()
        .all(|pedal| (pedal.rect.width() - super::NARROW.width).abs() < 0.5));
    assert_eq!(complex_row.middle_scroll_max(), 0.0);
}

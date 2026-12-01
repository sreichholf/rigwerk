use egui::{pos2, Pos2, Rect, Vec2};

use super::{Board, Input, PathInput, Port, Side, Tier};

fn near(a: Pos2, b: Pos2) -> bool {
    (a - b).length() < 0.5
}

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
        width,
        collapsed,
        feeds,
        sends,
        is_return,
        muted: false,
        level: 0.0,
        colour: 0,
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

fn assert_ends(board: &Board) {
    for stroke in &board.strokes {
        let points = board.points(stroke);
        assert!(points.len() >= 2);
        assert!(
            near(points[0], board.ports.resolve(stroke.start)),
            "start {points:?} vs {:?}",
            board.ports.resolve(stroke.start)
        );
        assert!(
            near(*points.last().unwrap(), board.ports.resolve(stroke.end)),
            "end {points:?} vs {:?}",
            board.ports.resolve(stroke.end)
        );
    }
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
        let port = board.ports.resolve(Port::Input(index));
        assert!((port.x - input.input_card.right()).abs() < 0.5);
        assert!((port.y - channel.center().y).abs() < 0.5);
    }
    for (index, row) in board.rows.iter().enumerate() {
        let inlet = board.ports.inlets[index];
        let outlet = board.ports.outlets[index];
        assert!((inlet.x - row.rect.left()).abs() < 0.5);
        assert!((outlet.x - row.rect.right()).abs() < 0.5);
        assert!((inlet.y - outlet.y).abs() < 0.5);
        if row.tier == Tier::Collapsed {
            assert!((inlet.y - row.rect.center().y).abs() < 0.5);
        }
        if let Some(middle_in) = board.ports.middle_in[index] {
            let first = row
                .pedals
                .iter()
                .find(|pedal| pedal.band == super::Band::Middle)
                .unwrap();
            assert!((middle_in.x - first.rect.left()).abs() < 0.5);
            assert!((middle_in.y - first.rect.center().y).abs() < 0.5);
            let inset = first.rect.left() - row.rect.left();
            let middle_out = board.ports.middle_out[index].unwrap();
            assert!((middle_out.x - (row.rect.right() - inset)).abs() < 0.5);
            assert!((middle_out.y - middle_in.y).abs() < 0.5);
        }
    }
    let master_in = board.ports.resolve(Port::MasterIn);
    assert!((master_in.x - input.master.left()).abs() < 0.5);
    assert!((master_in.y - input.master.center().y).abs() < 0.5);
    let master_out = board.ports.resolve(Port::MasterOut);
    assert!((master_out.x - input.master.center().x).abs() < 0.5);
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
            let into_points = board.points(into);
            let out_points = board.points(out_of);
            assert!(near(
                *into_points.last().unwrap(),
                board.ports.middle_in[index].unwrap()
            ));
            assert!(near(out_points[0], board.ports.middle_out[index].unwrap()));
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
fn stroke_ends_are_the_ports() {
    let (_, board) = rig();
    assert_ends(&board);
    let (_, wide) = one_row(1600.0, false);
    assert_ends(&wide);
    let (_, narrow) = one_row(900.0, false);
    assert_ends(&narrow);
    let (_, collapsed) = one_row(1600.0, true);
    assert_ends(&collapsed);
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
    assert!(board.strokes.iter().all(|stroke| {
        !matches!(stroke.start, Port::Input(_)) || stroke.end != Port::Inlet(return_path)
    }));
    let send = board
        .strokes
        .iter()
        .find(|stroke| stroke.start == Port::Outlet(0) && stroke.end == Port::Inlet(return_path))
        .expect("send");
    let points = board.points(send);
    assert!(near(
        *points.last().unwrap(),
        board.ports.inlets[return_path]
    ));
    assert!(board
        .strokes
        .iter()
        .any(|stroke| stroke.start == Port::Input(0) && stroke.end == Port::Inlet(0)));
    assert!(board
        .strokes
        .iter()
        .any(|stroke| stroke.end == Port::MasterIn));
    assert!(board
        .strokes
        .iter()
        .any(|stroke| matches!(stroke.end, Port::Output(_))));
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

use std::sync::atomic::Ordering;

use eframe::App as _;
use egui::{pos2, Rect, Vec2};

use super::geom::{layout, Band, Input, PathInput, Tier};
use super::pedal::PedalEvent;
use super::PathSnap;
use crate::app::blank_app;
use crate::app::chain::ChainStage;
use crate::app::screen::Sheet;
use crate::app::RigWerkApp;
use crate::ui::theme::{configure_style, palette, with_alpha};
use crate::ui::widgets::{node_named, run_frame, RowMenu};
use rigwerk_audio::{DspTime, PluginPref, StagePlacement};

fn board_frame(app: &mut RigWerkApp) -> eframe::egui::accesskit::TreeUpdate {
    board_frame_at(app, 1500.0, 900.0)
}

fn board_frame_at(
    app: &mut RigWerkApp,
    width: f32,
    height: f32,
) -> eframe::egui::accesskit::TreeUpdate {
    app.chrome.board = true;
    let ctx = board_ctx();
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(width, height),
        )),
        ..Default::default()
    };
    // The real frame, margins and bars included, so the width is the one the
    // user gets in a window that wide.
    let mut frame = eframe::Frame::_new_kittest();
    run_frame(&ctx, input, |ui| app.ui(ui, &mut frame))
        .platform_output
        .accesskit_update
        .expect("accesskit tree")
}

fn board_ctx() -> eframe::egui::Context {
    let ctx = eframe::egui::Context::default();
    configure_style(&ctx);
    ctx.enable_accesskit();
    ctx
}

fn painted_text(output: &eframe::egui::FullOutput) -> Vec<String> {
    fn collect(shape: &eframe::egui::Shape, out: &mut Vec<String>) {
        match shape {
            eframe::egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
            eframe::egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        collect(&clipped.shape, &mut out);
    }
    out
}

fn readout_texts(
    output: &eframe::egui::FullOutput,
    level: &eframe::egui::accesskit::Rect,
) -> Vec<String> {
    fn collect(
        shape: &eframe::egui::Shape,
        level: &eframe::egui::accesskit::Rect,
        out: &mut Vec<String>,
    ) {
        match shape {
            eframe::egui::Shape::Text(text) => {
                let pos = text.pos;
                if text.galley.text().contains("dB")
                    && f64::from(pos.x) >= level.x1 - 1.0
                    && f64::from(pos.x) <= level.x1 + 220.0
                    && f64::from(pos.y) >= level.y0 - 12.0
                    && f64::from(pos.y) <= level.y1 + 12.0
                {
                    out.push(text.galley.text().to_owned());
                }
            }
            eframe::egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect(shape, level, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &output.shapes {
        collect(&clipped.shape, level, &mut out);
    }
    out
}

fn text_containing(output: &eframe::egui::FullOutput, needle: &str) -> Option<String> {
    painted_text(output)
        .into_iter()
        .find(|text| text.contains(needle))
}

fn text_rect(output: &eframe::egui::FullOutput, needle: &str) -> Option<eframe::egui::Rect> {
    fn find(shape: &eframe::egui::Shape, needle: &str, out: &mut Option<eframe::egui::Rect>) {
        if out.is_some() {
            return;
        }
        match shape {
            eframe::egui::Shape::Text(text) if text.galley.text().contains(needle) => {
                *out = Some(eframe::egui::Rect::from_min_size(
                    text.pos,
                    text.galley.size(),
                ));
            }
            eframe::egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    find(shape, needle, out);
                }
            }
            _ => {}
        }
    }
    let mut out = None;
    for clipped in &output.shapes {
        find(&clipped.shape, needle, &mut out);
    }
    out
}

fn card_rect(output: &eframe::egui::FullOutput) -> Option<eframe::egui::Rect> {
    output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            eframe::egui::Shape::Rect(rect)
                if rect.rect.width() > 300.0
                    && rect.rect.height() > 200.0
                    && rect.stroke.width > 1.0 =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
}

fn stereo_source(app: &mut RigWerkApp) {
    app.set_path_routes(
        0,
        [[true, false, false, false], [false, true, false, false]],
    );
    app.set_path_mono(0, false);
}

fn full_dsp_share(app: &mut RigWerkApp) {
    let time = DspTime {
        avg_ns: 10_700_000,
        peak_ns: 10_700_000,
        block_ns: 10_700_000,
    };
    app.engine.shared.running.store(true, Ordering::Relaxed);
    app.engine.shared.path(0).store_dsp_time(time);
    app.engine.shared.total_dsp.store(time);
    app.refresh_issues();
    app.issue_state.dsp.warning = true;
    app.issue_state.dsp.error = false;
}

fn board_output_at(
    app: &mut RigWerkApp,
    width: f32,
    height: f32,
) -> (eframe::egui::Context, eframe::egui::FullOutput) {
    app.chrome.board = true;
    let ctx = board_ctx();
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(width, height),
        )),
        ..Default::default()
    };
    let mut frame = eframe::Frame::_new_kittest();
    let output = run_frame(&ctx, input, |ui| app.ui(ui, &mut frame));
    (ctx, output)
}

fn board_input() -> eframe::egui::RawInput {
    eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(1500.0, 900.0),
        )),
        ..Default::default()
    }
}

fn center(tree: &eframe::egui::accesskit::TreeUpdate, name: &str) -> eframe::egui::Pos2 {
    let bounds = node_named(tree, name).bounds().expect(name);
    eframe::egui::pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    )
}

fn click(
    input: &mut eframe::egui::RawInput,
    at: eframe::egui::Pos2,
    button: eframe::egui::PointerButton,
) {
    input.events.push(eframe::egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        input.events.push(eframe::egui::Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: eframe::egui::Modifiers::default(),
        });
    }
}

fn press(
    input: &mut eframe::egui::RawInput,
    at: eframe::egui::Pos2,
    button: eframe::egui::PointerButton,
) {
    input.events.push(eframe::egui::Event::PointerMoved(at));
    input.events.push(eframe::egui::Event::PointerButton {
        pos: at,
        button,
        pressed: true,
        modifiers: eframe::egui::Modifiers::default(),
    });
}

fn release(
    input: &mut eframe::egui::RawInput,
    at: eframe::egui::Pos2,
    button: eframe::egui::PointerButton,
) {
    input.events.push(eframe::egui::Event::PointerButton {
        pos: at,
        button,
        pressed: false,
        modifiers: eframe::egui::Modifiers::default(),
    });
}

fn labels(tree: &eframe::egui::accesskit::TreeUpdate) -> Vec<String> {
    tree.nodes
        .iter()
        .filter_map(|(_, node)| node.label().map(str::to_owned))
        .collect()
}

#[test]
fn the_board_header_pans_the_path() {
    let mut app = blank_app();
    let tree = board_frame(&mut app);
    assert_eq!(node_named(&tree, "Main pan").value(), Some("C"));
    app.set_path_pan(0, -0.4);
    let tree = board_frame(&mut app);
    assert_eq!(node_named(&tree, "Main pan").value(), Some("L40"));
}

#[test]
fn the_pan_slider_stays_put_from_centre_to_full_left() {
    let mut app = blank_app();
    let centre = board_frame(&mut app);
    let centre = node_named(&centre, "Main pan").bounds().expect("pan");
    app.set_path_pan(0, -1.0);
    let left = board_frame(&mut app);
    let left = node_named(&left, "Main pan").bounds().expect("pan");
    assert!(
        (centre.x1 - left.x1).abs() < 1.0
            && ((centre.x1 - centre.x0) - (left.x1 - left.x0)).abs() < 1.0,
        "centre {centre:?} left {left:?}"
    );
}

#[test]
fn the_pan_stays_on_a_narrow_board() {
    let mut app = blank_app();
    app.chrome.board = true;
    let ctx = board_ctx();
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(1200.0, 800.0),
        )),
        ..Default::default()
    };
    let tree = run_frame(&ctx, input, |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    assert_eq!(node_named(&tree, "Main pan").value(), Some("C"));
}

#[test]
fn the_path_name_stays_on_a_narrow_board() {
    let mut app = blank_app();
    let _ = app.add_path().expect("a second path");
    let tree = board_frame_at(&mut app, 1040.0, 700.0);
    for name in ["Main", "Path 2"] {
        let bounds = node_named(&tree, name).bounds().expect(name);
        // The old cascade left 24 pt, which is a caret and no name.
        assert!(bounds.width() > 40.0, "{name} is only a caret: {bounds:?}");
        assert!(
            bounds.x0 >= 0.0 && bounds.x1 <= 1040.0 && bounds.y0 >= 52.0 && bounds.y1 <= 670.0,
            "{name} leaves the board body: {bounds:?}"
        );
    }
    let level = node_named(&tree, "Main level").bounds().expect("level");
    assert!(
        level.width() >= f64::from(super::LEVEL_MIN_W),
        "the fader fell below its floor: {level:?}"
    );
    let pan = node_named(&tree, "Main pan").bounds().expect("pan");
    assert!(
        pan.width() >= f64::from(crate::ui::widgets::PAN_KNOB_W),
        "the pan knob disappeared: {pan:?}"
    );
    assert!(
        !labels(&tree).iter().any(|label| label == "Source"),
        "Source drops before the name does"
    );
}

#[test]
fn the_meter_goes_before_bypass_all_and_source() {
    let mut app = three_effects();
    let (_, output) = board_output_at(&mut app, 1366.0, 768.0);
    let tree = output
        .platform_output
        .accesskit_update
        .clone()
        .expect("accesskit tree");
    let _ = node_named(&tree, "Bypass all");
    assert!(labels(&tree).iter().any(|label| label == "Source"));
    assert!(!labels(&tree).iter().any(|label| label == "Main meter"));
    let level = node_named(&tree, "Main level").bounds().expect("level");
    assert!(
        readout_texts(&output, &level).is_empty(),
        "the level value leaves with the meter"
    );
}

#[test]
fn the_dsp_goes_before_bypass_all() {
    let mut app = three_effects();
    let (_, output) = board_output_at(&mut app, 1294.0, 768.0);
    let tree = output
        .platform_output
        .accesskit_update
        .clone()
        .expect("accesskit tree");
    let _ = node_named(&tree, "Bypass all");
    assert!(labels(&tree).iter().any(|label| label == "Source"));
    assert!(!labels(&tree).iter().any(|label| label == "Main meter"));
    let level = node_named(&tree, "Main level").bounds().expect("level");
    assert!(readout_texts(&output, &level).is_empty());
    assert!(
        !painted_text(&output)
            .iter()
            .any(|text| text.contains("DSP")),
        "the DSP load drops before Bypass all at 1294"
    );
}

#[test]
fn the_source_keeps_its_full_label() {
    for (width, height, dsp) in [
        (1440.0, 900.0, false),
        (1440.0, 900.0, true),
        (1600.0, 900.0, false),
        (1600.0, 900.0, true),
        (1366.0, 768.0, false),
        (1366.0, 768.0, true),
        (1280.0, 800.0, false),
        (1280.0, 800.0, true),
    ] {
        let mut app = one_effect();
        stereo_source(&mut app);
        if dsp {
            full_dsp_share(&mut app);
        }
        let (_, output) = board_output_at(&mut app, width, height);
        let source = text_containing(&output, "In 1 + In 2").expect("the Source label");
        assert_eq!(source, "In 1 + In 2 · stereo", "at {width}x{height}");
        assert!(
            !source.contains('…'),
            "the Source ellipsized at {width}x{height}"
        );
        let tree = output
            .platform_output
            .accesskit_update
            .clone()
            .expect("accesskit tree");
        let mapping = node_named(&tree, "Source").bounds().expect("source button");
        let latency = text_rect(&output, "0.0 ms").expect("path latency");
        assert!(
            mapping.x1 < f64::from(latency.left()),
            "{mapping:?} {latency:?}"
        );
        if labels(&tree).iter().any(|label| label == "Main meter") {
            assert!(
                !source.contains('…'),
                "the meter is visible while the Source is truncated at {width}x{height}"
            );
        }
    }
}

#[test]
fn the_source_stays_full_at_every_level() {
    for level in [0.0, -4.0, -60.0, 6.0] {
        for dsp in [false, true] {
            let mut app = one_effect();
            stereo_source(&mut app);
            app.set_path_level(0, level);
            if dsp {
                full_dsp_share(&mut app);
            }
            let (_, output) = board_output_at(&mut app, 1440.0, 900.0);
            let source = text_containing(&output, "In 1 + In 2").expect("the Source label");
            assert_eq!(source, "In 1 + In 2 · stereo", "at {level} dB, DSP {dsp}");
        }
    }
}

#[test]
fn the_header_keeps_names_readable() {
    for (name, dsp) in [
        ("Lead Crunch", false),
        ("Lead Crunch Bright", false),
        ("Lead Crunch", true),
        ("Lead Crunch Bright", true),
    ] {
        let mut app = one_effect();
        assert!(app.rename_path(0, name));
        if dsp {
            full_dsp_share(&mut app);
        }
        app.chrome.sheet = Some(Sheet::Path { path: 0 });
        let (_, output) = board_output_at(&mut app, 1440.0, 900.0);
        let painted = text_containing(&output, name)
            .unwrap_or_else(|| panic!("no {name} with DSP {dsp}: {:?}", painted_text(&output)));
        assert_eq!(
            painted,
            format!("{name} ▾"),
            "{name} ellipsized under DSP {dsp}"
        );
        let card = card_rect(&output).expect("the path card");
        let tree = output
            .platform_output
            .accesskit_update
            .clone()
            .expect("accesskit tree");
        for label in [format!("{name} pan"), format!("{name} level")] {
            let bounds = node_named(&tree, &label).bounds().expect(&label);
            assert!(
                bounds.x0 >= f64::from(card.left()) - 0.5
                    && bounds.x1 <= f64::from(card.right()) + 0.5,
                "{label} leaves the card: {bounds:?} in {card:?}"
            );
        }
    }
}

#[test]
fn the_dsp_text_does_not_move_the_name_or_source() {
    fn set_share(app: &mut RigWerkApp, percent: f32) {
        if percent <= 0.0 {
            return;
        }
        let block_ns = 10_700_000u32;
        let avg_ns = (block_ns as f32 * percent / 100.0) as u32;
        let time = DspTime {
            avg_ns,
            peak_ns: avg_ns,
            block_ns,
        };
        app.engine.shared.running.store(true, Ordering::Relaxed);
        app.engine.shared.path(0).store_dsp_time(time);
        if percent >= 100.0 {
            app.engine.shared.total_dsp.store(time);
            app.refresh_issues();
            app.issue_state.dsp.warning = true;
            app.issue_state.dsp.error = false;
        }
    }

    let mut rects = Vec::new();
    for percent in [0.0, 8.0, 100.0] {
        let mut app = one_effect();
        stereo_source(&mut app);
        assert!(app.rename_path(0, "Lead Crunch Bright"));
        set_share(&mut app, percent);
        let (_, output) = board_output_at(&mut app, 1440.0, 900.0);
        let dsp = text_containing(&output, "DSP").expect("the DSP label");
        match percent {
            0.0 => assert!(dsp.contains("DSP –"), "{dsp}"),
            8.0 => assert!(dsp.contains("DSP 8 %"), "{dsp}"),
            _ => assert!(dsp.contains("▲ DSP 100 %"), "{dsp}"),
        }
        let name = text_rect(&output, "Lead Crunch Bright").expect("the name");
        let source = text_rect(&output, "In 1 + In 2").expect("the Source");
        rects.push((name, source));
    }
    for pair in rects.windows(2) {
        assert!(
            (pair[0].0.min - pair[1].0.min).length() < 0.1
                && (pair[0].0.size() - pair[1].0.size()).length() < 0.1,
            "the name moved with the DSP text: {:?} vs {:?}",
            pair[0].0,
            pair[1].0
        );
        assert!(
            (pair[0].1.min - pair[1].1.min).length() < 0.1
                && (pair[0].1.size() - pair[1].1.size()).length() < 0.1,
            "the Source moved with the DSP text: {:?} vs {:?}",
            pair[0].1,
            pair[1].1
        );
    }
}

#[test]
fn the_wide_header_keeps_the_readout() {
    for dsp in [false, true] {
        let mut app = one_effect();
        stereo_source(&mut app);
        assert!(app.rename_path(0, "Lead Crunch Bright"));
        if dsp {
            full_dsp_share(&mut app);
        }
        let (_, output) = board_output_at(&mut app, 1600.0, 900.0);
        let tree = output
            .platform_output
            .accesskit_update
            .clone()
            .expect("accesskit tree");
        let _ = node_named(&tree, "Lead Crunch Bright meter");
        let level = node_named(&tree, "Lead Crunch Bright level")
            .bounds()
            .expect("level");
        assert!(readout_texts(&output, &level)
            .iter()
            .any(|text| text == "0.0 dB"));
        let source = text_containing(&output, "In 1 + In 2").expect("the Source label");
        assert_eq!(source, "In 1 + In 2 · stereo");
        let name = text_containing(&output, "Lead Crunch Bright").expect("the name");
        assert_eq!(name, "Lead Crunch Bright ▾");
    }
}

#[test]
fn the_readout_hides_before_dsp_at_1368() {
    for dsp in [false, true] {
        let mut app = one_effect();
        stereo_source(&mut app);
        if dsp {
            full_dsp_share(&mut app);
        }
        let (_, output) = board_output_at(&mut app, 1368.0, 900.0);
        let tree = output
            .platform_output
            .accesskit_update
            .clone()
            .expect("accesskit tree");
        assert!(!labels(&tree).iter().any(|label| label == "Main meter"));
        let level = node_named(&tree, "Main level").bounds().expect("level");
        assert!(readout_texts(&output, &level).is_empty());
        let _ = node_named(&tree, "Bypass all");
        assert!(text_containing(&output, "In 1 + In 2").is_some());
        assert!(painted_text(&output)
            .iter()
            .any(|text| text.contains("DSP")));
    }
}

#[test]
fn a_long_name_keeps_the_header_inside_the_card() {
    for width in [1440.0, 1040.0] {
        let mut app = one_effect();
        let name = "N".repeat(224);
        assert!(app.rename_path(0, &name));
        app.chrome.sheet = Some(Sheet::Path { path: 0 });
        let (_, output) = board_output_at(&mut app, width, 900.0);
        let tree = output
            .platform_output
            .accesskit_update
            .clone()
            .expect("accesskit tree");
        let card = card_rect(&output).expect("the path card");
        let chevron = node_named(&tree, &format!("Collapse {name}")).bounds();
        let chevron = chevron.expect("the collapse chevron");
        assert!(
            chevron.x0 >= f64::from(card.left()) - 0.5
                && chevron.x1 <= f64::from(card.right()) + 0.5,
            "the chevron leaves the card at {width}: {chevron:?} in {card:?}"
        );
        let painted = painted_text(&output)
            .into_iter()
            .find(|text| text.contains('…') && text.ends_with('▾'))
            .expect("the painted name ellipsizes");
        assert!(
            painted.contains('…'),
            "a 224-char name must ellipsize at {width}: {painted}"
        );
        if (width - 1440.0).abs() < 0.5 {
            for label in ["Source", "Bypass all"] {
                let _ = node_named(&tree, label);
            }
            let _ = node_named(&tree, &format!("{name} level"));
        }
    }
}

#[test]
fn the_wide_board_keeps_the_header_items() {
    let mut app = blank_app();
    let _ = app.add_path().expect("a second path");
    let tree = board_frame_at(&mut app, 1600.0, 900.0);
    for name in ["Main", "Path 2", "Source", "Main meter", "Main level"] {
        let _ = node_named(&tree, name);
    }
}

#[test]
fn the_path_edge_and_tint_paint_over_the_floor() {
    let mut app = blank_app();
    app.chrome.board = true;
    app.chrome.sheet = Some(Sheet::Path { path: 0 });
    let ctx = board_ctx();
    let mut frame = eframe::Frame::_new_kittest();
    let output = run_frame(&ctx, board_input(), |ui| app.ui(ui, &mut frame));
    let colours = palette(&ctx);
    let path = colours.path[0];
    let tint = with_alpha(path, 26);
    let shapes: Vec<&eframe::egui::Shape> =
        output.shapes.iter().map(|shape| &shape.shape).collect();
    let floor = shapes
        .iter()
        .position(|shape| {
            matches!(
                shape,
                eframe::egui::Shape::Rect(rect)
                    if rect.fill == colours.well && rect.rect.width() > 300.0
            )
        })
        .expect("the row floor");
    let tint = shapes
        .iter()
        .position(|shape| {
            matches!(
                shape,
                eframe::egui::Shape::Rect(rect)
                    if rect.fill == tint && rect.rect.width() > 300.0
            )
        })
        .expect("the selected tint");
    let edge = shapes
        .iter()
        .position(|shape| {
            matches!(
                shape,
                eframe::egui::Shape::Rect(rect)
                    if rect.stroke.color == path
                        && rect.stroke.width > 0.5
                        && rect.rect.width() > 300.0
            )
        })
        .expect("the path-coloured edge");
    assert!(
        floor < tint,
        "the tint is under the floor: {floor} / {tint}"
    );
    assert!(
        floor < edge,
        "the edge is under the floor: {floor} / {edge}"
    );
    let eframe::egui::Shape::Rect(edge_rect) = shapes[edge] else {
        unreachable!()
    };
    assert!(
        edge_rect.rect.height() > 40.0,
        "the path stroke must reach below the header: {:?}",
        edge_rect.rect
    );
}

#[test]
fn the_add_output_control_lines_up_with_the_output_card() {
    let mut app = blank_app();
    let tree = board_frame(&mut app);
    let output = node_named(&tree, "No output device output")
        .bounds()
        .expect("output card");
    let add = node_named(&tree, "Add output")
        .bounds()
        .expect("add output");
    assert!(
        (output.x0 - add.x0).abs() < 1.0 && (output.x1 - add.x1).abs() < 1.0,
        "output {output:?} add {add:?}"
    );
}

#[test]
fn the_board_names_every_stage_and_its_toggles() {
    let mut app = blank_app();
    let tree = board_frame(&mut app);
    for name in [
        "Pitch",
        "Pre EQ",
        "NAM",
        "Add effect",
        "Cab",
        "Comp",
        "Gate",
        "Post EQ",
        "Mute Main",
        "Solo Main",
    ] {
        let _ = node_named(&tree, name);
    }
}

#[test]
fn a_collapsed_row_keeps_its_name_and_hides_the_pedals() {
    let mut app = blank_app();
    app.set_path_collapsed(0, true);
    let tree = board_frame(&mut app);
    let _ = node_named(&tree, "Main");
    let names = labels(&tree);
    assert!(!names.iter().any(|name| name == "Pre EQ"));
    assert!(!names.iter().any(|name| name == "Add effect"));

    app.expand_all_paths();
    let tree = board_frame(&mut app);
    let names = labels(&tree);
    assert!(names.iter().any(|name| name == "Pre EQ"));
    assert!(names.iter().any(|name| name == "Add effect"));
}

fn long_chain() -> Vec<ChainStage> {
    let mut stages = vec![
        ChainStage::Pitch,
        ChainStage::PreEq,
        ChainStage::Gate,
        ChainStage::Nam(0),
    ];
    for index in 0..6 {
        stages.push(ChainStage::Effect(index));
    }
    stages.push(ChainStage::Cab);
    stages.push(ChainStage::PostEq);
    stages
}

fn path(stages: Vec<ChainStage>, width: f32, scroll: f32) -> PathInput {
    PathInput {
        stages,
        gate: StagePlacement::BeforeEffects,
        compressor: StagePlacement::Input,
        width,
        collapsed: false,
        feeds: [true, false],
        sends: Vec::new(),
        is_return: false,
        muted: false,
        level: 0.0,
        colour: 0,
        middle_scroll: scroll,
    }
}

fn board(stages: Vec<ChainStage>, width: f32, scroll: f32) -> super::geom::Board {
    let input_card = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(184.0, 1200.0));
    let channels = vec![
        Rect::from_min_size(pos2(12.0, 26.0), Vec2::new(160.0, 28.0)),
        Rect::from_min_size(pos2(12.0, 70.0), Vec2::new(160.0, 28.0)),
    ];
    let master = Rect::from_min_size(pos2(280.0 + width + 96.0, 0.0), Vec2::new(240.0, 120.0));
    layout(&Input {
        input_card,
        channels,
        origin: pos2(280.0, 0.0),
        paths: vec![path(stages, width, scroll)],
        master,
        outputs: Vec::new(),
    })
}

#[test]
fn the_middle_scroll_clamps_to_the_two_tier_band() {
    let zero = board(long_chain(), 600.0, 0.0);
    assert_eq!(zero.rows[0].tier, Tier::Two);
    let max = zero.rows[0].middle_scroll_max();
    assert!(max > 0.0);

    let at_max = board(long_chain(), 600.0, max);
    let past = board(long_chain(), 600.0, max + 500.0);
    for (left, right) in at_max.rows[0].pedals.iter().zip(&past.rows[0].pedals) {
        assert!((left.rect.left() - right.rect.left()).abs() < 0.01);
    }
    assert_eq!(at_max.ports.jacks, past.ports.jacks);

    for (index, (still, moved)) in zero.rows[0]
        .pedals
        .iter()
        .zip(&at_max.rows[0].pedals)
        .enumerate()
    {
        if still.band == Band::Middle {
            assert!((moved.rect.left() - (still.rect.left() - max)).abs() < 0.01);
            assert_eq!(
                at_max.ports.jacks[0][index].0.x,
                zero.ports.jacks[0][index].0.x - max
            );
        } else {
            assert_eq!(still.rect, moved.rect);
            assert_eq!(zero.ports.jacks[0][index], at_max.ports.jacks[0][index]);
        }
    }
    assert_eq!(at_max.ports.middle_in, past.ports.middle_in);
    assert_eq!(at_max.ports.middle_out, past.ports.middle_out);
    assert_eq!(zero.ports.middle_in, at_max.ports.middle_in);
    assert_eq!(zero.ports.middle_out, at_max.ports.middle_out);
}

#[test]
fn a_one_tier_row_ignores_the_middle_scroll() {
    let still = board(long_chain(), 1600.0, 0.0);
    let moved = board(long_chain(), 1600.0, 120.0);
    assert_eq!(moved.rows[0].tier, Tier::One);
    assert_eq!(moved.rows[0].middle_scroll_max(), 0.0);
    for (before, after) in still.rows[0].pedals.iter().zip(&moved.rows[0].pedals) {
        assert_eq!(before.rect, after.rect);
    }
}

#[test]
fn a_path_snapshot_has_every_stage() {
    let app = blank_app();
    let infos = app.path_infos();
    let context = super::SnapContext {
        any_solo: false,
        infos: &infos,
        marker: None,
        sheet: None,
        rate: 48_000,
    };
    let snaps: Vec<PathSnap> = app
        .path_slots()
        .into_iter()
        .filter_map(|slot| app.path_snap(slot, &context, 0.0))
        .collect();
    let snaps_labels: Vec<&str> = snaps[0]
        .stages
        .iter()
        .map(|stage| stage.name.as_str())
        .collect();
    assert!(snaps_labels.contains(&"Pitch"));
    assert!(snaps_labels.contains(&"NAM"));
    assert!(snaps_labels.contains(&"Post EQ"));
}

fn nam_pedal(app: &RigWerkApp) -> super::pedal::StageSnap {
    let infos = app.path_infos();
    let context = super::SnapContext {
        any_solo: false,
        infos: &infos,
        marker: None,
        sheet: None,
        rate: 48_000,
    };
    app.path_snap(0, &context, 0.0)
        .expect("the first path")
        .stages
        .into_iter()
        .find(|stage| stage.stage == ChainStage::Nam(0))
        .expect("a NAM pedal")
}

#[test]
fn the_empty_nam_pedal_has_no_menu_and_does_not_drag() {
    let mut app = blank_app();
    let empty = nam_pedal(&app);
    assert_eq!(empty.menu(), RowMenu::None);
    assert_eq!(empty.drag_index(), None);

    app.add_nam_block(0).expect("a NAM block");
    let block = nam_pedal(&app);
    assert_eq!(block.menu(), RowMenu::Nam);
    assert_eq!(block.drag_index(), Some(0));
}

fn three_effects() -> RigWerkApp {
    let app = blank_app();
    app.engine.restore_plugins(
        0,
        ["A", "B", "C"]
            .into_iter()
            .map(|name| rigwerk_audio::PluginPref {
                name: name.to_owned(),
                path: format!("{name}.vst3"),
                ..Default::default()
            })
            .collect(),
    );
    app
}

fn one_effect() -> RigWerkApp {
    let app = blank_app();
    app.engine.restore_plugins(
        0,
        vec![PluginPref {
            name: "A".to_owned(),
            path: "A.vst3".to_owned(),
            ..Default::default()
        }],
    );
    app
}

fn effect_names(app: &RigWerkApp) -> Vec<String> {
    app.engine
        .plugin_views(0)
        .iter()
        .map(|view| view.name.clone())
        .collect()
}

#[test]
fn a_drop_only_lands_on_the_path_the_drag_started_on() {
    use super::pedal::drop_delta;
    assert_eq!(drop_delta(Some(0), 0, 2, 0), Some(-2));
    assert_eq!(drop_delta(Some(0), 0, 0, 2), Some(2));
    assert_eq!(drop_delta(Some(0), 0, 2, 2), None, "its own pedal");
    assert_eq!(drop_delta(Some(1), 0, 2, 0), None, "another path's drag");
    assert_eq!(drop_delta(None, 0, 2, 0), None, "no recorded origin");
}

#[test]
fn a_dropped_effect_takes_the_target_index_and_closes_its_editor() {
    use super::pedal::drop_delta;
    let mut app = three_effects();
    app.open_plugin_editor(0);
    assert!(app.plugin_editor.is_some(), "the editor is open");
    let delta = drop_delta(Some(0), 0, 0, 2).expect("the same path");
    app.move_effect(0, 0, delta);
    assert_eq!(effect_names(&app), ["B", "C", "A"]);
    assert!(app.plugin_editor.is_none(), "moving closes the editor");
}

#[test]
fn a_dropped_nam_block_moves_inside_its_group() {
    use super::pedal::drop_delta;
    let mut app = blank_app();
    let slot = app.path_slots()[0];
    for _ in 0..3 {
        app.add_nam_block(slot).expect("a block");
    }
    let before = app.paths[slot].as_ref().unwrap().nam_ids();
    let delta = drop_delta(Some(slot), slot, 2, 0).expect("the same path");
    app.move_nam_block(slot, 2, delta);
    let after = app.paths[slot].as_ref().unwrap().nam_ids();
    assert_eq!(after, [before[2], before[0], before[1]]);
}

#[test]
fn the_board_names_the_led_and_the_pedal_bodies() {
    let mut app = blank_app();
    let tree = board_frame(&mut app);
    for name in [
        "Bypass Pre EQ",
        "Bypass Gate",
        "Bypass Cab",
        "Bypass Post EQ",
        "Pitch on",
        "Double on",
    ] {
        let _ = node_named(&tree, name);
    }
}

#[test]
fn the_led_bypasses_without_opening_the_stage_sheet() {
    let mut app = blank_app();
    app.chrome.board = true;
    let ctx = board_ctx();
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = center(&tree, "Bypass Pre EQ");
    let before = app.stage_on(0, ChainStage::PreEq);
    let mut input = board_input();
    click(&mut input, at, eframe::egui::PointerButton::Primary);
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    assert_eq!(app.stage_on(0, ChainStage::PreEq), !before);
    assert_eq!(app.chrome.sheet, None, "the LED does not open the sheet");
}

#[test]
fn the_pedal_body_opens_its_stage_sheet() {
    let mut app = blank_app();
    app.chrome.board = true;
    let ctx = board_ctx();
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = center(&tree, "Gate");
    let mut input = board_input();
    click(&mut input, at, eframe::egui::PointerButton::Primary);
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    assert_eq!(app.chrome.sheet, Some(Sheet::Gate { path: 0 }));
}

#[test]
fn a_pedal_drag_reorders_the_effects() {
    let mut app = three_effects();
    app.chrome.board = true;
    let ctx = board_ctx();
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let from = center(&tree, "A");
    let to = center(&tree, "B");

    let mut input = board_input();
    input.events.push(eframe::egui::Event::PointerMoved(from));
    input.events.push(eframe::egui::Event::PointerButton {
        pos: from,
        button: eframe::egui::PointerButton::Primary,
        pressed: true,
        modifiers: eframe::egui::Modifiers::default(),
    });
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));

    let mut input = board_input();
    input.events.push(eframe::egui::Event::PointerMoved(to));
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));

    let mut input = board_input();
    input.events.push(eframe::egui::Event::PointerButton {
        pos: to,
        button: eframe::egui::PointerButton::Primary,
        pressed: false,
        modifiers: eframe::egui::Modifiers::default(),
    });
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    assert_eq!(effect_names(&app), ["B", "A", "C"]);
}

#[test]
fn the_effect_menu_moves_the_pedal_with_the_mixers_command() {
    let mut app = three_effects();
    app.chrome.board = true;
    let ctx = board_ctx();
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = center(&tree, "A");
    let mut input = board_input();
    click(&mut input, at, eframe::egui::PointerButton::Secondary);
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    let _ = run_frame(&ctx, board_input(), |ui| app.console_page(ui));
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    for item in [
        "Editor",
        "Controls",
        "Bypass",
        "Move up",
        "Move down",
        "Remove",
    ] {
        let _ = node_named(&tree, item);
    }
    let at = center(&tree, "Move down");
    let mut input = board_input();
    click(&mut input, at, eframe::egui::PointerButton::Primary);
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    assert_eq!(effect_names(&app), ["B", "A", "C"]);
}

#[test]
fn a_builtin_pedal_menu_offers_bypass_and_remove() {
    let mut app = blank_app();
    app.chrome.board = true;
    let ctx = board_ctx();
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = center(&tree, "Gate");
    let mut input = board_input();
    click(&mut input, at, eframe::egui::PointerButton::Secondary);
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    let _ = run_frame(&ctx, board_input(), |ui| app.console_page(ui));
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let _ = node_named(&tree, "Bypass");
    let _ = node_named(&tree, "Remove");
    assert!(!labels(&tree).iter().any(|label| label == "Editor"));
    let at = center(&tree, "Bypass");
    let before = app.stage_on(0, ChainStage::Gate);
    let mut input = board_input();
    click(&mut input, at, eframe::egui::PointerButton::Primary);
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    assert_eq!(app.stage_on(0, ChainStage::Gate), !before);
}

#[test]
fn a_builtin_pedal_menu_removes_the_stage() {
    let mut app = blank_app();
    app.chrome.board = true;
    let ctx = board_ctx();
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = center(&tree, "Gate");
    let mut input = board_input();
    click(&mut input, at, eframe::egui::PointerButton::Secondary);
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    let _ = run_frame(&ctx, board_input(), |ui| app.console_page(ui));
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = center(&tree, "Remove");
    let mut input = board_input();
    click(&mut input, at, eframe::egui::PointerButton::Primary);
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    assert!(!app.paths[0].as_ref().unwrap().shown.gate);
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    assert!(!labels(&tree).iter().any(|label| label == "Gate"));
}

#[test]
fn alt_arrows_move_a_focused_pedal() {
    let mut app = three_effects();
    app.chrome.board = true;
    let ctx = board_ctx();
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let node = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("B"))
        .map(|(id, _)| *id)
        .expect("the B pedal");
    let mut input = board_input();
    input
        .events
        .push(eframe::egui::Event::AccessKitActionRequest(
            eframe::egui::accesskit::ActionRequest {
                action: eframe::egui::accesskit::Action::Focus,
                target_node: node,
                target_tree: eframe::egui::accesskit::TreeId::ROOT,
                data: None,
            },
        ));
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));

    let mut input = board_input();
    let alt = eframe::egui::Modifiers {
        alt: true,
        ..Default::default()
    };
    input
        .events
        .push(eframe::egui::Event::ModifiersChanged(alt));
    input.events.push(eframe::egui::Event::Key {
        key: eframe::egui::Key::ArrowUp,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: alt,
    });
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    assert_eq!(effect_names(&app), ["B", "A", "C"]);
}

fn effect_snap() -> super::pedal::StageSnap {
    super::pedal::StageSnap {
        stage: ChainStage::Effect(0),
        colour: 0,
        name: "Room".to_owned(),
        title: "Room".to_owned(),
        enamel: crate::ui::theme::pedal_material::SILVER,
        readout: "0.0 ms".to_owned(),
        eq_curve: None,
        on: true,
        off: false,
        bypass: false,
        failed: false,
        reason: None,
        selected: false,
        paused: false,
        empty: false,
        remove_armed: false,
    }
}

#[test]
fn a_double_click_on_an_effect_asks_for_the_editor_not_the_sheet() {
    let ctx = board_ctx();
    let snap = effect_snap();
    let rect = Rect::from_min_size(pos2(100.0, 100.0), Vec2::new(96.0, 148.0));
    let id = eframe::egui::Id::unique("board_double_click_pedal");
    let show = |ui: &mut eframe::egui::Ui, events: &mut Vec<PedalEvent>| {
        if let Some(event) =
            super::pedal::paint_pedal(ui, palette(ui.ctx()), rect, &snap, 0, id, rect).0
        {
            events.push(event);
        }
    };
    let _ = run_frame(&ctx, board_input(), |ui| show(ui, &mut Vec::new()));

    let mut input = board_input();
    let at = pos2(170.0, 170.0);
    click(&mut input, at, eframe::egui::PointerButton::Primary);
    click(&mut input, at, eframe::egui::PointerButton::Primary);
    let mut events = Vec::new();
    let _ = run_frame(&ctx, input, |ui| show(ui, &mut events));
    assert_eq!(events, [PedalEvent::OpenEditor]);
}

#[test]
fn the_pitch_pedal_uses_the_stomp_switch_and_has_no_bypass_segment() {
    let mut app = blank_app();
    app.chrome.board = true;
    let ctx = board_ctx();
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let _ = node_named(&tree, "Pitch on");
    assert!(!labels(&tree)
        .iter()
        .any(|label| ["Pitch On", "Pitch Bypass", "Pitch Off"].contains(&label.as_str())));
    assert!(!app.paths[0].as_ref().expect("path 0").mix.pitch.enabled);

    let at = center(&tree, "Turn Pitch on");
    let mut input = board_input();
    click(&mut input, at, eframe::egui::PointerButton::Primary);
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    assert!(app.paths[0].as_ref().expect("path 0").mix.pitch.enabled);

    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let _ = node_named(&tree, "Turn Pitch off");
}

#[test]
fn hiding_disabled_takes_pedals_off_the_board() {
    let mut app = blank_app();
    app.set_stage_on(0, ChainStage::PreEq, false);
    app.toggle_hide_disabled();
    let tree = board_frame(&mut app);
    let names = labels(&tree);
    assert!(!names.iter().any(|name| name == "Pre EQ"));
    assert!(
        names.iter().any(|name| name == "NAM"),
        "the add pedal stays"
    );

    app.toggle_hide_disabled();
    let tree = board_frame(&mut app);
    let _ = node_named(&tree, "Pre EQ");
}

#[test]
fn hiding_disabled_takes_a_bypassed_effect_off_the_board() {
    let mut app = blank_app();
    app.engine.restore_plugins(
        0,
        vec![PluginPref {
            name: "Limiter".to_owned(),
            path: "Limiter.vst3".to_owned(),
            bypass: true,
            ..PluginPref::default()
        }],
    );
    app.toggle_hide_disabled();
    let tree = board_frame(&mut app);
    assert!(!labels(&tree).iter().any(|name| name == "Limiter"));

    app.toggle_hide_disabled();
    let tree = board_frame(&mut app);
    let _ = node_named(&tree, "Limiter");
}

#[test]
fn hiding_disabled_takes_a_disabled_nam_block_off_the_board() {
    let mut app = blank_app();
    app.add_nam_block(0).expect("a NAM block");
    app.set_stage_on(0, ChainStage::Nam(0), false);
    app.toggle_hide_disabled();
    let tree = board_frame(&mut app);
    assert!(!labels(&tree).iter().any(|name| name == "NAM"));

    app.toggle_hide_disabled();
    let tree = board_frame(&mut app);
    let _ = node_named(&tree, "NAM");
}

#[test]
fn a_lower_pitch_footswitch_changes_and_selects_that_path() {
    let mut app = blank_app();
    let second = app.add_path().expect("a second path");
    app.select_path(0);
    app.chrome.board = true;
    let ctx = board_ctx();
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = tree
        .nodes
        .iter()
        .filter(|(_, node)| node.label() == Some("Turn Pitch on"))
        .max_by_key(|(_, node)| node.bounds().map_or(0, |bounds| bounds.y0 as i64))
        .map(|(_, node)| {
            let bounds = node.bounds().expect("bounds");
            eframe::egui::pos2(
                ((bounds.x0 + bounds.x1) / 2.0) as f32,
                ((bounds.y0 + bounds.y1) / 2.0) as f32,
            )
        })
        .expect("the second row's pitch switch");
    let mut input = board_input();
    click(&mut input, at, eframe::egui::PointerButton::Primary);
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    assert_eq!(app.selected_path, second);
    assert!(app.paths[second].as_ref().unwrap().mix.pitch.enabled);
    assert!(!app.paths[0].as_ref().unwrap().mix.pitch.enabled);
}

#[test]
fn each_input_button_sits_on_its_jack_row() {
    let mut app = blank_app();
    let card = Rect::from_min_size(pos2(12.0, 96.0), Vec2::new(184.0, 600.0));
    let tree = crate::ui::widgets::accesskit_frame(|ui| super::cards::input(&mut app, ui, card));
    for (row, name) in super::cards::channel_rects(&card)
        .iter()
        .zip(["In 1", "In 2"])
    {
        let bounds = node_named(&tree, name).bounds().expect(name);
        let centre = (bounds.y0 + bounds.y1) / 2.0;
        assert!(
            (centre - f64::from(row.center().y)).abs() < 0.5,
            "{name} is centred at {centre}, its jack at {}",
            row.center().y
        );
    }
}

#[test]
fn empty_path_header_space_opens_the_path_sheet() {
    let mut app = blank_app();
    app.chrome.board = true;
    let ctx = board_ctx();
    let tree = run_frame(&ctx, board_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    // The header's controls sit inside a 5 pt inset; its top edge is empty.
    let bounds = node_named(&tree, "Main path").bounds().expect("header");
    let at = pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        bounds.y0 as f32 + 2.0,
    );
    let mut input = board_input();
    click(&mut input, at, eframe::egui::PointerButton::Primary);
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    assert_eq!(app.chrome.sheet, Some(Sheet::Path { path: 0 }));
}

#[test]
fn an_effect_pedal_remove_needs_a_second_click() {
    use crate::app::screen::ConfirmAction;

    let mut app = three_effects();
    app.chrome.board = true;
    let ctx = board_ctx();
    let run = |app: &mut RigWerkApp, input: eframe::egui::RawInput| {
        let mut frame = eframe::Frame::_new_kittest();
        run_frame(&ctx, input, |ui| app.ui(ui, &mut frame))
    };
    let tree = run(&mut app, board_input())
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = center(&tree, "A");
    let mut input = board_input();
    click(&mut input, at, eframe::egui::PointerButton::Secondary);
    let _ = run(&mut app, input);
    let _ = run(&mut app, board_input());
    let tree = run(&mut app, board_input())
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = center(&tree, "Remove");
    let mut input = board_input();
    press(&mut input, at, eframe::egui::PointerButton::Primary);
    let _ = run(&mut app, input);
    let mut input = board_input();
    release(&mut input, at, eframe::egui::PointerButton::Primary);
    let _ = run(&mut app, input);
    assert_eq!(effect_names(&app), ["A", "B", "C"], "one click removed it");
    assert!(app.confirm_armed(ConfirmAction::RemoveEffect(0, 0)));

    let _ = run(&mut app, board_input());
    let tree = run(&mut app, board_input())
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = center(&tree, "Remove: click again");
    let mut input = board_input();
    press(&mut input, at, eframe::egui::PointerButton::Primary);
    let _ = run(&mut app, input);
    let mut input = board_input();
    release(&mut input, at, eframe::egui::PointerButton::Primary);
    let _ = run(&mut app, input);
    assert_eq!(effect_names(&app), ["B", "C"]);
}

#[test]
fn narrow_pedal_text_stays_inside_the_pedal() {
    fn collect_text(shape: &egui::Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Text(text) => out.push((
                text.galley.text().to_owned(),
                text.galley.rect.translate(text.pos.to_vec2()),
            )),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    collect_text(shape, out);
                }
            }
            _ => {}
        }
    }

    let ctx = board_ctx();
    let rect = Rect::from_min_size(pos2(20.0, 20.0), Vec2::new(70.0, 148.0));
    let snap = super::pedal::StageSnap {
        stage: ChainStage::Effect(0),
        colour: 0,
        name: "ZamCompX2".to_owned(),
        title: "ZamCompX2".to_owned(),
        enamel: crate::ui::theme::pedal_material::SILVER,
        readout: "123.4 ms".to_owned(),
        eq_curve: None,
        on: true,
        off: false,
        bypass: true,
        failed: false,
        reason: None,
        selected: false,
        paused: false,
        empty: false,
        remove_armed: false,
    };
    let id = egui::Id::unique("narrow_pedal");
    let output = run_frame(&ctx, board_input(), |ui| {
        super::pedal::paint_pedal(ui, palette(ui.ctx()), rect, &snap, 0, id, rect);
    });
    let mut texts = Vec::new();
    for clipped in &output.shapes {
        collect_text(&clipped.shape, &mut texts);
    }
    assert!(texts
        .iter()
        .any(|(text, _)| text == "ZamCompX2" || text.contains('…')));
    for (text, bounds) in &texts {
        assert!(
            bounds.left() >= rect.left() - 0.5 && bounds.right() <= rect.right() + 0.5,
            "{text:?} at {bounds:?} exceeds narrow pedal {rect:?}"
        );
        assert!(
            bounds.top() >= rect.top() - 0.5 && bounds.bottom() <= rect.bottom() + 0.5,
            "{text:?} at {bounds:?} exceeds narrow pedal vertically"
        );
    }

    let add_rect = Rect::from_min_size(pos2(120.0, 20.0), Vec2::new(70.0, 148.0));
    let output = run_frame(&ctx, board_input(), |ui| {
        super::pedal::paint_add(ui, add_rect, true, add_rect, id.with("add"));
    });
    let mut texts = Vec::new();
    for clipped in &output.shapes {
        collect_text(&clipped.shape, &mut texts);
    }
    assert!(!texts.is_empty());
    for (text, bounds) in &texts {
        assert!(
            bounds.left() >= add_rect.left() - 0.5 && bounds.right() <= add_rect.right() + 0.5,
            "{text:?} at {bounds:?} exceeds the add pedal"
        );
    }
}

#[test]
fn the_board_input_card_fits_its_content() {
    let mut app = blank_app();
    let card = Rect::from_min_size(pos2(12.0, 96.0), Vec2::new(184.0, 700.0));
    let ctx = board_ctx();
    let output = run_frame(&ctx, board_input(), |ui| {
        super::cards::input(&mut app, ui, card);
    });
    let strip = palette(&ctx).strip;
    let painted = output
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect)
                if rect.fill == strip
                    && (rect.rect.left() - card.left()).abs() < 0.5
                    && (rect.rect.width() - card.width()).abs() < 0.5 =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .expect("the input card background");
    assert!(
        painted.height() < card.height(),
        "the input card still filled its static slot: {painted:?}"
    );
    assert!(painted.height() > 200.0, "{painted:?}");
    let tree = output
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let gain = node_named(&tree, "Input gain level")
        .bounds()
        .expect("gain bounds");
    assert!(
        gain.y1 <= f64::from(painted.bottom()) + 0.5
            && gain.y1 >= f64::from(painted.bottom()) - 16.0,
        "the card does not end under the last control: {painted:?}, {gain:?}"
    );
}

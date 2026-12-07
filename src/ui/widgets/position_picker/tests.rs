use eframe::egui;
use egui::accesskit::Toggled;
use egui::{pos2, Pos2};

use super::{moved_log, position_label, position_picker, PositionOption};
use crate::app::chain::{ChainStage, PlacementSpot};
use crate::ui::widgets::{node_named, run_frame, test_input};
use rigwerk_audio::StagePlacement;

fn positions() -> [PositionOption; 3] {
    [
        (StagePlacement::Input, "Before the pre EQ"),
        (StagePlacement::AfterEffects, "After effects"),
        (StagePlacement::Output, "After the cab"),
    ]
    .map(|(placement, label)| PositionOption {
        placement,
        label: label.to_owned(),
        hint: "What it is for.".into(),
    })
}

fn frame(
    ctx: &egui::Context,
    input: egui::RawInput,
    current: &mut StagePlacement,
) -> egui::accesskit::TreeUpdate {
    run_frame(ctx, input, |ui| {
        position_picker(ui, current, &positions());
    })
    .platform_output
    .accesskit_update
    .expect("accesskit tree")
}

fn centre(tree: &egui::accesskit::TreeUpdate, name: &str) -> Pos2 {
    let bounds = node_named(tree, name).bounds().expect("bounds");
    pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    )
}

fn click(ctx: &egui::Context, at: Pos2, current: &mut StagePlacement) {
    let mut press = test_input(None);
    press.events.push(egui::Event::PointerMoved(at));
    press.events.push(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    frame(ctx, press, current);
    let mut release = test_input(None);
    release.events.push(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::default(),
    });
    frame(ctx, release, current);
}

#[test]
fn the_button_opens_the_options_and_marks_the_current_one() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut current = StagePlacement::Input;
    let tree = frame(&ctx, test_input(None), &mut current);
    assert_eq!(
        node_named(&tree, "Stage position").value(),
        Some("Before the pre EQ")
    );

    click(&ctx, centre(&tree, "Stage position"), &mut current);
    let tree = frame(&ctx, test_input(None), &mut current);
    for name in ["Before the pre EQ", "After effects", "After the cab"] {
        let _ = node_named(&tree, name);
    }
    assert_eq!(
        node_named(&tree, "Before the pre EQ").toggled(),
        Some(Toggled::True)
    );
    assert_eq!(
        node_named(&tree, "After effects").toggled(),
        Some(Toggled::False)
    );
}

#[test]
fn hovering_lights_the_picker_border() {
    let ctx = egui::Context::default();
    let mut current = StagePlacement::Input;
    let rest = run_frame(&ctx, test_input(None), |ui| {
        position_picker(ui, &mut current, &positions());
    });
    let accent = crate::ui::theme::palette(&ctx).accent;
    assert!(!rest
        .shapes
        .iter()
        .any(|s| shape_has_stroke(&s.shape, accent)));

    ctx.enable_accesskit();
    let tree = frame(&ctx, test_input(None), &mut current);
    let at = centre(&tree, "Stage position");
    let mut input = test_input(None);
    input.events.push(egui::Event::PointerMoved(at));
    let hovered = run_frame(&ctx, input, |ui| {
        position_picker(ui, &mut current, &positions());
    });
    assert!(
        hovered
            .shapes
            .iter()
            .any(|s| shape_has_stroke(&s.shape, accent)),
        "the enabled picker kept its rest border on hover"
    );
}

fn shape_has_stroke(shape: &egui::Shape, colour: egui::Color32) -> bool {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().any(|shape| shape_has_stroke(shape, colour)),
        egui::Shape::Rect(rect) => rect.stroke.color == colour && rect.stroke.width > 0.0,
        _ => false,
    }
}

#[test]
fn choosing_an_option_changes_the_placement() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut current = StagePlacement::Input;
    let tree = frame(&ctx, test_input(None), &mut current);
    click(&ctx, centre(&tree, "Stage position"), &mut current);
    let tree = frame(&ctx, test_input(None), &mut current);
    click(&ctx, centre(&tree, "After effects"), &mut current);

    assert_eq!(current, StagePlacement::AfterEffects);
    let tree = frame(&ctx, test_input(None), &mut current);
    assert_eq!(
        node_named(&tree, "Stage position").value(),
        Some("After effects")
    );
}

#[test]
fn a_click_outside_closes_the_options() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut current = StagePlacement::Input;
    let tree = frame(&ctx, test_input(None), &mut current);
    click(&ctx, centre(&tree, "Stage position"), &mut current);
    let tree = frame(&ctx, test_input(None), &mut current);
    assert_eq!(
        node_named(&tree, "After effects").toggled(),
        Some(Toggled::False)
    );

    click(&ctx, pos2(4.0, 4.0), &mut current);
    let tree = frame(&ctx, test_input(None), &mut current);
    assert!(
        tree.nodes
            .iter()
            .all(|(_, node)| node.label() != Some("After effects")),
        "the menu is gone"
    );
    assert_eq!(current, StagePlacement::Input);
}

#[test]
fn a_spot_reads_as_its_row_and_the_log_repeats_it() {
    assert_eq!(
        position_label(PlacementSpot::Before(ChainStage::PreEq)),
        "Before the pre EQ"
    );
    assert_eq!(
        position_label(PlacementSpot::Before(ChainStage::Nam(2))),
        "Before NAM"
    );
    assert_eq!(
        position_label(PlacementSpot::After(ChainStage::Effect(0))),
        "After effects"
    );
    assert_eq!(
        position_label(PlacementSpot::After(ChainStage::Pitch)),
        "After Pitch"
    );
    assert_eq!(position_label(PlacementSpot::AtOutput), "At the output");
    assert_eq!(
        moved_log("Gate", PlacementSpot::After(ChainStage::Cab)),
        "Gate now sits after the cab."
    );
    assert_eq!(
        moved_log("Compressor", PlacementSpot::AtInput),
        "Compressor now sits at the input."
    );
}

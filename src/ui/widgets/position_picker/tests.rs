use eframe::egui;
use egui::accesskit::Toggled;
use egui::{pos2, Pos2};

use super::{position_picker, PositionOption};
use crate::ui::widgets::{node_named, run_frame, test_input};
use rigwerk_audio::StagePlacement;

const POSITIONS: [PositionOption; 3] = [
    PositionOption {
        placement: StagePlacement::Input,
        label: "Before the EQ",
        hint: "Evens the level the EQ, the amp and the effects see.",
    },
    PositionOption {
        placement: StagePlacement::AfterEffects,
        label: "After effects",
        hint: "Levels what the cab and the gate get.",
    },
    PositionOption {
        placement: StagePlacement::Output,
        label: "After the cab",
        hint: "Tames the finished sound.",
    },
];

fn frame(
    ctx: &egui::Context,
    input: egui::RawInput,
    current: &mut StagePlacement,
) -> egui::accesskit::TreeUpdate {
    run_frame(ctx, input, |ui| {
        position_picker(ui, current, &POSITIONS);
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
        Some("Before the EQ")
    );

    click(&ctx, centre(&tree, "Stage position"), &mut current);
    let tree = frame(&ctx, test_input(None), &mut current);
    for name in ["Before the EQ", "After effects", "After the cab"] {
        let _ = node_named(&tree, name);
    }
    assert_eq!(
        node_named(&tree, "Before the EQ").toggled(),
        Some(Toggled::True)
    );
    assert_eq!(
        node_named(&tree, "After effects").toggled(),
        Some(Toggled::False)
    );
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

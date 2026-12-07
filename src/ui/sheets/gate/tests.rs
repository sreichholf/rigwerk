use eframe::egui;
use egui::accesskit::Toggled;
use egui::{pos2, Event, Modifiers, Pos2};

use super::{gate_controls, gate_position_hint, gate_positions};
use crate::app::chain::{chain_stages, ChainStage};
use crate::app::presence::StagePresence;
use crate::app::{blank_app, RigWerkApp};
use crate::ui::widgets::{accesskit_frame, node_named, run_frame, test_input, StageUnit};
use rigwerk_audio::{
    EngineState, GateKey, GateSettings, NamBlockControls, NamPosition, NamStack, StagePlacement,
};

fn gate(app: &RigWerkApp) -> GateSettings {
    app.paths[0].as_ref().expect("path 0").mix.gate
}

/// One frame of the gate sheet of path 0 with `events`; returns the
/// AccessKit tree.
fn frame(
    ctx: &egui::Context,
    app: &mut RigWerkApp,
    events: Vec<Event>,
) -> egui::accesskit::TreeUpdate {
    let mut input = test_input(None);
    input.events = events;
    run_frame(ctx, input, |ui| app.gate_sheet(ui, 0))
        .platform_output
        .accesskit_update
        .expect("accesskit tree")
}

fn bounds(tree: &egui::accesskit::TreeUpdate, name: &str) -> egui::accesskit::Rect {
    node_named(tree, name).bounds().expect("bounds")
}

fn centre(tree: &egui::accesskit::TreeUpdate, name: &str) -> Pos2 {
    let bounds = bounds(tree, name);
    pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    )
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    }
}

fn sheet_context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    ctx
}

fn click(ctx: &egui::Context, app: &mut RigWerkApp, at: Pos2) {
    frame(ctx, app, vec![Event::PointerMoved(at), button(at, true)]);
    frame(ctx, app, vec![button(at, false)]);
}

#[test]
fn every_control_has_a_name() {
    let mut app = blank_app();
    let tree = accesskit_frame(|ui| app.gate_sheet(ui, 0));
    for control in &gate_controls() {
        let _ = node_named(&tree, &control.name);
    }
    for name in ["Reset", "Stage position", "Reduction"] {
        let _ = node_named(&tree, name);
    }
    assert_eq!(
        node_named(&tree, "Stage position").value(),
        Some("After the cab"),
        "the current position is the value"
    );
    assert_eq!(
        node_named(&tree, "Threshold").value(),
        Some("−48.0 dB"),
        "the value is read with the name"
    );
}

#[test]
fn clicking_a_track_sets_its_value_through_the_path() {
    let mut app = blank_app();
    let ctx = sheet_context();
    let tree = frame(&ctx, &mut app, Vec::new());
    let track = bounds(&tree, "Threshold");
    let end = pos2(track.x1 as f32 - 1.0, centre(&tree, "Threshold").y);
    click(&ctx, &mut app, end);

    let after = gate(&app);
    assert!(after.threshold_db > -48.0, "{after:?}");
    assert_eq!(after.threshold_db, (after.threshold_db * 2.0).round() / 2.0);
    let others = GateSettings {
        threshold_db: after.threshold_db,
        ..GateSettings::default()
    };
    assert_eq!(after, others, "only the threshold moved");
    let tree = frame(&ctx, &mut app, Vec::new());
    assert_eq!(
        node_named(&tree, "Threshold").value(),
        Some(StageUnit::Db.format(after.threshold_db).as_str())
    );
}

#[test]
fn the_position_moves_the_gate_and_its_chain_row() {
    let mut app = blank_app();
    assert_eq!(gate(&app).slot, StagePlacement::Output);
    let ctx = sheet_context();
    let tree = frame(&ctx, &mut app, Vec::new());
    assert_eq!(
        node_named(&tree, "Stage position").value(),
        Some("After the cab")
    );
    click(&ctx, &mut app, centre(&tree, "Stage position"));
    let tree = frame(&ctx, &mut app, Vec::new());
    click(&ctx, &mut app, centre(&tree, "Before NAM"));

    assert_eq!(gate(&app).slot, StagePlacement::BeforeEffects);
    let path = app.paths[0].as_ref().unwrap();
    let stages = chain_stages(
        1,
        gate(&app).slot,
        path.mix.compressor.slot,
        &path.nam_stack(),
        false,
        &path.shown,
    );
    assert_eq!(
        stages.iter().position(|stage| *stage == ChainStage::Gate),
        Some(4),
        "the gate follows Pre EQ"
    );
    let tree = frame(&ctx, &mut app, Vec::new());
    assert_eq!(
        node_named(&tree, "Stage position").value(),
        Some("Before NAM")
    );
}

#[test]
fn the_key_choice_sets_what_the_gate_listens_to() {
    let mut app = blank_app();
    assert_eq!(gate(&app).key, GateKey::Signal);
    let ctx = sheet_context();
    let tree = frame(&ctx, &mut app, Vec::new());
    assert_eq!(
        node_named(&tree, "Gated signal").toggled(),
        Some(Toggled::True)
    );
    click(&ctx, &mut app, centre(&tree, "Dry input"));

    assert_eq!(
        gate(&app),
        GateSettings {
            key: GateKey::Input,
            ..GateSettings::default()
        },
        "only the key moved"
    );
    let tree = frame(&ctx, &mut app, Vec::new());
    assert_eq!(
        node_named(&tree, "Dry input").toggled(),
        Some(Toggled::True)
    );
}

#[test]
fn reset_restores_the_defaults_and_keeps_on_off() {
    for enabled in [true, false] {
        let mut app = blank_app();
        app.select_path(0);
        let edited = GateSettings {
            enabled,
            slot: StagePlacement::BeforeEffects,
            key: GateKey::Input,
            threshold_db: -30.0,
            range_db: -20.0,
            hysteresis_db: 12.0,
            attack_ms: 8.0,
            release_ms: 600.0,
            hold_ms: 300.0,
        };
        app.set_path_gate(edited);
        let ctx = sheet_context();
        let tree = frame(&ctx, &mut app, Vec::new());
        click(&ctx, &mut app, centre(&tree, "Reset"));

        assert_eq!(
            gate(&app),
            GateSettings {
                enabled,
                ..GateSettings::default()
            }
        );
    }
}

#[test]
fn the_meter_reads_the_gate_reduction() {
    let mut app = blank_app();
    app.select_path(0);
    app.set_path_gate(GateSettings {
        enabled: true,
        ..GateSettings::default()
    });
    app.snapshot.gate_reduction_db[0] = 24.0;
    let tree = accesskit_frame(|ui| app.gate_sheet(ui, 0));
    assert_eq!(
        node_named(&tree, "Reduction").value(),
        Some("0.0 dB"),
        "stopped, the meter is empty"
    );
    app.engine.state = EngineState::Running;
    let tree = accesskit_frame(|ui| app.gate_sheet(ui, 0));
    assert_eq!(node_named(&tree, "Reduction").value(), Some("−24.0 dB"));
}

#[test]
fn a_bypassed_gate_reads_no_reduction() {
    let mut app = blank_app();
    app.engine.state = EngineState::Running;
    app.snapshot.gate_reduction_db[0] = 24.0;
    assert!(!gate(&app).enabled);
    let tree = accesskit_frame(|ui| app.gate_sheet(ui, 0));
    assert_eq!(node_named(&tree, "Reduction").value(), Some("0.0 dB"));
}

#[test]
fn a_missing_path_draws_nothing() {
    let mut app = blank_app();
    let before = app.paths.clone();
    let _ = accesskit_frame(|ui| app.gate_sheet(ui, 3));
    assert_eq!(app.paths, before);
}

#[test]
fn hover_texts_keep_the_cards_explanations() {
    assert!(gate_position_hint(StagePlacement::BeforeEffects).contains("single-coil"));
    assert!(gate_position_hint(StagePlacement::Output).contains("idle roar"));
    let controls = gate_controls();
    let hints: Vec<&str> = controls
        .iter()
        .map(|control| control.hint.as_ref())
        .collect();
    assert!(hints[0].starts_with("Open threshold"));
    assert!(hints[2].contains("Stops chatter"));
    assert!(hints[5].contains("close threshold"));
}

#[test]
fn labels_follow_the_rows_the_path_shows() {
    let all = StagePresence::default();
    let labels = |nam: &NamStack, shown: StagePresence| {
        gate_positions(nam, false, &shown).map(|option| option.label)
    };
    let empty = NamStack::default();
    assert_eq!(labels(&empty, all), ["Before NAM", "After the cab"]);
    let mut post = NamStack::default();
    post.push(NamBlockControls {
        position: NamPosition::Post,
        ..NamBlockControls::default()
    });
    assert_eq!(labels(&post, all), ["Before effects", "After the cab"]);
    assert_eq!(
        labels(&post, StagePresence { cab: false, ..all }),
        ["Before effects", "After NAM"]
    );
    assert_eq!(
        labels(&empty, StagePresence { cab: false, ..all }),
        ["Before NAM", "Before the post EQ"]
    );
    assert_eq!(
        labels(
            &empty,
            StagePresence {
                pre_eq: false,
                ..all
            }
        ),
        ["Before NAM", "After the cab"]
    );
}

#[test]
fn a_move_logs_the_label_the_picker_shows() {
    let mut app = blank_app();
    let ctx = sheet_context();
    for target in ["Before NAM", "After the cab"] {
        let tree = frame(&ctx, &mut app, Vec::new());
        click(&ctx, &mut app, centre(&tree, "Stage position"));
        let tree = frame(&ctx, &mut app, Vec::new());
        click(&ctx, &mut app, centre(&tree, target));
        let tree = frame(&ctx, &mut app, Vec::new());
        let label = node_named(&tree, "Stage position").value().expect("label");
        assert_eq!(label, target);
        let (first, rest) = label.split_at(1);
        assert_eq!(
            app.log.last().map(|entry| entry.text.as_str()),
            Some(format!("Gate now sits {}{rest}.", first.to_lowercase()).as_str())
        );
    }
}

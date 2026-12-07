use eframe::egui;
use egui::{pos2, Event, Modifiers, Pos2};

use super::{
    comp_controls, compressor_position_hint, compressor_positions, reset_compressor, row_mark,
};
use crate::app::chain::{chain_stages, ChainStage};
use crate::app::presence::StagePresence;
use crate::app::{blank_app, RigWerkApp};
use crate::ui::widgets::{accesskit_frame, node_named, run_frame, test_input, StageUnit};
use rigwerk_audio::{CompressorSettings, EngineState, NamStack, StagePlacement};

fn compressor(app: &RigWerkApp) -> CompressorSettings {
    app.paths[0].as_ref().expect("path 0").mix.compressor
}

/// One frame of the compressor sheet of path 0 with `events`; returns the
/// AccessKit tree.
fn frame(
    ctx: &egui::Context,
    app: &mut RigWerkApp,
    events: Vec<Event>,
) -> egui::accesskit::TreeUpdate {
    let mut input = test_input(None);
    input.events = events;
    run_frame(ctx, input, |ui| app.compressor_sheet(ui, 0))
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

fn comp_position(app: &RigWerkApp, effects: usize) -> usize {
    chain_stages(
        effects,
        StagePlacement::Output,
        compressor(app).slot,
        &app.paths[0].as_ref().unwrap().nam_stack(),
        false,
        &app.paths[0].as_ref().unwrap().shown,
    )
    .iter()
    .position(|stage| *stage == ChainStage::Comp)
    .expect("a compressor row")
}

#[test]
fn every_control_has_a_name() {
    let mut app = blank_app();
    let tree = accesskit_frame(|ui| app.compressor_sheet(ui, 0));
    for control in &comp_controls() {
        let _ = node_named(&tree, &control.name);
    }
    for name in ["Reset", "Stage position", "Reduction"] {
        let _ = node_named(&tree, name);
    }
    assert_eq!(
        node_named(&tree, "Stage position").value(),
        Some("Before the pre EQ"),
        "the current position is the value"
    );
    assert_eq!(
        node_named(&tree, "Threshold").value(),
        Some("−20.0 dB"),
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

    let after = compressor(&app);
    assert!(after.threshold_db > -20.0, "{after:?}");
    assert_eq!(after.threshold_db, (after.threshold_db * 2.0).round() / 2.0);
    let others = CompressorSettings {
        threshold_db: after.threshold_db,
        ..CompressorSettings::default()
    };
    assert_eq!(after, others, "only the threshold moved");
    let tree = frame(&ctx, &mut app, Vec::new());
    assert_eq!(
        node_named(&tree, "Threshold").value(),
        Some(StageUnit::Db.format(after.threshold_db).as_str())
    );
}

#[test]
fn the_position_moves_the_compressor_and_its_chain_row() {
    let mut app = blank_app();
    assert_eq!(compressor(&app).slot, StagePlacement::Input);
    let ctx = sheet_context();
    let tree = frame(&ctx, &mut app, Vec::new());
    assert_eq!(
        node_named(&tree, "Stage position").value(),
        Some("Before the pre EQ")
    );
    assert_eq!(comp_position(&app, 1), 2, "after Pitch, before Pre EQ");

    click(&ctx, &mut app, centre(&tree, "Stage position"));
    let tree = frame(&ctx, &mut app, Vec::new());
    click(&ctx, &mut app, centre(&tree, "After effects"));
    assert_eq!(compressor(&app).slot, StagePlacement::AfterEffects);
    assert_eq!(
        comp_position(&app, 1),
        5,
        "after the effects, before the cab"
    );

    let tree = frame(&ctx, &mut app, Vec::new());
    click(&ctx, &mut app, centre(&tree, "Stage position"));
    let tree = frame(&ctx, &mut app, Vec::new());
    click(&ctx, &mut app, centre(&tree, "After the cab"));
    assert_eq!(compressor(&app).slot, StagePlacement::Output);
    assert_eq!(comp_position(&app, 1), 6, "after the cab, before the gate");
    let tree = frame(&ctx, &mut app, Vec::new());
    assert_eq!(
        node_named(&tree, "Stage position").value(),
        Some("After the cab")
    );
}

#[test]
fn the_input_follows_the_pre_eq() {
    let mut app = blank_app();
    app.select_path(0);
    let mut gate = app.paths[0].as_ref().expect("path 0").mix.gate;
    gate.slot = StagePlacement::BeforeEffects;
    app.set_path_gate(gate);
    app.set_path_presence(0, ChainStage::PreEq, false);
    let ctx = sheet_context();
    let tree = frame(&ctx, &mut app, Vec::new());
    assert_eq!(
        node_named(&tree, "Stage position").value(),
        Some("After Pitch"),
        "Before NAM is the gate's spot"
    );

    let path = app.paths[0].as_ref().expect("path 0");
    let stages = chain_stages(
        1,
        path.mix.gate.slot,
        path.mix.compressor.slot,
        &path.nam_stack(),
        false,
        &path.shown,
    );
    let comp = stages
        .iter()
        .position(|stage| *stage == ChainStage::Comp)
        .expect("a compressor row");
    let gate = stages
        .iter()
        .position(|stage| *stage == ChainStage::Gate)
        .expect("a gate row");
    assert_eq!(gate, comp + 1, "the compressor still precedes the gate");
    assert!(!stages.contains(&ChainStage::PreEq));

    app.set_path_presence(0, ChainStage::PreEq, true);
    let tree = frame(&ctx, &mut app, Vec::new());
    assert_eq!(
        node_named(&tree, "Stage position").value(),
        Some("Before the pre EQ")
    );
    let path = app.paths[0].as_ref().expect("path 0");
    let stages = chain_stages(
        1,
        path.mix.gate.slot,
        path.mix.compressor.slot,
        &path.nam_stack(),
        false,
        &path.shown,
    );
    assert_eq!(
        stages.iter().position(|stage| *stage == ChainStage::PreEq),
        Some(comp + 1),
        "the EQ sits between the compressor and the gate"
    );
    assert_eq!(
        stages.iter().position(|stage| *stage == ChainStage::Gate),
        Some(comp + 2)
    );
}

#[test]
fn reset_restores_the_defaults_and_keeps_on_off() {
    for enabled in [true, false] {
        let mut app = blank_app();
        app.select_path(0);
        let edited = CompressorSettings {
            enabled,
            slot: StagePlacement::Output,
            threshold_db: -6.0,
            ratio: 12.0,
            attack_ms: 40.0,
            release_ms: 800.0,
            knee_db: 12.0,
            makeup_db: 9.0,
        };
        app.set_path_compressor(edited);
        let ctx = sheet_context();
        let tree = frame(&ctx, &mut app, Vec::new());
        click(&ctx, &mut app, centre(&tree, "Reset"));

        assert_eq!(
            compressor(&app),
            CompressorSettings {
                enabled,
                ..CompressorSettings::default()
            }
        );
        assert_eq!(reset_compressor(edited), compressor(&app));
    }
}

#[test]
fn the_meter_reads_the_compressor_reduction() {
    let mut app = blank_app();
    app.select_path(0);
    app.set_path_compressor(CompressorSettings {
        enabled: true,
        ..CompressorSettings::default()
    });
    app.snapshot.compressor_reduction_db[0] = 12.0;
    let tree = accesskit_frame(|ui| app.compressor_sheet(ui, 0));
    assert_eq!(
        node_named(&tree, "Reduction").value(),
        Some("0.0 dB"),
        "stopped, the meter is empty"
    );
    app.engine.state = EngineState::Running;
    let tree = accesskit_frame(|ui| app.compressor_sheet(ui, 0));
    assert_eq!(node_named(&tree, "Reduction").value(), Some("−12.0 dB"));
}

#[test]
fn a_bypassed_compressor_reads_no_reduction() {
    let mut app = blank_app();
    app.engine.state = EngineState::Running;
    app.snapshot.compressor_reduction_db[0] = 12.0;
    assert!(!compressor(&app).enabled);
    let tree = accesskit_frame(|ui| app.compressor_sheet(ui, 0));
    assert_eq!(node_named(&tree, "Reduction").value(), Some("0.0 dB"));
}

#[test]
fn a_missing_path_draws_nothing() {
    let mut app = blank_app();
    let before = app.paths.clone();
    let _ = accesskit_frame(|ui| app.compressor_sheet(ui, 3));
    assert_eq!(app.paths, before);
}

#[test]
fn the_row_mark_is_the_ratio() {
    assert_eq!(row_mark(CompressorSettings::default()), "4:1");
    assert_eq!(
        row_mark(CompressorSettings {
            ratio: 8.0,
            ..CompressorSettings::default()
        }),
        "8:1"
    );
}

#[test]
fn hover_texts_name_no_neighbour() {
    for slot in [
        StagePlacement::Input,
        StagePlacement::AfterEffects,
        StagePlacement::Output,
    ] {
        let hint = compressor_position_hint(slot);
        for neighbour in ["EQ", "cab", "gate", "amp", "NAM"] {
            assert!(!hint.contains(neighbour), "{hint:?}");
        }
    }
    let controls = comp_controls();
    let hints: Vec<&str> = controls
        .iter()
        .map(|control| control.hint.as_ref())
        .collect();
    assert!(hints[0].starts_with("Level above"));
    assert!(hints[1].contains("4:1"));
    assert!(hints[4].starts_with("Width"));
    assert!(hints[5].starts_with("Level added"));
}

#[test]
fn labels_follow_the_rows_the_path_shows() {
    let labels = |shown: StagePresence| {
        compressor_positions(&NamStack::default(), false, &shown).map(|option| option.label)
    };
    let all = StagePresence::default();
    assert_eq!(
        labels(all),
        ["Before the pre EQ", "After effects", "After the cab"]
    );
    assert_eq!(
        labels(StagePresence {
            pre_eq: false,
            ..all
        }),
        ["After Pitch", "After effects", "After the cab"]
    );
    assert_eq!(
        labels(StagePresence { cab: false, ..all }),
        ["Before the pre EQ", "After effects", "Before the post EQ"]
    );
    assert_eq!(
        labels(StagePresence {
            cab: false,
            post_eq: false,
            pre_eq: false,
            pitch: false,
            double: false,
            ..all
        }),
        ["At the input", "After effects", "At the output"]
    );
}

#[test]
fn a_move_logs_the_label_the_picker_shows() {
    let mut app = blank_app();
    let ctx = sheet_context();
    for target in ["After effects", "After the cab", "Before the pre EQ"] {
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
            Some(format!("Compressor now sits {}{rest}.", first.to_lowercase()).as_str())
        );
    }
}

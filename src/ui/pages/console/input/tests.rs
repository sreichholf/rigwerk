use eframe::egui;
use egui::accesskit::{Action, ActionData, ActionRequest, TreeId};

use super::position_bar;
use crate::app::blank_app;
use crate::ui::theme::{configure_style, palette};
use crate::ui::widgets::{accesskit_frame, node_named, run_frame, test_input};
use rigwerk_audio::EngineState;

#[test]
fn the_focused_file_position_seeks_with_arrow_keys() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let frame = run_frame(&ctx, test_input(None), |ui| {
        assert_eq!(position_bar(ui, 0.5, true, "0:30 / 1:00"), None);
    });
    let tree = frame
        .platform_output
        .accesskit_update
        .expect("AccessKit tree");
    let target_node = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("File position"))
        .map(|(id, _)| *id)
        .expect("file position");
    let mut input = test_input(None);
    input
        .events
        .push(egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Focus,
            target_node,
            target_tree: TreeId::ROOT,
            data: None,
        }));
    let _ = run_frame(&ctx, input, |ui| {
        position_bar(ui, 0.5, true, "0:30 / 1:00");
    });
    let _ = run_frame(&ctx, test_input(Some(egui::Key::ArrowRight)), |ui| {
        assert_eq!(position_bar(ui, 0.5, true, "0:30 / 1:00"), Some(0.51));
    });
    let _ = run_frame(&ctx, test_input(Some(egui::Key::ArrowLeft)), |ui| {
        assert_eq!(position_bar(ui, 0.5, true, "0:30 / 1:00"), Some(0.49));
    });
}

#[test]
fn file_position_handles_accesskit_seek_actions() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let frame = run_frame(&ctx, test_input(None), |ui| {
        position_bar(ui, 0.5, true, "0:30 / 1:00");
    });
    let tree = frame
        .platform_output
        .accesskit_update
        .expect("AccessKit tree");
    let (target_node, node) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("File position"))
        .expect("file position");
    assert_eq!(node.role(), egui::Role::Slider);
    assert_eq!(node.numeric_value(), Some(0.5));
    assert_eq!(node.value(), Some("0:30 / 1:00"));
    for (action, data, expected) in [
        (Action::Increment, None, 0.51),
        (Action::Decrement, None, 0.49),
        (Action::SetValue, Some(ActionData::NumericValue(0.75)), 0.75),
    ] {
        assert!(node.supports_action(action));
        let mut input = test_input(None);
        input
            .events
            .push(egui::Event::AccessKitActionRequest(ActionRequest {
                action,
                target_node: *target_node,
                target_tree: TreeId::ROOT,
                data,
            }));
        let _ = run_frame(&ctx, input, |ui| {
            assert_eq!(position_bar(ui, 0.5, true, "0:30 / 1:00"), Some(expected));
        });
    }
}

#[test]
fn file_position_has_no_seek_actions_without_a_file() {
    let tree = accesskit_frame(|ui| {
        assert_eq!(position_bar(ui, 0.0, false, "0:00 / 0:00"), None);
    });
    let node = node_named(&tree, "File position");
    assert!(node.is_disabled());
    assert!(!node.supports_action(Action::Increment));
    assert!(!node.supports_action(Action::SetValue));
}

#[test]
fn the_strip_scope_draws_the_input_and_not_the_gated_output() {
    let mut app = blank_app();
    app.engine.state = EngineState::Running;
    app.meters.scope_in.fill(0.5);
    // A closed gate: the output lane is silent while the input plays.
    app.meters.scope_out.fill(0.0);
    let ctx = egui::Context::default();
    configure_style(&ctx);
    let mut rect = egui::Rect::NOTHING;
    let frame = run_frame(&ctx, test_input(None), |ui| {
        rect = app.mini_scope(ui).rect;
    });
    let meter = palette(&ctx).meter;
    let traces: Vec<&egui::epaint::PathShape> = frame
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Path(path) => Some(path),
            _ => None,
        })
        .collect();
    assert_eq!(traces.len(), 1, "the strip scope drew the output as well");
    assert_eq!(
        traces[0].stroke.color,
        egui::epaint::ColorMode::Solid(meter)
    );
    assert!(
        traces[0]
            .points
            .iter()
            .all(|point| point.y < rect.center().y),
        "the trace is not the input"
    );
}

#[test]
fn the_strip_scope_magnifies_a_quiet_input_and_says_how_far() {
    let mut app = blank_app();
    app.engine.state = EngineState::Running;
    app.meters.scope_in.fill(0.1);
    app.meters.scope_zoom_db = 18.0;
    let ctx = egui::Context::default();
    configure_style(&ctx);
    let mut rect = egui::Rect::NOTHING;
    let frame = run_frame(&ctx, test_input(None), |ui| {
        rect = app.mini_scope(ui).rect;
    });
    let trace = frame
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            egui::Shape::Path(path) => Some(path),
            _ => None,
        })
        .expect("a trace");
    let expected = rect.center().y - 0.1 * app.meters.scope_zoom() * rect.height() * 0.45;
    assert!((trace.points[0].y - expected).abs() < 0.01);
    let tree = accesskit_frame(|ui| {
        app.mini_scope(ui);
    });
    assert_eq!(node_named(&tree, "Scope").value(), Some("×8"));
}

#[test]
fn the_strip_scope_at_true_scale_has_no_label() {
    let mut app = blank_app();
    app.engine.state = EngineState::Running;
    let tree = accesskit_frame(|ui| {
        app.mini_scope(ui);
    });
    assert_eq!(node_named(&tree, "Scope").value(), None);
}

#[test]
fn the_strip_scope_reads_demo_on_the_demo_device() {
    let mut app = blank_app();
    app.engine.state = EngineState::Preview;
    app.meters.scope_zoom_db = 18.0;
    let tree = accesskit_frame(|ui| {
        app.mini_scope(ui);
    });
    assert_eq!(node_named(&tree, "Scope").value(), Some("Demo"));
}

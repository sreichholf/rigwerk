use eframe::egui;
use egui::accesskit::Toggled;
use egui::{pos2, Event, Modifiers, Pos2};

use super::{reset_double, row_mark, use_hint};
use crate::app::screen::Sheet;
use crate::app::{blank_app, RigWerkApp};
use crate::ui::widgets::{node_named, run_frame, test_input};
use rigwerk_audio::{DoubleSettings, DOUBLE_MAX_DELAY_MS};

fn double(app: &RigWerkApp) -> DoubleSettings {
    app.paths[0].as_ref().expect("path 0").mix.double
}

fn frame(
    ctx: &egui::Context,
    app: &mut RigWerkApp,
    events: Vec<Event>,
    draw: fn(&mut RigWerkApp, &mut egui::Ui),
) -> egui::accesskit::TreeUpdate {
    let mut input = test_input(None);
    input.events = events;
    run_frame(ctx, input, |ui| draw(app, ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree")
}

fn body(app: &mut RigWerkApp, ui: &mut egui::Ui) {
    app.double_sheet(ui, 0);
}

fn header(app: &mut RigWerkApp, ui: &mut egui::Ui) {
    app.sheet_header(ui);
}

fn sheet_context() -> egui::Context {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    ctx
}

fn centre(tree: &egui::accesskit::TreeUpdate, name: &str) -> Pos2 {
    let bounds = node_named(tree, name).bounds().expect("bounds");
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

fn click(
    ctx: &egui::Context,
    app: &mut RigWerkApp,
    name: &str,
    draw: fn(&mut RigWerkApp, &mut egui::Ui),
) {
    let tree = frame(ctx, app, Vec::new(), draw);
    let at = centre(&tree, name);
    frame(
        ctx,
        app,
        vec![Event::PointerMoved(at), button(at, true)],
        draw,
    );
    frame(ctx, app, vec![button(at, false)], draw);
}

#[test]
fn the_row_shows_the_delay_while_on() {
    let on = DoubleSettings {
        enabled: true,
        delay_ms: 23.4,
        ..DoubleSettings::default()
    };
    assert_eq!(row_mark(on), "23 ms");
    assert_eq!(
        row_mark(DoubleSettings {
            enabled: false,
            ..on
        }),
        "Off"
    );
}

#[test]
fn reset_keeps_on_and_off() {
    let edited = DoubleSettings {
        enabled: true,
        delay_ms: 40.0,
        drift_ms: 0.5,
    };
    assert_eq!(
        reset_double(edited),
        DoubleSettings {
            enabled: true,
            ..DoubleSettings::default()
        }
    );
}

#[test]
fn the_sheet_shows_delay_drift_and_what_it_is_for() {
    let mut app = blank_app();
    let ctx = sheet_context();
    let tree = frame(&ctx, &mut app, Vec::new(), body);
    assert_eq!(node_named(&tree, "Delay").value(), Some("20 ms"));
    assert_eq!(node_named(&tree, "Drift").value(), Some("2.0 ms"));
    let hint = use_hint();
    assert!(
        tree.nodes
            .iter()
            .any(|(_, node)| node.label() == Some(hint.as_ref())
                || node.value() == Some(hint.as_ref())),
        "what the double is for"
    );
}

#[test]
fn the_header_switches_the_stage_on_and_off() {
    let mut app = blank_app();
    app.open_sheet(Sheet::Double { path: 0 });
    let ctx = sheet_context();
    let tree = frame(&ctx, &mut app, Vec::new(), header);
    let _ = node_named(&tree, "Double");
    assert_eq!(node_named(&tree, "Off").toggled(), Some(Toggled::True));

    click(&ctx, &mut app, "On", header);
    assert!(double(&app).enabled);
    assert!(app.stage_on(0, crate::app::chain::ChainStage::Double));
    assert_eq!(app.engine.shared.path(0).mix().double, double(&app));
    click(&ctx, &mut app, "Off", header);
    assert!(!double(&app).enabled);
}

#[test]
fn reset_restores_the_defaults_through_the_path() {
    let mut app = blank_app();
    app.set_path_double(DoubleSettings {
        enabled: true,
        delay_ms: DOUBLE_MAX_DELAY_MS,
        drift_ms: 0.0,
    });
    let ctx = sheet_context();
    click(&ctx, &mut app, "Reset", body);
    assert_eq!(
        double(&app),
        DoubleSettings {
            enabled: true,
            ..DoubleSettings::default()
        }
    );
    assert_eq!(app.engine.shared.path(0).mix().double, double(&app));
}

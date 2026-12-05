use std::time::Instant;

use eframe::egui;
use eframe::App as _;
use egui::Key;

use super::confirm_clears;
use crate::app::blank_app;
use crate::app::calibration::CalibrationPhase;
use crate::app::latency::LoopbackKind;
use crate::app::screen::{ConfirmAction, Drawer, Sheet};
use crate::ui::widgets::{run_frame, test_input};

#[test]
fn an_armed_confirm_survives_the_frame_that_armed_it() {
    assert!(!confirm_clears(true, Some(7), 7, true));
}

#[test]
fn a_press_on_a_later_frame_clears_the_armed_confirm() {
    assert!(confirm_clears(true, Some(7), 8, true));
    assert!(confirm_clears(true, Some(7), 99, true));
}

#[test]
fn no_press_keeps_the_armed_confirm() {
    assert!(!confirm_clears(true, Some(7), 8, false));
}

#[test]
fn an_unarmed_confirm_never_clears() {
    assert!(!confirm_clears(false, None, 8, true));
    assert!(!confirm_clears(false, Some(7), 8, true));
}

#[test]
fn escape_cancels_an_armed_confirm_and_keeps_the_sheet_open() {
    let ctx = egui::Context::default();
    let mut app = blank_app();
    app.open_sheet(Sheet::Path { path: 0 });
    app.arm_confirm(ConfirmAction::RemovePath(0));
    let mut frame = eframe::Frame::_new_kittest();
    let _ = run_frame(&ctx, test_input(None), |ui| {
        app.ui(ui, &mut frame);
    });
    assert!(app.confirm_armed(ConfirmAction::RemovePath(0)));

    let _ = run_frame(&ctx, test_input(Some(Key::Escape)), |ui| {
        app.ui(ui, &mut frame);
    });

    assert!(
        !app.confirm_armed(ConfirmAction::RemovePath(0)),
        "Escape took the armed confirm"
    );
    assert_eq!(
        app.chrome.sheet,
        Some(Sheet::Path { path: 0 }),
        "the confirm is the innermost thing; the sheet stays"
    );
}

#[test]
fn a_press_away_from_the_armed_control_cancels_the_confirm() {
    let ctx = egui::Context::default();
    let mut app = blank_app();
    app.arm_confirm(ConfirmAction::RemovePath(0));
    let mut frame = eframe::Frame::_new_kittest();
    let _ = run_frame(&ctx, test_input(None), |ui| {
        app.ui(ui, &mut frame);
    });
    assert!(app.confirm_armed(ConfirmAction::RemovePath(0)));

    let pos = egui::pos2(400.0, 300.0);
    let mut press = test_input(None);
    press.events.push(egui::Event::PointerMoved(pos));
    press.events.push(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    let _ = run_frame(&ctx, press, |ui| {
        app.ui(ui, &mut frame);
    });

    assert!(
        !app.confirm_armed(ConfirmAction::RemovePath(0)),
        "a press away from the armed control cancels it"
    );
}

/// The calibration window consumes its own Escape before `handle_shell_keys`,
/// so Esc does not also close the overlay underneath.
#[test]
fn escape_closes_the_calibration_panel_before_the_overlay_below() {
    let ctx = egui::Context::default();
    let mut app = blank_app();
    let conditions = app.latency_conditions();
    app.calibration.open = true;
    app.calibration.phase = CalibrationPhase::Measuring {
        started: Instant::now(),
        conditions,
        loopback: LoopbackKind::Cable,
    };
    app.chrome.drawer = Some(Drawer::Issues);
    app.show_about = true;
    app.chrome.sheet = Some(Sheet::Scope);

    let mut frame = eframe::Frame::_new_kittest();
    run_frame(&ctx, test_input(Some(Key::Escape)), |ui| {
        app.ui(ui, &mut frame);
    });

    assert!(!app.calibration.open, "the panel closed");
    assert_eq!(
        app.calibration.phase,
        CalibrationPhase::Idle,
        "the measurement was cancelled"
    );
    assert_eq!(
        app.chrome.drawer,
        Some(Drawer::Issues),
        "the drawer is below the panel and stays"
    );
    assert!(app.show_about, "About is below the panel and stays");
    assert_eq!(app.chrome.sheet, Some(Sheet::Scope), "the sheet stays");
}

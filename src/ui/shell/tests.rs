use eframe::egui;
use egui::{pos2, vec2, Event, Key, Modifiers, Pos2};

use crate::app::blank_app;
use crate::app::issues::{AlertBody, IssueKey, StopReason};
use crate::app::screen::{format_ms, Drawer, SetupSection, Sheet};
use crate::app::Page;
use crate::ui::widgets::{accesskit_frame, node_named, run_frame, test_input};
use rigwerk_audio::CallbackFailure;

use super::{rates_label, title_bar_fit, TitleBarFit, TitleBarWidths};

#[test]
fn the_title_bar_names_mute_setup_and_the_tuner_but_no_classic_menu() {
    let mut app = blank_app();
    let heard = app.heard_estimate();
    let tree = accesskit_frame(|ui| app.title_bar(ui, &heard));
    let _ = node_named(&tree, "Mute");
    let _ = node_named(&tree, "Setup");
    let _ = node_named(&tree, "Tuner");
    let _ = node_named(&tree, "RigWerk");
    let _ = node_named(&tree, "What the take records");
    let _ = node_named(&tree, "Tempo, rhythm and level");
    assert!(
        tree.nodes
            .iter()
            .all(|(_, node)| node.label() != Some("Classic ▸")),
        "the classic menu is gone"
    );
}

#[test]
fn the_title_bar_marks_only_the_current_view() {
    let mut app = blank_app();
    app.chrome.board = true;
    let heard = app.heard_estimate();
    for (page, current) in [
        (Page::Console, "Board"),
        (Page::Tuner, "Tuner"),
        (Page::Setup, "Setup"),
    ] {
        app.page = page;
        let tree = accesskit_frame(|ui| app.title_bar(ui, &heard));
        for label in ["Mixer", "Board", "Tuner", "Setup"] {
            use egui::accesskit::Toggled;
            let expected = if label == current {
                Toggled::True
            } else {
                Toggled::False
            };
            assert_eq!(
                node_named(&tree, label).toggled(),
                Some(expected),
                "{label}"
            );
        }
    }
}

fn bar_widths(available: f32, session: f32) -> TitleBarWidths {
    TitleBarWidths {
        available,
        core: 600.0,
        session,
        latency: 60.0,
        beat: 20.0,
        session_floor: 10.0,
    }
}

#[test]
fn the_title_bar_keeps_the_name_then_drops_the_beat_then_the_latency() {
    let wide = title_bar_fit(bar_widths(1000.0, 120.0));
    assert_eq!(
        wide,
        TitleBarFit {
            session: 120.0,
            show_beat: true,
            show_latency: true,
        }
    );

    // Longer than the room, so only the name is cut.
    let long = title_bar_fit(bar_widths(900.0, 300.0));
    assert_eq!(
        long,
        TitleBarFit {
            session: 220.0,
            show_beat: true,
            show_latency: true,
        }
    );

    // The beat's room buys the floor with the latency still shown.
    let narrow = title_bar_fit(bar_widths(675.0, 300.0));
    assert_eq!(
        narrow,
        TitleBarFit {
            session: 15.0,
            show_beat: false,
            show_latency: true,
        }
    );

    // Both go; the core is untouched and still fits.
    let narrowest = title_bar_fit(bar_widths(650.0, 300.0));
    assert_eq!(
        narrowest,
        TitleBarFit {
            session: 50.0,
            show_beat: false,
            show_latency: false,
        }
    );
}

/// The title bar as the frame draws it at 1040 pt, narrower than the
/// 1280 × 720 minimum at the 120 % *Size* cap (about 1067 pt).  The panel's
/// own 12 pt side margins are inside it.
fn title_bar_at(app: &mut crate::app::RigWerkApp) -> egui::accesskit::TreeUpdate {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::ui::theme::configure_style(&ctx);
    let heard = app.heard_estimate();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1040.0, 700.0),
        )),
        ..Default::default()
    };
    run_frame(&ctx, input, |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| app.title_bar(ui, &heard));
    })
    .platform_output
    .accesskit_update
    .expect("accesskit tree")
}

/// The session node's label, whether the full name or its ellipsis.
fn session_shown(tree: &egui::accesskit::TreeUpdate, full: &str) -> Option<String> {
    tree.nodes
        .iter()
        .filter_map(|(_, node)| node.label())
        .find(|label| {
            full.starts_with(label.trim_end_matches('…'))
                && (*label == full || label.ends_with('…'))
        })
        .map(str::to_owned)
}

#[test]
fn a_title_bar_without_room_for_a_full_button_hides_the_session() {
    let mut widths = bar_widths(620.0, 300.0);
    widths.session_floor = 32.0;
    let fit = title_bar_fit(widths);
    assert_eq!(fit.session, 0.0);
    assert!(!fit.show_beat && !fit.show_latency);

    let mut widths = bar_widths(692.0, 300.0);
    widths.session_floor = 32.0;
    let fit = title_bar_fit(widths);
    assert_eq!(fit.session, 32.0);
    assert!(!fit.show_beat && fit.show_latency);
}

#[test]
fn the_session_floor_is_a_whole_bar_button() {
    let app = blank_app();
    let ctx = egui::Context::default();
    crate::ui::theme::configure_style(&ctx);
    let heard = app.heard_estimate();
    let mut floor = 0.0;
    let _ = run_frame(&ctx, test_input(None), |ui| {
        floor = app
            .title_bar_widths(ui, &heard, &["Mixer", "Board", "Tuner", "Setup"])
            .session_floor;
    });
    assert!(floor >= super::BAR_BUTTON_MIN, "{floor}");
}

#[test]
fn a_hidden_session_button_drops_a_save_as_draft() {
    let mut app = blank_app();
    app.chrome.session_draft = Some(crate::app::screen::SessionDraft::SaveAs("Take".to_owned()));
    app.chrome.open_session_menu = true;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::ui::theme::configure_style(&ctx);
    let heard = app.heard_estimate();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(600.0, 700.0),
        )),
        ..Default::default()
    };
    let tree = run_frame(&ctx, input, |ui| app.title_bar(ui, &heard))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let full = app.session_label();
    assert_eq!(session_shown(&tree, &full), None, "the session button drew");
    assert!(!app.chrome.open_session_menu);
    assert_eq!(app.chrome.session_draft, None);
}

#[test]
fn the_minimum_window_keeps_the_title_bar_controls() {
    let mut app = blank_app();
    app.metronome_running = true;
    app.snapshot.metronome_beat = 1;
    let tree = title_bar_at(&mut app);
    let mut right = 0.0;
    for label in ["Start bridge", "Mixer", "Board", "Tuner", "Setup", "Mute"] {
        let bounds = node_named(&tree, label).bounds().expect("title bar bounds");
        assert!(
            bounds.x0 >= right && bounds.x1 <= 1040.0,
            "{label}: {bounds:?}"
        );
        right = bounds.x1;
    }
    let session = app.session_label();
    assert!(
        session_shown(&tree, &session).is_some(),
        "the session label is on the bar"
    );
    let _ = node_named(&tree, &app.metronome_label(true));
}

#[test]
fn a_long_session_name_is_shortened_without_losing_the_controls() {
    let mut app = blank_app();
    let name: String = "Lead guitar with the big pedalboard and both amps and cabinet"
        .chars()
        .take(60)
        .collect();
    assert_eq!(name.chars().count(), 60);
    app.session_name = name;
    let full = app.session_label();
    let tree = title_bar_at(&mut app);
    let shown = session_shown(&tree, &full).expect("the session label is on the bar");
    assert!(
        shown.ends_with('…'),
        "the long name is shortened: {shown:?}"
    );
    for label in ["Start bridge", "Mixer", "Board", "Tuner", "Setup", "Mute"] {
        let _ = node_named(&tree, label);
    }
}

#[test]
fn the_bridge_button_keeps_its_size_across_engine_states() {
    use rigwerk_audio::EngineState;

    let mut app = blank_app();
    let stopped = title_bar_at(&mut app);
    let start = node_named(&stopped, "Start bridge").bounds().unwrap();

    for state in [
        EngineState::Starting,
        EngineState::Running,
        EngineState::Stopping,
    ] {
        app.engine.state = state;
        let tree = title_bar_at(&mut app);
        let stop = node_named(&tree, "Stop bridge");
        let bounds = stop.bounds().unwrap();
        assert_eq!(bounds.x1 - bounds.x0, start.x1 - start.x0, "{state:?}");
        assert_eq!(bounds.y1 - bounds.y0, start.y1 - start.y0, "{state:?}");
        assert_eq!(stop.is_disabled(), state == EngineState::Stopping);
    }
}

#[test]
fn clicking_a_view_leaves_the_tuner_for_the_console() {
    let mut app = blank_app();
    app.page = Page::Tuner;
    app.chrome.board = true;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::ui::theme::configure_style(&ctx);
    // The title bar is laid out at the window minimum, where the right-hand
    // screen buttons no longer overlap the view switch.
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1040.0, 700.0),
        )),
        ..Default::default()
    };
    let heard = app.heard_estimate();
    let tree = run_frame(&ctx, input.clone(), |ui| app.title_bar(ui, &heard))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = centre(&tree, "Mixer");
    input.events = vec![Event::PointerMoved(at), button(at, true), button(at, false)];
    let _ = run_frame(&ctx, input, |ui| app.title_bar(ui, &heard));
    assert_eq!(app.page, Page::Console);
    assert!(!app.chrome.board);
}

fn click_in(
    app: &mut crate::app::RigWerkApp,
    label: &str,
    draw: impl Fn(&mut crate::app::RigWerkApp, &mut egui::Ui),
) {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::ui::theme::configure_style(&ctx);
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1040.0, 700.0),
        )),
        ..Default::default()
    };
    let tree = run_frame(&ctx, input.clone(), |ui| draw(app, ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = centre(&tree, label);
    input.events = vec![Event::PointerMoved(at), button(at, true), button(at, false)];
    let _ = run_frame(&ctx, input, |ui| draw(app, ui));
}

fn click_title_bar(app: &mut crate::app::RigWerkApp, label: &str) {
    let heard = app.heard_estimate();
    click_in(app, label, |app, ui| app.title_bar(ui, &heard));
}

fn click_status_bar(app: &mut crate::app::RigWerkApp, label: &str) {
    let heard = app.heard_estimate();
    click_in(app, label, |app, ui| app.status_bar(ui, &heard));
}

fn click_error_banner(app: &mut crate::app::RigWerkApp, label: &str) {
    click_in(app, label, |app, ui| app.error_banner(ui));
}

/// A window is laid out on the pass after it is created, so its AccessKit
/// tree only appears on the second pass.
fn bridge_alert_tree(app: &mut crate::app::RigWerkApp) -> egui::accesskit::TreeUpdate {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::ui::theme::configure_style(&ctx);
    let input = test_input(None);
    let _ = run_frame(&ctx, input.clone(), |ui| app.bridge_alert_window(ui.ctx()));
    run_frame(&ctx, input, |ui| app.bridge_alert_window(ui.ctx()))
        .platform_output
        .accesskit_update
        .expect("accesskit tree")
}

fn click_bridge_alert(app: &mut crate::app::RigWerkApp, label: &str) {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::ui::theme::configure_style(&ctx);
    let mut input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1040.0, 700.0),
        )),
        ..Default::default()
    };
    let _ = run_frame(&ctx, input.clone(), |ui| app.bridge_alert_window(ui.ctx()));
    let tree = run_frame(&ctx, input.clone(), |ui| app.bridge_alert_window(ui.ctx()))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = centre(&tree, label);
    input.events = vec![Event::PointerMoved(at), button(at, true), button(at, false)];
    let _ = run_frame(&ctx, input, |ui| app.bridge_alert_window(ui.ctx()));
}

fn press(app: &mut crate::app::RigWerkApp, key: Key, modifiers: Modifiers) {
    let ctx = egui::Context::default();
    crate::ui::theme::configure_style(&ctx);
    let mut input = test_input(None);
    for pressed in [true, false] {
        input.events.push(Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        });
    }
    let _ = run_frame(&ctx, input, |ui| app.handle_shell_keys(ui.ctx()));
}

fn open_overlays(app: &mut crate::app::RigWerkApp) {
    app.chrome.sheet = Some(Sheet::Diagnostics);
    app.chrome.drawer = Some(Drawer::Issues);
    app.show_about = true;
}

fn assert_no_overlays(app: &crate::app::RigWerkApp, what: &str) {
    assert_eq!(app.chrome.sheet, None, "{what} closes the sheet");
    assert_eq!(app.chrome.drawer, None, "{what} closes the drawer");
    assert!(!app.show_about, "{what} closes About");
}

#[test]
fn leaving_the_console_closes_the_sheet_the_drawer_and_about() {
    for (label, page) in [("Tuner", Page::Tuner), ("Setup", Page::Setup)] {
        let mut app = blank_app();
        open_overlays(&mut app);
        click_title_bar(&mut app, label);
        assert_eq!(app.page, page, "{label} opens its screen");
        assert_no_overlays(&app, label);
    }

    let mut app = blank_app();
    open_overlays(&mut app);
    press(&mut app, Key::T, Modifiers::COMMAND);
    assert_eq!(app.page, Page::Tuner, "Ctrl+T opens the tuner");
    assert_no_overlays(&app, "Ctrl+T");

    press(&mut app, Key::Escape, Modifiers::NONE);
    assert_eq!(app.page, Page::Console, "Esc leaves the tuner");
    assert_no_overlays(&app, "Esc");

    let mut app = blank_app();
    open_overlays(&mut app);
    app.open_setup(SetupSection::Devices);
    assert_eq!(app.page, Page::Setup);
    assert_no_overlays(&app, "open_setup");

    open_overlays(&mut app);
    app.close_setup();
    assert_eq!(app.page, Page::Console);
    assert_no_overlays(&app, "close_setup");
}

#[test]
fn switching_the_view_keeps_the_sheet_open() {
    let mut app = blank_app();
    app.open_sheet(Sheet::Diagnostics);
    click_title_bar(&mut app, "Board");
    assert_eq!(app.page, Page::Console);
    assert!(app.chrome.board);
    assert_eq!(app.chrome.sheet, Some(Sheet::Diagnostics));

    click_title_bar(&mut app, "Mixer");
    assert!(!app.chrome.board);
    assert_eq!(app.chrome.sheet, Some(Sheet::Diagnostics));
}

#[test]
fn a_status_bar_opener_on_another_screen_returns_to_the_console() {
    let mut app = blank_app();
    app.page = Page::Tuner;
    click_status_bar(&mut app, "Log ▴");
    assert_eq!(app.page, Page::Console);
    assert_eq!(app.chrome.sheet, Some(Sheet::Diagnostics));

    let mut app = blank_app();
    app.page = Page::Setup;
    click_status_bar(&mut app, "No issues");
    assert_eq!(app.page, Page::Console);
    assert_eq!(app.chrome.drawer, Some(Drawer::Issues));
}

#[test]
fn ctrl_f_on_setup_opens_the_browser_on_the_console() {
    let mut app = blank_app();
    app.open_setup(SetupSection::Devices);
    press(&mut app, Key::F, Modifiers::COMMAND);
    assert_eq!(app.page, Page::Console);
    assert_eq!(app.chrome.drawer, Some(Drawer::Browser));
}

#[test]
fn the_calibration_panel_keeps_shell_shortcuts() {
    let mut app = blank_app();
    app.calibration.open = true;
    press(&mut app, Key::F, Modifiers::COMMAND);
    assert_eq!(app.chrome.drawer, None, "Ctrl+F opened the browser");
    press(&mut app, Key::T, Modifiers::COMMAND);
    assert_eq!(app.page, Page::Console, "Ctrl+T left the console");
    press(&mut app, Key::Comma, Modifiers::COMMAND);
    assert_eq!(app.page, Page::Console, "Ctrl+, opened Setup");
    press(&mut app, Key::S, Modifiers::COMMAND.plus(Modifiers::SHIFT));
    assert!(
        !app.chrome.open_session_menu,
        "Ctrl+Shift+S opened the menu"
    );
}

#[test]
fn leaving_setup_for_the_tuner_clears_its_section_and_filters() {
    let mut app = blank_app();
    app.open_setup(SetupSection::Clock);
    app.chrome.input_device_filter = "focus".to_owned();
    app.chrome.output_device_filter = "scarlett".to_owned();
    press(&mut app, Key::T, Modifiers::COMMAND);
    assert_eq!(app.page, Page::Tuner);
    assert_eq!(app.chrome.setup_section, None);
    assert!(app.chrome.input_device_filter.is_empty());
    assert!(app.chrome.output_device_filter.is_empty());
}

#[test]
fn the_bridge_alert_diagnostics_button_on_another_screen_returns_to_the_console() {
    let mut app = blank_app();
    app.page = Page::Tuner;
    app.alert_stopped_bridge(
        AlertBody::Engine("A real-time audio callback panicked.".to_owned()),
        StopReason::Callback(CallbackFailure::Panic),
    );
    click_bridge_alert(&mut app, "Open diagnostics");
    assert_eq!(app.page, Page::Console);
    assert_eq!(app.chrome.sheet, Some(Sheet::Diagnostics));
    assert!(app.device_alert.is_none(), "the action closes the alert");
}

#[test]
fn the_status_bar_names_the_issue_count_and_the_log() {
    let mut app = blank_app();
    let heard = app.heard_estimate();
    let tree = accesskit_frame(|ui| app.status_bar(ui, &heard));
    let _ = node_named(&tree, "No issues");
    let _ = node_named(&tree, "Log ▴");
}

#[test]
fn the_status_bar_names_the_heard_estimate() {
    let mut app = blank_app();
    app.sample_rate = 48_000;
    app.engine.screenshot_path_latency(0, 480);
    let heard = app.heard_estimate();
    let bridge = format_ms(app.latency_ms());
    assert_ne!(
        format_ms(heard.total_ms),
        bridge,
        "the chain latency is not in the bridge-only estimate"
    );
    assert!(
        app.status_latency(&heard)
            .starts_with(&format!("Estimated {}", format_ms(heard.total_ms))),
        "the status bar shows the estimate the title bar shows"
    );
}

#[test]
fn a_stopped_bridge_uses_the_window_and_a_missing_device_the_banner() {
    let mut app = blank_app();
    app.alert_stopped_bridge(
        AlertBody::Unplugged {
            names: vec!["Scarlett 2i2".to_owned()],
            stopped: true,
        },
        StopReason::DeviceLost,
    );
    assert!(!app.banner_open(), "the stop has its own window");
    app.device_alert = Some((
        AlertBody::Unplugged {
            names: vec!["Scarlett 2i2".to_owned()],
            stopped: false,
        },
        None,
    ));
    assert!(app.banner_open(), "a device gone while stopped is a banner");
}

#[test]
fn the_overload_banner_dismisses() {
    let mut app = blank_app();
    app.chrome.error_title = Some("The callback overloads the output buffer".to_owned());
    click_error_banner(&mut app, "Dismiss");
    assert!(app.chrome.error_dismissed);
}

#[test]
fn a_lost_device_alert_offers_a_rescan() {
    let mut app = blank_app();
    app.alert_stopped_bridge(
        AlertBody::Unplugged {
            names: vec!["Scarlett 2i2".to_owned()],
            stopped: true,
        },
        StopReason::DeviceLost,
    );
    let tree = bridge_alert_tree(&mut app);
    let _ = node_named(&tree, "The bridge stopped");
    let _ = node_named(&tree, "Rescan");
    let _ = node_named(&tree, "Open Setup");
    let _ = node_named(&tree, "Dismiss");
}

#[test]
fn a_callback_alert_offers_diagnostics_not_a_rescan() {
    let mut app = blank_app();
    app.alert_stopped_bridge(
        AlertBody::CallbackStopped(Some("A real-time audio callback panicked".to_owned())),
        StopReason::Callback(CallbackFailure::Panic),
    );
    let tree = bridge_alert_tree(&mut app);
    let _ = node_named(&tree, "The bridge stopped");
    let _ = node_named(&tree, "Open diagnostics");
    let _ = node_named(&tree, "Dismiss");
    for label in ["Rescan", "Open Setup"] {
        assert!(
            tree.nodes
                .iter()
                .all(|(_, node)| node.label() != Some(label)),
            "a failed callback is not a device problem, so no {label:?}"
        );
    }
}

#[test]
fn a_driver_error_alert_offers_setup_and_diagnostics() {
    let mut app = blank_app();
    app.alert_stopped_bridge(
        AlertBody::Engine("The ASIO driver asked for a restart.".to_owned()),
        StopReason::Error,
    );
    let tree = bridge_alert_tree(&mut app);
    let _ = node_named(&tree, "The bridge stopped");
    let _ = node_named(&tree, "Open Setup");
    let _ = node_named(&tree, "Open diagnostics");
    let _ = node_named(&tree, "Dismiss");
}

#[test]
fn a_start_failure_alert_offers_setup_and_diagnostics() {
    let mut app = blank_app();
    let reason = "Could not open the output device: it is already in use.";
    app.start_alert = Some(AlertBody::Engine(reason.to_owned()));
    let tree = bridge_alert_tree(&mut app);
    let _ = node_named(&tree, "The bridge did not start");
    let _ = node_named(&tree, "Open Setup");
    let _ = node_named(&tree, "Open diagnostics");
    let _ = node_named(&tree, "Dismiss");
}

#[test]
fn dismissing_the_start_alert_leaves_its_issue_row() {
    let mut app = blank_app();
    let reason =
        AlertBody::Engine("Could not open the output device: it is already in use.".to_owned());
    app.start_alert = Some(reason.clone());
    app.issue_state.start_failed = Some(reason);
    click_bridge_alert(&mut app, "Dismiss");
    assert!(app.start_alert.is_none());
    assert!(
        app.live_issues()
            .iter()
            .any(|issue| issue.key == IssueKey::BridgeStartFailed),
        "the row stays after the alert"
    );
}

#[test]
fn the_buffer_line_marks_a_size_the_driver_has_not_reported() {
    let mut app = blank_app();
    app.buffer_size = 64;
    app.output_buffer = 128;
    app.engine.state = rigwerk_audio::EngineState::Running;
    app.snapshot.input_block_frames = 64;
    // The native node published the 64 it asked for, but the graph has not
    // reported its own size yet: that half reads as unknown.
    app.snapshot.output_step_frames = 64;
    assert_eq!(app.buffers_line(), "64 / … smp");
    app.snapshot.output_step_reported = true;
    assert_eq!(app.buffers_line(), "64 smp");
}

#[test]
fn the_buffer_line_marks_both_sizes_while_the_bridge_starts() {
    let mut app = blank_app();
    app.buffer_size = 64;
    app.output_buffer = 64;
    app.engine.state = rigwerk_audio::EngineState::Starting;
    assert_eq!(app.buffers_line(), "… / … smp");
}

#[test]
fn the_driver_line_marks_a_rate_the_graph_has_not_reported() {
    let mut app = blank_app();
    app.engine.state = rigwerk_audio::EngineState::Starting;
    // The native path asked for the rate it will run at; until the graph
    // reports its own, that half reads as unknown, in both states.
    assert!(
        app.drivers_line().ends_with(" · … → … kHz"),
        "{}",
        app.drivers_line()
    );
    app.engine.state = rigwerk_audio::EngineState::Running;
    app.snapshot.input_rate_reported = true;
    assert!(
        app.drivers_line().ends_with(" · 48 → … kHz"),
        "{}",
        app.drivers_line()
    );
    app.snapshot.output_rate_reported = true;
    assert!(
        app.drivers_line().ends_with(" · 48 kHz"),
        "{}",
        app.drivers_line()
    );
}

#[test]
fn a_rate_pair_prints_one_kilohertz_and_marks_an_unknown_half() {
    assert_eq!(rates_label(Some(48_000), Some(48_000)), "48 kHz");
    assert_eq!(rates_label(Some(48_000), Some(44_100)), "48 → 44.1 kHz");
    assert_eq!(rates_label(Some(44_100), Some(48_000)), "44.1 → 48 kHz");
    assert_eq!(rates_label(Some(48_000), None), "48 → … kHz");
    assert_eq!(rates_label(None, Some(44_100)), "… → 44.1 kHz");
    assert_eq!(rates_label(None, None), "… → … kHz");
}

#[test]
fn the_driver_line_names_the_file_before_the_output() {
    let mut app = blank_app();
    let output = app.selected_output().backend.clone();
    app.file_input.source = crate::app::file_input::InputSource::File;

    assert_eq!(app.drivers_line(), format!("File → {output} · 48 kHz"));
}

fn sheet_frame(
    ctx: &egui::Context,
    app: &mut crate::app::RigWerkApp,
    events: Vec<Event>,
) -> egui::FullOutput {
    let mut input = test_input(None);
    input.events = events;
    run_frame(ctx, input, |ui| app.sheet_host(ui.ctx(), ui.max_rect()))
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    }
}

fn centre(tree: &egui::accesskit::TreeUpdate, name: &str) -> Pos2 {
    let bounds = node_named(tree, name).bounds().expect("bounds");
    pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    )
}

#[test]
fn hovering_a_button_uses_a_hand() {
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::ui::theme::configure_style(&ctx);
    let mut input = test_input(None);
    let tree = run_frame(&ctx, input.clone(), |ui| {
        let _ = ui.add(egui::Button::new("Mute"));
    })
    .platform_output
    .accesskit_update
    .expect("accesskit tree");
    input.events = vec![Event::PointerMoved(centre(&tree, "Mute"))];
    let output = run_frame(&ctx, input, |ui| {
        let _ = ui.add(egui::Button::new("Mute"));
    });
    assert_eq!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::PointingHand
    );
}

#[test]
fn a_painted_click_target_uses_the_same_hand() {
    let ctx = egui::Context::default();
    crate::ui::theme::configure_style(&ctx);
    let mut input = test_input(None);
    let paint = |ui: &mut egui::Ui| {
        let rect = egui::Rect::from_min_size(pos2(40.0, 40.0), egui::vec2(80.0, 32.0));
        let _ = ui.interact(rect, ui.scope_id().with("chip"), egui::Sense::click());
    };
    run_frame(&ctx, input.clone(), &paint);
    input.events = vec![Event::PointerMoved(pos2(50.0, 50.0))];
    let output = run_frame(&ctx, input, &paint);
    assert_eq!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::PointingHand
    );
}

fn shape_has_stroke(shape: &egui::Shape) -> bool {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().any(shape_has_stroke),
        egui::Shape::Rect(rect) => rect.stroke.width > 0.0 && rect.stroke.color.a() > 0,
        _ => false,
    }
}

fn shape_has_fill(shape: &egui::Shape, colour: egui::Color32) -> bool {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().any(|shape| shape_has_fill(shape, colour)),
        egui::Shape::Rect(rect) => rect.fill == colour,
        _ => false,
    }
}

fn shape_has_stroke_colour(shape: &egui::Shape, colour: egui::Color32) -> bool {
    match shape {
        egui::Shape::Vec(shapes) => shapes
            .iter()
            .any(|shape| shape_has_stroke_colour(shape, colour)),
        egui::Shape::Rect(rect) => rect.stroke.color == colour && rect.stroke.width > 0.0,
        _ => false,
    }
}

#[test]
fn the_bridge_labels_use_contrasting_ink_in_both_themes() {
    let ctx = egui::Context::default();
    crate::ui::theme::configure_style(&ctx);
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        ctx.set_theme(theme);
        let colours = crate::ui::theme::palette(&ctx);
        for (active, label, ink) in [
            (false, "Start bridge", colours.bar),
            (true, "Stop bridge", colours.accent_text),
        ] {
            let frame = run_frame(&ctx, test_input(None), |ui| {
                super::bridge_button(ui, active);
            });
            let text = frame
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => Some(text),
                    _ => None,
                });
            let text = text.expect("bridge button label");
            assert!(
                text.galley.job.sections.iter().all(|section| {
                    let colour = text.override_text_color.unwrap_or(section.format.color);
                    let effective = if colour == egui::Color32::PLACEHOLDER {
                        text.fallback_color
                    } else {
                        colour
                    };
                    effective == ink
                }),
                "{label} in {theme:?}"
            );
        }
    }
}

#[test]
fn a_title_bar_button_is_ghost_at_rest_and_lights_on_hover() {
    let ctx = egui::Context::default();
    crate::ui::theme::configure_style(&ctx);
    let mut rect = egui::Rect::NOTHING;
    let rest = run_frame(&ctx, test_input(None), |ui| {
        rect = super::bar_button(ui, "Setup", false).rect;
    });
    assert!(
        !rest.shapes.iter().any(|s| shape_has_stroke(&s.shape)),
        "the title bar drew a border at rest"
    );
    let slot = crate::ui::theme::palette(&ctx).slot;
    let mut input = test_input(None);
    input.events.push(Event::PointerMoved(rect.center()));
    let hovered = run_frame(&ctx, input, |ui| {
        super::bar_button(ui, "Setup", false);
    });
    assert!(
        hovered
            .shapes
            .iter()
            .any(|s| shape_has_fill(&s.shape, slot)),
        "hover left the bar button unchanged"
    );

    let mut on_rect = egui::Rect::NOTHING;
    let mut away = test_input(None);
    away.events.push(Event::PointerMoved(pos2(790.0, 590.0)));
    let on = run_frame(&ctx, away, |ui| {
        on_rect = super::bar_button(ui, "Mute", true).rect;
    });
    let accent_bg = crate::ui::theme::palette(&ctx).accent_bg;
    assert!(
        on.shapes
            .iter()
            .any(|s| shape_has_fill(&s.shape, accent_bg)),
        "an on title-bar button lost its accent fill"
    );
    assert!(!on.shapes.iter().any(|s| shape_has_stroke(&s.shape)));

    let accent = crate::ui::theme::palette(&ctx).accent;
    let mut input = test_input(None);
    input.events.push(Event::PointerMoved(on_rect.center()));
    let on_hovered = run_frame(&ctx, input, |ui| {
        super::bar_button(ui, "Mute", true);
    });
    assert!(
        on_hovered
            .shapes
            .iter()
            .any(|s| shape_has_stroke_colour(&s.shape, accent)),
        "an on title-bar button gave no hover feedback"
    );

    let mut app = blank_app();
    ctx.enable_accesskit();
    let mut away = test_input(None);
    away.events.push(Event::PointerMoved(pos2(790.0, 590.0)));
    let record = run_frame(&ctx, away, |ui| app.record_control(ui));
    assert!(
        !record.shapes.iter().any(|s| shape_has_stroke(&s.shape)),
        "the Record button drew a border at rest"
    );
    let tree = record
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let rec = node_named(&tree, "REC");
    assert!(rec.is_disabled());
    assert_eq!(rec.description(), Some("Start the bridge to record."));
}

#[test]
fn the_overlay_blocker_takes_a_click_but_is_not_a_control() {
    assert!(!super::OVERLAY_BLOCKER.is_focusable());
    assert_eq!(
        crate::ui::theme::hover_cursor(super::OVERLAY_BLOCKER, true),
        None
    );
}

#[test]
fn the_drawer_scrim_keeps_the_default_cursor() {
    let mut app = blank_app();
    app.open_issues();
    let ctx = egui::Context::default();
    crate::ui::theme::configure_style(&ctx);
    let _ = run_frame(&ctx, test_input(None), |ui| {
        app.drawer_host(ui.ctx(), ui.max_rect());
    });
    let mut input = test_input(None);
    input.events.push(Event::PointerMoved(pos2(100.0, 300.0)));
    let output = run_frame(&ctx, input, |ui| {
        app.drawer_host(ui.ctx(), ui.max_rect());
    });
    assert_eq!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::Default,
        "the scrim is not a control"
    );
}

#[test]
fn the_drawer_close_is_named_close_not_the_glyph() {
    let mut app = blank_app();
    app.open_issues();
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::ui::theme::configure_style(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut tree = None;
    for _ in 0..2 {
        tree = run_frame(&ctx, test_input(None), |ui| {
            app.drawer_host(ui.ctx(), screen);
        })
        .platform_output
        .accesskit_update;
    }
    let tree = tree.expect("accesskit tree");
    let close = node_named(&tree, "Close");
    assert_eq!(close.role(), egui::Role::Button);
    assert_eq!(close.value(), Some("×"));
    assert!(
        tree.nodes.iter().all(|(_, node)| node.label() != Some("×")),
        "the glyph is not the control's name"
    );
}

#[test]
fn the_sheet_edge_is_a_splitter_not_a_slider_without_a_range() {
    use egui::accesskit::Action;
    let mut app = blank_app();
    app.open_sheet(Sheet::Diagnostics);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    crate::ui::theme::configure_style(&ctx);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let mut tree = None;
    for _ in 0..2 {
        tree = run_frame(&ctx, test_input(None), |ui| {
            app.sheet_host(ui.ctx(), screen);
        })
        .platform_output
        .accesskit_update;
    }
    let tree = tree.expect("accesskit tree");
    let edge = node_named(&tree, "Sheet height");
    assert_eq!(edge.role(), egui::Role::Splitter);
    assert!(!edge.supports_action(Action::SetValue));
    assert!(!edge.supports_action(Action::Increment));
    assert!(!edge.supports_action(Action::Decrement));
    assert_eq!(edge.description(), Some("Drag to change the height"));
}

#[test]
fn the_sheet_edge_uses_a_resize_cursor_and_a_drag_grows_it() {
    let mut app = blank_app();
    app.open_sheet(Sheet::Diagnostics);
    let ctx = egui::Context::default();
    crate::ui::theme::configure_style(&ctx);
    // The first frame sizes the area and does not take the pointer.
    sheet_frame(&ctx, &mut app, Vec::new());
    sheet_frame(&ctx, &mut app, Vec::new());
    // 40 % of the 600 pt screen is under the 300 pt minimum, so the edge
    // is 300 pt up from the bottom.
    let edge = pos2(400.0, 300.0);
    let output = sheet_frame(&ctx, &mut app, vec![Event::PointerMoved(edge)]);
    assert_eq!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::ResizeVertical,
        "hovering the top edge offers the drag"
    );

    sheet_frame(
        &ctx,
        &mut app,
        vec![Event::PointerMoved(edge), button(edge, true)],
    );
    let grown = edge + vec2(0.0, -120.0);
    let output = sheet_frame(&ctx, &mut app, vec![Event::PointerMoved(grown)]);
    assert_eq!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::ResizeVertical,
        "the cursor stays a resize while the edge is dragged"
    );
    sheet_frame(&ctx, &mut app, vec![button(grown, false)]);
    assert!(
        (app.chrome.sheet_height - 420.0).abs() < 1.0,
        "dragging up uses the space above: {}",
        app.chrome.sheet_height
    );
}

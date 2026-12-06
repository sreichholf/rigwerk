use super::*;
use eframe::App as _;
use rigwerk_audio::tuner::StringReading;
use rigwerk_audio::TunerReading;

use crate::ui::widgets::{node_named, run_frame, test_input};

/// A label node carries its text as the AccessKit value, not its name.
fn node_valued<'a>(
    tree: &'a egui::accesskit::TreeUpdate,
    value: &str,
) -> &'a egui::accesskit::Node {
    tree.nodes
        .iter()
        .find(|(_, node)| node.value() == Some(value))
        .map(|(_, node)| node)
        .unwrap_or_else(|| panic!("no AccessKit node valued {value}"))
}

#[test]
fn the_pinned_bar_keeps_every_group_at_the_minimum_window() {
    let ctx = egui::Context::default();
    crate::ui::theme::configure_style(&ctx);
    ctx.enable_accesskit();
    let mut app = crate::app::blank_app();
    app.page = crate::app::Page::Tuner;
    app.engine.state = rigwerk_audio::EngineState::Idle;
    let mut input = test_input(None);
    input.screen_rect = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(1040.0, 700.0),
    ));
    let mut frame = eframe::Frame::_new_kittest();
    // A content-sized panel takes one pass to settle; the second is the
    // one the user sees.
    let _ = run_frame(&ctx, input.clone(), |ui| app.ui(ui, &mut frame));
    let tree = run_frame(&ctx, input, |ui| app.ui(ui, &mut frame))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");

    // The two-row bar is two rows at this width, and both ends of it stay
    // above the status bar: neither Strobe nor the A4 buttons can fall off.
    let status_top = 700.0 - 30.0;
    for name in ["Lower A4", "Raise A4", "Needle", "Strobe"] {
        let bounds = node_named(&tree, name).bounds().expect(name);
        assert!(
            bounds.x0 >= 0.0 && bounds.x1 <= 1040.0,
            "{name} leaves the window: {bounds:?}"
        );
        assert!(
            bounds.y1 <= status_top,
            "{name} is under the status bar: {bounds:?}"
        );
    }
}

fn lead(string: Option<usize>, midi: i16) -> Lead {
    Lead {
        valid: true,
        string,
        pinned: false,
        following: None,
        midi,
        cents: 0.0,
        target_hz: 0.0,
        detected_hz: 0.0,
        level_db: -20.0,
        confidence: 0.9,
        state: TuneState::InTune,
    }
}

#[test]
fn readout_keeps_the_preset_spelling() {
    let eb = rigwerk_audio::tuning_by_id("eb-standard").expect("Eb standard");
    assert_eq!(
        note_label(&lead(Some(0), 39), Some(eb)),
        Some(("Eb", "2".to_owned()))
    );
    assert_eq!(
        note_label(&lead(Some(1), 44), Some(eb)),
        Some(("Ab", "2".to_owned()))
    );
    assert_eq!(
        note_label(&lead(Some(2), 49), Some(eb)),
        Some(("Db", "3".to_owned()))
    );
    assert_eq!(
        note_label(&lead(None, 49), None),
        Some(("C#", "3".to_owned()))
    );
    assert_eq!(note_label(&Lead::silent(), Some(eb)), None);
}

#[test]
fn the_display_control_lists_needle_first() {
    use crate::app::tuner::TunerDisplay;
    assert_eq!(display_choice(TunerDisplay::Needle), 0);
    assert_eq!(display_choice(TunerDisplay::Strobe), 1);
    assert_eq!(display_from_choice(0), TunerDisplay::Needle);
    assert_eq!(display_from_choice(1), TunerDisplay::Strobe);
}

#[test]
fn the_strobe_row_matches_the_full_face_at_any_width() {
    use super::gauge::{strobe_column_width, strobe_scale};
    let period = 240.0;
    let gap = super::STRING_COLUMN_GAP;
    let mut previous = 0.0;
    for span in [900.0, 1200.0, 1600.0, 2200.0] {
        let column = strobe_column_width(span, 6, gap);
        let scale = strobe_scale(column, span);
        let used = column * 6.0 + gap * 5.0;
        assert!((used - span).abs() < 1e-3, "{span}: row {used}");
        let full = span / period;
        let fitted = column / (period * scale);
        assert!((full - fitted).abs() < 1e-3, "{span}: {full} vs {fitted}");
        assert!(scale > previous, "{span}: {scale} vs {previous}");
        previous = scale;
    }
    assert_eq!(strobe_scale(800.0, 800.0), 1.0);
    assert_eq!(strobe_scale(0.0, 800.0), 1.0);
    assert_eq!(strobe_scale(f32::NAN, 800.0), 1.0);
    assert_eq!(strobe_scale(800.0, f32::INFINITY), 1.0);
    assert_eq!(strobe_column_width(0.0, 6, gap), 0.0);
    assert_eq!(strobe_column_width(1200.0, 0, gap), 0.0);
}

#[test]
fn a_column_needle_stays_inside_its_face() {
    use super::gauge::column_needle_radius;
    assert_eq!(column_needle_radius(0.0, 200.0), 0.0);
    assert_eq!(column_needle_radius(200.0, f32::NAN), 0.0);
    let mut previous = 0.0;
    for width in [120.0, 150.0, 180.0] {
        let radius = column_needle_radius(width, 208.0);
        assert!(radius > previous, "{width}: {radius} vs {previous}");
        assert!(radius <= 92.0, "{radius}");
        assert!(
            radius + 10.0 <= width * 0.5 + 1e-3,
            "{width}: radius {radius} spills"
        );
        previous = radius;
    }
    assert_eq!(column_needle_radius(800.0, 208.0), 92.0);
    assert!(column_needle_radius(220.0, 208.0) <= column_needle_radius(220.0, 320.0));
}

#[test]
fn the_strobe_holds_inside_one_cent_and_caps_the_rest() {
    use super::gauge::strobe_target_speed;
    assert_eq!(strobe_target_speed(0.0, true), 0.0);
    assert_eq!(strobe_target_speed(1.0, true), 0.0);
    assert_eq!(strobe_target_speed(-1.0, true), 0.0);
    assert_eq!(strobe_target_speed(1.1, false), 0.0);
    assert_eq!(strobe_target_speed(f32::NAN, true), 0.0);
    assert!(strobe_target_speed(1.1, true) > 0.0);
    assert!(strobe_target_speed(-1.1, true) < 0.0);
    assert_eq!(strobe_target_speed(6.0, true), 6.0 * 14.0);
    assert_eq!(strobe_target_speed(-6.0, true), -6.0 * 14.0);
    assert_eq!(strobe_target_speed(80.0, true), 24.0 * 14.0);
}

#[test]
fn a_cents_step_eases_the_speed_and_leaves_the_pattern_put() {
    use super::gauge::StrobeMotion;
    let mut motion = StrobeMotion::default();
    let mut now = 0.0;
    for _ in 0..60 {
        now += 1.0 / 60.0;
        motion.step(6.0, true, now);
    }
    let settled = motion.speed;
    let phase = motion.phase;
    assert!((settled - 6.0 * 14.0).abs() < 1.0, "{settled}");

    now += 1.0 / 60.0;
    motion.step(20.0, true, now);
    let moved = motion.phase - phase;
    // One frame is still near the old speed.  The old placement, speed times
    // the clock, would have relocated the pattern by hundreds of pixels.
    assert!(moved > 0.0, "{moved}");
    assert!(moved < super::gauge::strobe_target_speed(20.0, true) / 60.0);
    assert!(moved < 5.0, "{moved}");
}

#[test]
fn reversing_the_cents_coasts_through_a_stop() {
    use super::gauge::{ease_strobe_speed, strobe_target_speed};
    let forward = strobe_target_speed(8.0, true);
    let back = strobe_target_speed(-8.0, true);
    let speed = ease_strobe_speed(forward, back, 1.0 / 60.0);
    assert!(speed > 0.0, "{speed}");
    assert!(speed < forward, "{speed}");
}

#[test]
fn a_centered_reading_eases_the_discs_to_a_stop() {
    use super::gauge::StrobeMotion;
    let mut motion = StrobeMotion::default();
    let mut now = 0.0;
    for _ in 0..60 {
        now += 1.0 / 60.0;
        motion.step(6.0, true, now);
    }
    assert!(motion.speed > 10.0);
    for _ in 0..90 {
        now += 1.0 / 60.0;
        motion.step(0.2, true, now);
    }
    assert_eq!(motion.speed, 0.0);
}

#[test]
fn the_level_readout_fits_the_reserved_column() {
    let room = METER_VALUE_SAMPLE.chars().count();
    for level in [-100.3, -99.2, -9.9, 0.0, 9.9, 99.2, 100.3] {
        let text = level_readout(level);
        assert!(
            text.chars().count() <= room,
            "{text} is wider than {METER_VALUE_SAMPLE}"
        );
    }
    assert!(level_readout(100.3).chars().count() > level_readout(99.2).chars().count());
}

#[test]
fn the_mark_sits_at_the_centre_and_clamps_past_fifty() {
    assert_eq!(mark_fraction(0.0), 0.0);
    assert_eq!(mark_fraction(-50.0), -1.0);
    assert_eq!(mark_fraction(50.0), 1.0);
    assert_eq!(mark_fraction(-80.0), -1.0);
    assert_eq!(mark_fraction(90.0), 1.0);
    assert_eq!(mark_fraction(25.0), 0.5);
    assert_eq!(mark_fraction(f32::NAN), 0.0);
}

#[test]
fn pitch_colour_ignores_direction() {
    let colours = &crate::ui::theme::DARK;
    assert_eq!(
        state_colour(colours, TuneState::InTune, 0.0),
        colours.path[2]
    );
    assert_eq!(
        state_colour(colours, TuneState::Centered, -0.4),
        colours.path[2]
    );
    assert_eq!(state_colour(colours, TuneState::Flat, -12.0), colours.warn);
    assert_eq!(state_colour(colours, TuneState::Flat, -38.0), colours.error);
    assert_eq!(state_colour(colours, TuneState::Sharp, 12.0), colours.warn);
    assert_eq!(state_colour(colours, TuneState::Sharp, 38.0), colours.error);
    assert_eq!(state_colour(colours, TuneState::Sharp, 25.0), colours.warn);
    assert_eq!(
        state_colour(colours, TuneState::Silent, 40.0),
        colours.text3
    );
}

#[test]
fn a_ghost_does_not_count_as_in_tune() {
    assert!(counts_in_tune(true, false, TuneState::Centered));
    assert!(counts_in_tune(true, false, TuneState::InTune));
    assert!(!counts_in_tune(true, true, TuneState::InTune));
    assert!(!counts_in_tune(true, true, TuneState::Centered));
    assert!(!counts_in_tune(false, false, TuneState::InTune));
    assert!(!counts_in_tune(true, false, TuneState::Flat));
}

#[test]
fn count_keeps_the_preset_length_before_the_first_frame() {
    let frame = TunerFrame {
        mono: TunerReading::silent(),
        strings: Vec::new(),
    };
    assert_eq!(tuning_count(&frame, 6), (0, 6));
}

fn e_standard() -> &'static Tuning {
    rigwerk_audio::tuning_by_id("e-standard").expect("E standard")
}

/// Two sounding strings, one harmonic and the rest listening, on E standard.
fn strings_frame() -> TunerFrame {
    let tuning = e_standard();
    TunerFrame {
        mono: TunerReading::silent(),
        strings: tuning
            .strings
            .iter()
            .enumerate()
            .map(|(index, (name, midi))| StringReading {
                string: index,
                name,
                midi: *midi,
                target_hz: 82.41,
                cents: if index == 1 { 3.2 } else { 0.0 },
                level_db: -20.0,
                confidence: 0.9,
                sounding: index < 2 || index == 5,
                harmonic_of: (index == 5).then_some(0),
                state: match index {
                    0 => TuneState::InTune,
                    1 => TuneState::Sharp,
                    5 => TuneState::InTune,
                    _ => TuneState::Silent,
                },
            })
            .collect(),
    }
}

fn all_strings_view() -> View {
    View {
        preset: rigwerk_audio::tuning_index("e-standard"),
        reference_hz: 440.0,
        channel: TunerChannel::Sum,
        display: TunerDisplay::Needle,
        listen: TunerListen::All,
        auto_mute: false,
        tolerance: TunerTolerance::Standard,
    }
}

#[test]
fn the_string_cells_and_the_readout_reach_accesskit() {
    use eframe::egui::accesskit::{Action, Toggled};

    let frame = strings_frame();
    let view = all_strings_view();
    let mut lead = lead(Some(0), 40);
    lead.target_hz = 82.41;
    lead.detected_hz = 82.41;
    let mut actions = Actions::default();
    let colours = &crate::ui::theme::DARK;
    let tree = crate::ui::widgets::accesskit_frame(|ui| {
        readout(ui, &lead, view.tuning(), true, colours);
        strings_section(ui, &frame, &view, &lead, true, &mut actions, colours);
    });

    let readout = node_valued(&tree, &readout_text(&lead, view.tuning()));
    assert_eq!(readout.role(), egui::Role::Label);

    for name in ["Pin E2", "Pin A2", "Pin D3"] {
        let cell = node_named(&tree, name);
        assert_eq!(cell.role(), egui::Role::CheckBox, "{name}");
        assert_eq!(cell.toggled(), Some(Toggled::False), "{name}");
    }

    // A harmonic is a reading, not a control.
    let harmonic = node_valued(&tree, "E4, harmonic");
    assert_eq!(harmonic.role(), egui::Role::Label);
    assert!(!harmonic.supports_action(Action::Click));
    assert!(!harmonic.supports_action(Action::Focus));
}

#[test]
fn a_pinned_cell_says_so_and_is_checked() {
    use eframe::egui::accesskit::Toggled;

    let frame = strings_frame();
    let view = all_strings_view();
    let mut lead = lead(Some(1), 45);
    lead.pinned = true;
    let mut actions = Actions::default();
    let tree = crate::ui::widgets::accesskit_frame(|ui| {
        strings_section(
            ui,
            &frame,
            &view,
            &lead,
            true,
            &mut actions,
            &crate::ui::theme::DARK,
        );
    });
    let pinned = node_named(&tree, "Unpin A2");
    assert_eq!(pinned.role(), egui::Role::CheckBox);
    assert_eq!(pinned.toggled(), Some(Toggled::True));
}

#[test]
fn a_focused_string_cell_pins_with_space_or_enter() {
    use eframe::egui::accesskit::Toggled;

    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let frame = strings_frame();
    let view = all_strings_view();
    let lead = lead(Some(0), 40);
    let colours = &crate::ui::theme::DARK;
    let mut actions = Actions::default();
    let show = |ui: &mut egui::Ui, actions: &mut Actions| {
        strings_section(ui, &frame, &view, &lead, true, actions, colours);
    };
    let _ = run_frame(&ctx, test_input(None), |ui| show(ui, &mut actions));
    let tabbed = run_frame(&ctx, test_input(Some(egui::Key::Tab)), |ui| {
        show(ui, &mut actions)
    });
    let tree = tabbed.platform_output.accesskit_update.expect("tree");
    let cell = node_named(&tree, "Pin E2");
    assert_eq!(cell.role(), egui::Role::CheckBox);
    assert_eq!(cell.toggled(), Some(Toggled::False));

    let _ = run_frame(&ctx, test_input(Some(egui::Key::Space)), |ui| {
        show(ui, &mut actions)
    });
    assert_eq!(actions.pin, Some(0), "space does not pin the focused cell");

    actions.pin = None;
    let _ = run_frame(&ctx, test_input(Some(egui::Key::Enter)), |ui| {
        show(ui, &mut actions)
    });
    assert_eq!(actions.pin, Some(0), "enter does not pin the focused cell");
}

#[test]
fn a_cell_name_holds_the_string_and_the_pin_action() {
    assert_eq!(string_cell_name("B6", false), "Pin B6");
    assert_eq!(string_cell_name("A2", true), "Unpin A2");
}

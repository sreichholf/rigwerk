use super::{
    clickable_surface, engine_state_label, fit_text, node_named, nudge_slider, run_frame,
    styled_slider, test_input, text_width, SliderStyle, LAYOUTS,
};
use crate::ui::theme::DARK;
use eframe::egui;
use rigwerk_audio::EngineState;

fn near(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 1.0e-4, "{actual} != {expected}");
}

#[test]
fn every_engine_state_reads_as_its_status_word() {
    for (state, label) in [
        (EngineState::Preview, "Demo"),
        (EngineState::Running, "Running"),
        (EngineState::Starting, "Starting…"),
        (EngineState::Stopping, "Stopping…"),
        (EngineState::Error, "Error"),
        (EngineState::Idle, "Stopped"),
    ] {
        assert_eq!(engine_state_label(state), label, "{state:?}");
    }
}

#[test]
fn a_focused_painted_surface_draws_the_shared_focus_ring() {
    let ctx = egui::Context::default();
    let rect = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(80.0, 28.0));
    let fill = egui::Color32::from_rgb(7, 11, 13);
    let draw = |ui: &mut egui::Ui, focus: bool| {
        ui.painter()
            .rect_filled(rect, egui::CornerRadius::same(4), fill);
        let response = clickable_surface(
            ui,
            rect,
            egui::Role::Button,
            true,
            "Painted",
            Some(true),
            Some("On".to_owned()),
        );
        if focus {
            response.request_focus();
        }
    };
    let _ = run_frame(&ctx, test_input(None), |ui| draw(ui, true));
    let output = run_frame(&ctx, test_input(None), |ui| draw(ui, false));
    let accent = crate::ui::theme::palette(&ctx).accent;
    let mut fill_at = None;
    let mut ring_at = None;
    let mut ring = None;
    for (index, clipped) in output.shapes.iter().enumerate() {
        if let egui::Shape::Rect(painted) = &clipped.shape {
            if painted.fill == fill {
                fill_at = Some(index);
            }
            if painted.stroke.color == accent && painted.stroke.width > 0.0 {
                ring_at = Some(index);
                ring = Some(painted.stroke);
                assert_eq!(painted.stroke_kind, egui::StrokeKind::Inside);
            }
        }
    }
    let fill_at = fill_at.expect("the painted fill");
    let ring_at = ring_at.expect("the focused surface drew no accent ring");
    assert_eq!(ring.expect("ring stroke").width, 1.5);
    assert!(
        ring_at > fill_at,
        "the focus ring must paint after the fill it marks"
    );
}

#[test]
fn a_painted_surface_exposes_its_name_role_and_value() {
    let tree = super::accesskit_frame(|ui| {
        clickable_surface(
            ui,
            egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(80.0, 28.0)),
            egui::Role::Button,
            true,
            "Painted",
            Some(true),
            Some("On".to_owned()),
        );
    });
    let node = node_named(&tree, "Painted");
    assert_eq!(node.role(), egui::Role::Button);
    assert_eq!(node.value(), Some("On"));
}

#[test]
fn arrow_steps_follow_the_slider_step_and_stay_inside_the_range() {
    near(nudge_slider(0.0, -12.0, 12.0, 0.5, 0), 0.0);
    near(nudge_slider(0.0, -12.0, 12.0, 0.5, 1), 0.5);
    near(nudge_slider(0.0, -12.0, 12.0, 0.5, -1), -0.5);
    near(nudge_slider(0.2, 0.0, 1.0, 0.1, 1), 0.3);
    near(nudge_slider(12.0, -12.0, 12.0, 0.5, 4), 12.0);
    near(nudge_slider(-12.0, -12.0, 12.0, 0.5, -3), -12.0);
}

#[test]
fn slider_exposes_a_name_and_numeric_value() {
    let mut value = -3.0f32;
    let tree = super::accesskit_frame(|ui| {
        assert!(!styled_slider(ui, &mut value, -12.0, 12.0, 0.1, (DARK.accent, "Gain")).changed());
    });
    let node = node_named(&tree, "Gain");
    assert_eq!(node.role(), egui::Role::Slider);
    assert_eq!(node.numeric_value(), Some(-3.0));
    assert_eq!(node.value(), Some("-3.0"));
    assert_eq!(node.min_numeric_value(), Some(-12.0));
    assert_eq!(node.max_numeric_value(), Some(12.0));
}

#[test]
fn a_focused_slider_changes_with_arrow_keys_and_stays_focused() {
    let ctx = egui::Context::default();
    let mut value = 0.0f32;
    let show = |ui: &mut egui::Ui, value: &mut f32| {
        styled_slider(ui, value, -12.0, 12.0, 0.5, (DARK.accent, "EQ gain"))
    };
    let _ = run_frame(&ctx, test_input(None), |ui| {
        show(ui, &mut value).request_focus();
    });
    // One idle frame installs the arrow-key filter egui applies next.
    let _ = run_frame(&ctx, test_input(None), |ui| {
        show(ui, &mut value);
    });
    let mut focused = false;
    let _ = run_frame(&ctx, test_input(Some(egui::Key::ArrowRight)), |ui| {
        let response = show(ui, &mut value);
        focused = response.has_focus();
        assert!(response.changed());
    });
    near(value, 0.5);
    assert!(focused);

    let _ = run_frame(&ctx, test_input(Some(egui::Key::ArrowLeft)), |ui| {
        show(ui, &mut value);
    });
    near(value, 0.0);
    let _ = run_frame(&ctx, test_input(Some(egui::Key::ArrowUp)), |ui| {
        show(ui, &mut value);
    });
    near(value, 0.5);
    let _ = run_frame(&ctx, test_input(Some(egui::Key::ArrowDown)), |ui| {
        show(ui, &mut value);
    });
    near(value, 0.0);
}

#[test]
fn arrow_keys_do_nothing_until_the_slider_is_focused() {
    let ctx = egui::Context::default();
    let mut value = 1.0f32;
    let _ = run_frame(&ctx, test_input(Some(egui::Key::ArrowRight)), |ui| {
        let response = styled_slider(ui, &mut value, 0.0, 1.0, 0.01, (DARK.accent, "Mix"));
        assert!(!response.has_focus());
    });
    near(value, 1.0);
}

#[test]
fn pointer_click_still_sets_the_slider() {
    let ctx = egui::Context::default();
    let mut value = 0.0f32;
    let mut rect = egui::Rect::NOTHING;
    let _ = run_frame(&ctx, test_input(None), |ui| {
        rect = styled_slider(ui, &mut value, 0.0, 1.0, 0.01, (DARK.accent, "Mix")).rect;
    });
    let pos = egui::pos2(rect.right() - 2.0, rect.center().y);
    let mut press = test_input(None);
    press.events.push(egui::Event::PointerMoved(pos));
    press.events.push(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    let _ = run_frame(&ctx, press, |ui| {
        styled_slider(ui, &mut value, 0.0, 1.0, 0.01, (DARK.accent, "Mix"));
    });
    let mut release = test_input(None);
    release.events.push(egui::Event::PointerMoved(pos));
    release.events.push(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::default(),
    });
    let _ = run_frame(&ctx, release, |ui| {
        styled_slider(ui, &mut value, 0.0, 1.0, 0.01, (DARK.accent, "Mix"));
    });
    assert!(
        value > 0.9,
        "click at the right of the track left the mix at {value}"
    );
}

#[test]
fn a_disabled_slider_offers_no_change_actions() {
    use egui::accesskit::Action;
    let tree = super::accesskit_frame(|ui| {
        let mut off = 0.5;
        ui.add_enabled_ui(false, |ui| {
            styled_slider(ui, &mut off, 0.0, 1.0, 0.1, (DARK.accent, "Off"));
        });
        let mut on = 0.5;
        styled_slider(ui, &mut on, 0.0, 1.0, 0.1, (DARK.accent, "On"));
    });
    let off = node_named(&tree, "Off");
    assert!(!off.supports_action(Action::SetValue));
    assert!(!off.supports_action(Action::Increment));
    assert!(!off.supports_action(Action::Decrement));
    let on = node_named(&tree, "On");
    assert!(on.supports_action(Action::SetValue));
    assert!(on.supports_action(Action::Increment));
    assert!(on.supports_action(Action::Decrement));
}

#[test]
fn a_custom_readout_is_what_the_screen_reader_reads() {
    let mut value = 3.0f32;
    let tree = super::accesskit_frame(|ui| {
        styled_slider(
            ui,
            &mut value,
            -12.0,
            12.0,
            0.1,
            SliderStyle::named(DARK.accent, "EQ gain").value("+3.0 dB"),
        );
    });
    let node = node_named(&tree, "EQ gain");
    assert_eq!(node.value(), Some("+3.0 dB"));
}

#[test]
fn an_explicit_width_keeps_the_row_layout() {
    let ctx = egui::Context::default();
    let mut value = 0.0f32;
    let mut rect = egui::Rect::NOTHING;
    let _ = run_frame(&ctx, test_input(None), |ui| {
        rect = styled_slider(
            ui,
            &mut value,
            0.0,
            1.0,
            0.01,
            SliderStyle::named(DARK.accent, "Mix").width(120.0),
        )
        .rect;
    });
    near(rect.width(), 120.0);
}

#[test]
fn a_logarithmic_track_puts_the_middle_at_the_geometric_mean() {
    let ctx = egui::Context::default();
    let mut value = 100.0f32;
    let mut rect = egui::Rect::NOTHING;
    let _ = run_frame(&ctx, test_input(None), |ui| {
        rect = styled_slider(
            ui,
            &mut value,
            100.0,
            1_600.0,
            1.0,
            SliderStyle::named(DARK.accent, "Release").logarithmic(),
        )
        .rect;
    });
    let pos = rect.center();
    let mut press = test_input(None);
    press.events.push(egui::Event::PointerMoved(pos));
    press.events.push(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::default(),
    });
    let _ = run_frame(&ctx, press, |ui| {
        styled_slider(
            ui,
            &mut value,
            100.0,
            1_600.0,
            1.0,
            SliderStyle::named(DARK.accent, "Release").logarithmic(),
        );
    });
    let mut release = test_input(None);
    release.events.push(egui::Event::PointerMoved(pos));
    release.events.push(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::default(),
    });
    let _ = run_frame(&ctx, release, |ui| {
        styled_slider(
            ui,
            &mut value,
            100.0,
            1_600.0,
            1.0,
            SliderStyle::named(DARK.accent, "Release").logarithmic(),
        );
    });
    near(value, 400.0);
}

fn layouts() -> usize {
    LAYOUTS.with(|count| count.get())
}

fn reset_layouts() {
    LAYOUTS.with(|count| count.set(0));
}

/// The fitted string is the longest prefix that fits with the ellipsis, the
/// whole string when it already fits, and the ellipsis alone when nothing
/// does, at every width.
#[test]
fn fit_text_keeps_the_longest_prefix_that_fits() {
    let ctx = egui::Context::default();
    let font = egui::FontId::proportional(12.0);
    let _ = run_frame(&ctx, test_input(None), |ui| {
        let long = "a".repeat(120);
        let width_of_40 = {
            let mut candidate = "a".repeat(40);
            candidate.push('\u{2026}');
            text_width(ui, &candidate, &font)
        };

        assert_eq!(fit_text(ui, "short", &font, 10_000.0), "short");
        assert_eq!(fit_text(ui, "", &font, 10_000.0), "");
        assert_eq!(fit_text(ui, "", &font, -1.0), "\u{2026}");

        let fitted = fit_text(ui, &long, &font, width_of_40);
        let keep = fitted.chars().count() - 1;
        assert!(fitted.ends_with('\u{2026}'), "{fitted:?}");
        assert!(keep >= 40, "kept {keep} of 120");
        assert!(text_width(ui, &fitted, &font) <= width_of_40);

        let mut longer: String = long.chars().take(keep + 1).collect();
        longer.push('\u{2026}');
        assert!(
            text_width(ui, &longer, &font) > width_of_40,
            "a longer prefix also fit, so the search stopped early"
        );

        // Truncation lands on a character boundary, not inside a code point.
        let accented = "Grüße · Kabellänge · Rückweg ".repeat(6);
        let fitted = fit_text(ui, &accented, &font, 60.0);
        assert!(fitted.ends_with('\u{2026}'), "{fitted:?}");
        assert!(accented.starts_with(fitted.trim_end_matches('\u{2026}')));

        assert_eq!(fit_text(ui, &long, &font, 0.0), "\u{2026}");
    });
}

/// Measuring every prefix would lay out one string per character; the search
/// must stay logarithmic.
#[test]
fn fit_text_measures_a_logarithmic_number_of_prefixes() {
    let ctx = egui::Context::default();
    let font = egui::FontId::proportional(12.0);
    let _ = run_frame(&ctx, test_input(None), |ui| {
        let long = "a".repeat(1_000);
        let width_of_100 = {
            let mut candidate = "a".repeat(100);
            candidate.push('\u{2026}');
            text_width(ui, &candidate, &font)
        };
        reset_layouts();
        let fitted = fit_text(ui, &long, &font, width_of_100);
        assert!(fitted.ends_with('\u{2026}'));
        let measured = layouts();
        assert!(
            measured <= 12,
            "{measured} layouts for a 1000-character string"
        );
    });
}

/// Double-clicks the track 20 % from its left end.
fn double_click_slider(
    min: f32,
    max: f32,
    start: f32,
    style: impl Fn() -> SliderStyle,
) -> (f32, bool) {
    let ctx = egui::Context::default();
    let mut value = start;
    let mut rect = egui::Rect::NOTHING;
    let _ = run_frame(&ctx, test_input(None), |ui| {
        rect = styled_slider(ui, &mut value, min, max, 0.1, style()).rect;
    });
    let at = egui::pos2(rect.left() + rect.width() * 0.2, rect.center().y);
    let mut changed = false;
    for time in [0.0, 0.05] {
        let mut input = test_input(None);
        input.time = Some(time);
        input.events.push(egui::Event::PointerMoved(at));
        for pressed in [true, false] {
            input.events.push(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            });
        }
        let _ = run_frame(&ctx, input, |ui| {
            changed |= styled_slider(ui, &mut value, min, max, 0.1, style()).changed();
        });
    }
    (value, changed)
}

#[test]
fn a_double_click_centres_a_range_across_zero() {
    let (value, changed) =
        double_click_slider(-12.0, 12.0, 6.0, || SliderStyle::named(DARK.accent, "Gain"));
    near(value, 0.0);
    assert!(changed);
}

#[test]
fn a_double_click_restores_the_given_default() {
    let (value, _) = double_click_slider(0.0, 100.0, 30.0, || {
        SliderStyle::named(DARK.accent, "Wet").reset(100.0)
    });
    near(value, 100.0);
    let (value, _) = double_click_slider(-60.0, 0.0, -40.0, || {
        SliderStyle::named(DARK.accent, "Level").reset(-12.0)
    });
    near(value, -12.0);
}

#[test]
fn a_double_click_without_a_default_only_sets_the_click() {
    let (value, _) =
        double_click_slider(0.0, 1.0, 0.9, || SliderStyle::named(DARK.accent, "Width"));
    assert!(
        value < 0.5,
        "the click should still set the slider, got {value}"
    );
}

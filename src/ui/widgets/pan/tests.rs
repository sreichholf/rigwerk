use super::{dragged_pan, format_pan, step_to, wheel_steps};

#[test]
fn the_pan_reads_as_a_side_in_hundredths() {
    assert_eq!(format_pan(0.0), "C");
    assert_eq!(format_pan(0.004), "C");
    assert_eq!(format_pan(-0.004), "C");
    assert_eq!(format_pan(-0.4), "L40");
    assert_eq!(format_pan(0.8), "R80");
    assert_eq!(format_pan(-1.0), "L100");
    assert_eq!(format_pan(1.0), "R100");
}

#[test]
fn a_double_click_centres_the_pan() {
    use eframe::egui::{self, Event, Modifiers, PointerButton};

    use crate::ui::widgets::{run_frame, test_input};

    let ctx = egui::Context::default();
    let mut pan = 0.6_f32;
    let mut rect = egui::Rect::NOTHING;
    let draw = |events: Vec<Event>, pan: &mut f32, rect: &mut egui::Rect| {
        let mut input = test_input(None);
        input.events = events;
        run_frame(&ctx, input, |ui| {
            *rect = super::pan_knob(ui, pan, "Pan").rect;
        });
    };
    draw(Vec::new(), &mut pan, &mut rect);
    let at = rect.center();
    let press = |pressed| Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::default(),
    };
    for _ in 0..2 {
        draw(
            vec![Event::PointerMoved(at), press(true)],
            &mut pan,
            &mut rect,
        );
        draw(vec![press(false)], &mut pan, &mut rect);
    }
    assert_eq!(pan, 0.0);
}

#[test]
fn a_drag_right_or_up_turns_the_pan_right() {
    use eframe::egui::vec2;

    let near = |actual: f32, expected: f32| {
        assert!((actual - expected).abs() < 1.0e-4, "{actual} != {expected}");
    };
    near(dragged_pan(0.0, vec2(10.0, 0.0), false), 0.1);
    near(dragged_pan(0.0, vec2(0.0, -10.0), false), 0.1);
    near(dragged_pan(0.0, vec2(-10.0, 0.0), false), -0.1);
    near(dragged_pan(0.0, vec2(10.0, 0.0), true), 0.02);
    near(dragged_pan(0.9, vec2(50.0, 0.0), false), 1.0);
}

#[test]
fn a_slow_drag_turns_the_pan_and_retraces_to_its_start() {
    use eframe::egui::vec2;

    let mut exact = 0.0;
    for _ in 0..10 {
        exact = dragged_pan(exact, vec2(1.0, 0.0), true);
    }
    assert!((step_to(exact, 0.01) - 0.02).abs() < 1.0e-4, "{exact}");
    for _ in 0..20 {
        exact = dragged_pan(exact, vec2(0.7, 0.0), false);
    }
    for _ in 0..20 {
        exact = dragged_pan(exact, vec2(-0.7, 0.0), false);
    }
    assert!((step_to(exact, 0.01) - 0.02).abs() < 1.0e-4, "{exact}");
}

#[test]
fn wheel_fractions_add_up_to_a_step() {
    let mut carried = 0.0;
    let mut turned = 0.0;
    for _ in 0..5 {
        let (steps, rest) = wheel_steps(carried, 0.2);
        turned += steps;
        carried = rest;
    }
    assert!((turned - 1.0_f32).abs() < 1.0e-6, "{turned} {carried}");
    assert_eq!(wheel_steps(0.0, -1.0), (-1.0, 0.0));
}

#[test]
fn the_wheel_over_the_knob_does_not_scroll_the_view() {
    use eframe::egui::{self, Event, MouseWheelUnit, Vec2};

    use crate::ui::widgets::{run_frame, test_input};

    let ctx = egui::Context::default();
    let mut pan = 0.0_f32;
    let mut rect = egui::Rect::NOTHING;
    let _ = run_frame(&ctx, test_input(None), |ui| {
        rect = super::pan_knob(ui, &mut pan, "Pan").rect;
    });
    let mut left = Vec2::ZERO;
    let mut input = test_input(None);
    input.events = vec![
        Event::PointerMoved(rect.center()),
        Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: Vec2::new(0.0, 1.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::default(),
        },
    ];
    let _ = run_frame(&ctx, input, |ui| {
        super::pan_knob(ui, &mut pan, "Pan");
        left = ui.input(|input| input.smooth_scroll_delta);
    });
    assert!(pan > 0.0, "the wheel turned the knob");
    assert_eq!(left, Vec2::ZERO);
    // egui feeds the rest of a notch in over the following frames.
    for frame in 1..=10 {
        let _ = run_frame(&ctx, test_input(None), |ui| {
            super::pan_knob(ui, &mut pan, "Pan");
            left = ui.input(|input| input.smooth_scroll_delta);
        });
        assert_eq!(left, Vec2::ZERO, "frame {frame}");
    }
}

use super::format_pan;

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
            *rect = super::pan_slider(ui, pan, 200.0, egui::Color32::WHITE, "Pan").rect;
        });
    };
    draw(Vec::new(), &mut pan, &mut rect);
    let at = egui::pos2(rect.left() + rect.width() * 0.8, rect.center().y);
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

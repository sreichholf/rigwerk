use super::path_dot;
use crate::ui::widgets::{accesskit_frame, node_named, run_frame, test_input};
use eframe::egui::{self, accesskit::Toggled};

#[test]
fn a_path_dot_is_named_and_reports_whether_it_is_filled() {
    let tree = accesskit_frame(|ui| {
        path_dot(ui, 0, true, "Room");
        path_dot(ui, 1, false, "Drive plays");
    });
    let room = node_named(&tree, "Room");
    assert_eq!(room.role(), egui::Role::Button);
    assert_eq!(room.toggled(), Some(Toggled::True));
    assert_eq!(
        node_named(&tree, "Drive plays").toggled(),
        Some(Toggled::False)
    );
}

#[test]
fn a_path_dot_sits_on_the_row_not_at_its_centre() {
    let ctx = egui::Context::default();
    let row = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(200.0, 40.0));
    let mut dot = egui::Rect::NOTHING;
    let _ = run_frame(&ctx, test_input(None), |ui| {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(row)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        dot = path_dot(&mut child, 0, true, "Room").rect;
    });
    assert_eq!(dot.left(), row.left());
    assert_eq!(dot.center().y, row.center().y);
}

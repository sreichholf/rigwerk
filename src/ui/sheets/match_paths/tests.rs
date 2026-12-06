use crate::app::blank_app;
use crate::app::match_paths::{MatchPathRow, MatchPathsResult};
use crate::app::screen::Sheet;
use crate::ui::widgets::{accesskit_frame, node_named};

#[test]
fn the_match_paths_sheet_names_its_reference_and_measure() {
    let mut app = blank_app();
    app.open_sheet(Sheet::MatchPaths);
    let tree = accesskit_frame(|ui| app.sheet_body(ui, 600.0));
    let target = node_named(&tree, "Target");
    assert_eq!(
        target.toggled(),
        Some(eframe::egui::accesskit::Toggled::True)
    );
    let _ = node_named(&tree, "A path");
    let _ = node_named(&tree, "Reference loudness");
    let _ = node_named(&tree, "Measure");
}

#[test]
fn apply_explains_why_it_is_disabled() {
    let mut app = blank_app();
    app.match_paths_result = Some(MatchPathsResult {
        rows: vec![MatchPathRow {
            slot: 0,
            measured_lufs: -20.0,
            blocks: 1,
            current_db: 0.0,
            new_db: 0.0,
            change_db: 0.0,
            reason: None,
            ticked: false,
            clamped: false,
        }],
        reference_lufs: -18.0,
        reference_path: None,
    });
    app.match_paths_ticks = vec![false];
    app.open_sheet(Sheet::MatchPaths);
    let tree = accesskit_frame(|ui| app.sheet_body(ui, 600.0));
    let apply = node_named(&tree, "Apply");
    assert!(apply.is_disabled());
    assert_eq!(
        apply.description(),
        Some("Tick a path with a measured change")
    );
}

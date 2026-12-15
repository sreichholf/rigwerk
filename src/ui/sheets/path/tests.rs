use crate::ui::widgets::format_db;

#[test]
fn the_path_view_leaves_the_cab_buffers_on_the_path() {
    use super::PathView;
    use crate::app::paths::SignalPath;
    use rigwerk_audio::PathMix;

    let left = vec![0.25_f32; 64];
    let right = vec![-0.5_f32; 64];
    let left_at = left.as_ptr();
    let right_at = right.as_ptr();
    let path = SignalPath {
        name: "Amp".to_owned(),
        colour: 2,
        mix: PathMix {
            level_db: -6.0,
            ..PathMix::default()
        },
        cab_raw: Some((48_000, left, right)),
        ..SignalPath::default()
    };

    let view = PathView::new(&path);

    assert_eq!(view.name, "Amp");
    assert_eq!(view.colour, 2);
    assert_eq!(view.mix.level_db, -6.0);
    let (rate, left, right) = path.cab_raw.as_ref().expect("the buffers stay on the path");
    assert_eq!(*rate, 48_000);
    assert_eq!(left.as_ptr(), left_at);
    assert_eq!(right.as_ptr(), right_at);
    assert_eq!(left.len(), 64);
}

#[test]
fn a_level_reads_with_the_real_minus_and_one_decimal() {
    assert_eq!(format_db(0.0, 1), "0.0 dB");
    assert_eq!(format_db(-6.0, 1), "−6.0 dB");
    assert_eq!(format_db(1.5, 1), "+1.5 dB");
}

#[test]
fn the_source_grid_and_the_output_chips_are_named() {
    use crate::app::blank_app;
    use crate::app::screen::Sheet;
    use crate::ui::widgets::{accesskit_frame, node_named};

    let mut app = blank_app();
    app.open_sheet(Sheet::Path { path: 0 });
    let tree = accesskit_frame(|ui| app.sheet_body(ui, 600.0));
    let in_one = node_named(&tree, "In 1 to L");
    assert_eq!(in_one.role(), eframe::egui::Role::CheckBox);
    let _ = node_named(&tree, "In 1 to R");
    let _ = node_named(&tree, "In 2 to L");
    let _ = node_named(&tree, "In 2 to R");
    let left = node_named(&tree, "Path output L");
    assert_eq!(left.toggled(), Some(eframe::egui::accesskit::Toggled::True));
    let _ = node_named(&tree, "Path output R");
}

#[test]
fn the_path_sheet_has_one_match_control_and_needs_two_paths_for_the_link() {
    use crate::app::blank_app;
    use crate::app::screen::Sheet;
    use crate::ui::widgets::{accesskit_frame, node_named};

    let mut app = blank_app();
    app.open_sheet(Sheet::Path { path: 0 });
    let tree = accesskit_frame(|ui| app.sheet_body(ui, 600.0));
    let match_value = node_named(&tree, "Path match");
    assert_eq!(match_value.role(), eframe::egui::Role::Slider);
    let names: Vec<String> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label().map(str::to_owned))
        .collect();
    assert!(!names.iter().any(|name| name == "Match paths…"));
    assert!(
        !tree.nodes.iter().any(|(_, node)| {
            node.role() == eframe::egui::Role::Button && node.label() == Some("Match")
        }),
        "the per-output Match buttons are gone"
    );

    app.duplicate_path(0).expect("a second path");
    let tree = accesskit_frame(|ui| app.sheet_body(ui, 600.0));
    let _ = node_named(&tree, "Match paths…");
}

#[test]
fn the_sheet_lists_the_sends_on_both_ends() {
    use crate::app::blank_app;
    use crate::app::screen::Sheet;
    use crate::ui::widgets::{accesskit_frame, node_named};

    let mut app = blank_app();
    let fx = app.add_return().expect("slot 1");
    app.set_path_send(0, fx, -6.0);

    app.select_path(0);
    app.open_sheet(Sheet::Path { path: 0 });
    let tree = accesskit_frame(|ui| app.sheet_body(ui, 600.0));
    assert_eq!(node_named(&tree, "Send to FX").value(), Some("−6.0 dB"));
    let _ = node_named(&tree, "In 1 to L");
    let _ = node_named(&tree, "Solo");

    app.select_path(fx);
    app.open_sheet(Sheet::Path { path: fx });
    let tree = accesskit_frame(|ui| app.sheet_body(ui, 600.0));
    assert_eq!(node_named(&tree, "Send from Main").value(), Some("−6.0 dB"));
    assert_eq!(
        node_named(&tree, "Sends").toggled(),
        Some(eframe::egui::accesskit::Toggled::True)
    );
    let names: Vec<String> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label().map(str::to_owned))
        .collect();
    assert!(
        !names.iter().any(|name| name == "In 1 to L"),
        "no input grid"
    );
    assert!(!names.iter().any(|name| name == "Solo"), "solo-safe");
}

#[test]
fn a_send_at_the_bottom_reads_off() {
    use super::send_label;
    assert_eq!(send_label(rigwerk_audio::SEND_OFF_DB), "Off");
    assert_eq!(send_label(-12.0), "−12.0 dB");
}

#[test]
fn duplicate_as_double_is_offered_on_an_input_path_only() {
    use crate::app::blank_app;
    use crate::app::screen::Sheet;
    use crate::ui::widgets::{accesskit_frame, node_named};
    use rigwerk_audio::PathFeed;

    let mut app = blank_app();
    app.open_sheet(Sheet::Path { path: 0 });
    let tree = accesskit_frame(|ui| app.sheet_body(ui, 600.0));
    assert!(!node_named(&tree, "Duplicate as double").is_disabled());
    assert!(!node_named(&tree, "Duplicate (muted)").is_disabled());

    app.path_mut().mix.feed = PathFeed::Sends;
    let tree = accesskit_frame(|ui| app.sheet_body(ui, 600.0));
    assert!(node_named(&tree, "Duplicate as double").is_disabled());
    assert!(!node_named(&tree, "Duplicate (muted)").is_disabled());
}

#[test]
fn the_path_sheet_pans_the_path() {
    use crate::app::blank_app;
    use crate::app::screen::Sheet;
    use crate::ui::widgets::{accesskit_frame, node_named};

    let mut app = blank_app();
    app.set_path_pan(0, 0.8);
    app.open_sheet(Sheet::Path { path: 0 });
    let tree = accesskit_frame(|ui| app.sheet_body(ui, 600.0));
    assert_eq!(node_named(&tree, "Pan").value(), Some("R80"));
}

#[test]
fn narrow_path_sheet_columns_stack_instead_of_running_off_screen() {
    use crate::app::blank_app;
    use crate::app::screen::Sheet;
    use crate::ui::theme::configure_style;
    use crate::ui::widgets::{node_named, run_frame, test_input};

    let tree_at = |width: f32| {
        let mut app = blank_app();
        app.open_sheet(Sheet::Path { path: 0 });
        let ctx = eframe::egui::Context::default();
        configure_style(&ctx);
        ctx.enable_accesskit();
        let mut input = test_input(None);
        input.screen_rect = Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(width, 700.0),
        ));
        run_frame(&ctx, input, |ui| app.sheet_body(ui, 600.0))
            .platform_output
            .accesskit_update
            .expect("accesskit tree")
    };

    let narrow = tree_at(660.0);
    let outputs = node_named(&narrow, "Path output L")
        .bounds()
        .expect("left column");
    let pan = node_named(&narrow, "Pan").bounds().expect("right column");
    assert!(
        pan.y0 >= outputs.y1,
        "columns did not stack: {pan:?} {outputs:?}"
    );
    assert!(outputs.x1 <= 660.5 && pan.x1 <= 660.5);

    let wide = tree_at(800.0);
    let outputs = node_named(&wide, "Path output L")
        .bounds()
        .expect("left column");
    let pan = node_named(&wide, "Pan").bounds().expect("right column");
    assert!(
        pan.x0 > outputs.x1,
        "wide columns did not sit side by side: {pan:?} {outputs:?}"
    );
}

fn path_sheet_tree(
    ctx: &eframe::egui::Context,
    app: &mut crate::app::RigWerkApp,
    events: Vec<eframe::egui::Event>,
) -> eframe::egui::accesskit::TreeUpdate {
    use crate::ui::widgets::{run_frame, test_input};
    let mut input = test_input(None);
    input.screen_rect = Some(eframe::egui::Rect::from_min_size(
        eframe::egui::Pos2::ZERO,
        eframe::egui::vec2(800.0, 700.0),
    ));
    input.events = events;
    run_frame(ctx, input, |ui| app.sheet_body(ui, 600.0))
        .platform_output
        .accesskit_update
        .expect("accesskit tree")
}

fn text_field_node<'a>(
    tree: &'a eframe::egui::accesskit::TreeUpdate,
    name: &str,
) -> &'a eframe::egui::accesskit::Node {
    tree.nodes
        .iter()
        .find(|(_, node)| {
            node.role() == eframe::egui::Role::TextInput && node.label() == Some(name)
        })
        .map(|(_, node)| node)
        .unwrap_or_else(|| panic!("no text field named {name}"))
}

fn click_field(ctx: &eframe::egui::Context, app: &mut crate::app::RigWerkApp, name: &str) {
    use crate::ui::widgets::test_input;
    let tree = path_sheet_tree(ctx, app, Vec::new());
    let bounds = text_field_node(&tree, name).bounds().expect("field bounds");
    let at = eframe::egui::pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    );
    let mut input = test_input(None);
    input.screen_rect = Some(eframe::egui::Rect::from_min_size(
        eframe::egui::Pos2::ZERO,
        eframe::egui::vec2(800.0, 700.0),
    ));
    input.events = vec![
        eframe::egui::Event::PointerMoved(at),
        eframe::egui::Event::PointerButton {
            pos: at,
            button: eframe::egui::PointerButton::Primary,
            pressed: true,
            modifiers: eframe::egui::Modifiers::default(),
        },
        eframe::egui::Event::PointerButton {
            pos: at,
            button: eframe::egui::PointerButton::Primary,
            pressed: false,
            modifiers: eframe::egui::Modifiers::default(),
        },
    ];
    let _ = crate::ui::widgets::run_frame(ctx, input, |ui| app.sheet_body(ui, 600.0));
}

#[test]
fn a_closed_path_sheet_drops_its_rename_draft() {
    use crate::app::blank_app;
    use crate::app::screen::Sheet;
    use crate::ui::theme::configure_style;

    let ctx = eframe::egui::Context::default();
    configure_style(&ctx);
    ctx.enable_accesskit();
    let mut app = blank_app();
    let original = app.paths[0].as_ref().unwrap().name.clone();
    app.open_sheet(Sheet::Path { path: 0 });
    click_field(&ctx, &mut app, "Name");
    let _ = path_sheet_tree(
        &ctx,
        &mut app,
        vec![eframe::egui::Event::Text("X".to_owned())],
    );
    let tree = path_sheet_tree(&ctx, &mut app, Vec::new());
    let typed = text_field_node(&tree, "Name").value().map(str::to_owned);
    assert_eq!(typed.as_deref(), Some(format!("{original}X").as_str()));

    app.close_sheet();
    let _ = crate::ui::widgets::run_frame(&ctx, crate::ui::widgets::test_input(None), |_| {});
    app.open_sheet(Sheet::Path { path: 0 });
    let tree = path_sheet_tree(&ctx, &mut app, Vec::new());
    assert_eq!(
        text_field_node(&tree, "Name").value(),
        Some(original.as_str()),
        "a reopened sheet showed the old draft"
    );
}

#[test]
fn an_external_path_rename_resets_the_sheet_draft() {
    use crate::app::blank_app;
    use crate::app::screen::Sheet;
    use crate::ui::theme::configure_style;

    let ctx = eframe::egui::Context::default();
    configure_style(&ctx);
    ctx.enable_accesskit();
    let mut app = blank_app();
    app.open_sheet(Sheet::Path { path: 0 });
    click_field(&ctx, &mut app, "Name");
    let _ = path_sheet_tree(
        &ctx,
        &mut app,
        vec![eframe::egui::Event::Text("X".to_owned())],
    );
    app.paths[0].as_mut().unwrap().name = "Lead".to_owned();
    let tree = path_sheet_tree(&ctx, &mut app, Vec::new());
    assert_eq!(
        text_field_node(&tree, "Name").value(),
        Some("Lead"),
        "the unedited draft hid the new path name"
    );
}

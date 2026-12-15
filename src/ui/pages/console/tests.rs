use super::{strip_rects, strips_width, trim_line};
use crate::app::blank_app;
use crate::app::chain::ChainStage;
use crate::app::output_devices::AddOutputBlocker;
use crate::app::paths::PathBlocker;
use crate::app::screen::Sheet;
use crate::app::RigWerkApp;
use crate::ui::theme::configure_style;
use crate::ui::widgets::{accesskit_frame, node_named, run_frame, test_input};
use eframe::App as _;
use rigwerk_audio::{PluginFormat, PluginPref};

#[test]
fn strips_sit_one_point_apart() {
    assert_eq!(strips_width(0, 172.0), 0.0);
    assert_eq!(strips_width(1, 172.0), 172.0);
    assert_eq!(strips_width(4, 172.0), 4.0 * 172.0 + 3.0);
    let rects = strip_rects(10.0, 20.0, 3, 96.0, 400.0);
    assert_eq!(rects[1].left(), 10.0 + 97.0);
    assert_eq!(rects[2].right(), 10.0 + strips_width(3, 96.0));
    assert!(rects.iter().all(|rect| rect.height() == 400.0));
}

#[test]
fn the_add_columns_say_why_they_are_off() {
    assert_eq!(
        PathBlocker::MaxPaths.text(),
        "Four paths is the most RigWerk runs."
    );
    assert_eq!(
        PathBlocker::FadingOut.text(),
        "A removed path is still fading out. Try again in a moment."
    );
    assert_eq!(
        AddOutputBlocker::Full.text(),
        "Four extra outputs is the maximum for now"
    );
}

#[test]
fn every_strip_names_its_controls() {
    let mut app = blank_app();
    let tree = accesskit_frame(|ui| app.console_page(ui));
    for name in [
        "In 1",
        "In 2",
        "Scope",
        "Input gain level",
        "Source",
        "Pre EQ",
        "NAM",
        "Cab",
        "Gate",
        "Post EQ",
        "+ Add effect",
        "Main level",
        "Mute Main",
        "Solo Main",
        "Main path",
        "Master level",
        "Mute Master",
        "Main plays",
        "Metronome",
        "Add path",
        "Add output",
    ] {
        let _ = node_named(&tree, name);
    }
}

#[test]
fn the_paths_header_hides_match_paths_with_one_path() {
    use crate::ui::widgets::run_frame;
    let mut app = blank_app();
    let ctx = eframe::egui::Context::default();
    ctx.enable_accesskit();
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(1200.0, 700.0),
        )),
        ..Default::default()
    };
    let output = run_frame(&ctx, input, |ui| app.console_page(ui));
    let tree = output
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let names: Vec<String> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label().map(str::to_owned))
        .collect();
    assert!(!names.iter().any(|name| name == "Match paths"));
}

#[test]
fn the_paths_header_offers_match_paths_at_the_normal_width() {
    use crate::ui::widgets::run_frame;
    let mut app = blank_app();
    app.duplicate_path(0).expect("a second path");
    let ctx = eframe::egui::Context::default();
    ctx.enable_accesskit();
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(1200.0, 700.0),
        )),
        ..Default::default()
    };
    let output = run_frame(&ctx, input, |ui| app.console_page(ui));
    let tree = output
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let _ = node_named(&tree, "Match paths");
}

#[test]
fn the_trim_line_shows_only_when_the_trim_is_not_zero() {
    assert_eq!(trim_line("match", 0.0), None);
    assert_eq!(trim_line("match", 2.5).as_deref(), Some("match +2.5"));
    assert_eq!(trim_line("trim", -1.5).as_deref(), Some("trim −1.5"));
}

#[test]
fn a_path_match_shows_on_its_strip() {
    let mut app = blank_app();
    app.set_path_match(0, 2.5);
    let tree = accesskit_frame(|ui| app.console_page(ui));
    let _ = node_named(&tree, "match +2.5");

    app.set_path_match(0, 0.0);
    let tree = accesskit_frame(|ui| app.console_page(ui));
    let names: Vec<String> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label().map(str::to_owned))
        .collect();
    assert!(!names.iter().any(|name| name == "match +2.5"));
}

#[test]
fn an_output_trim_shows_on_its_strip() {
    let mut app = blank_app();
    app.set_output_trim(0, 3.0);
    let tree = accesskit_frame(|ui| app.console_page(ui));
    let _ = node_named(&tree, "trim +3.0");

    app.clear_output_learn(0);
    let tree = accesskit_frame(|ui| app.console_page(ui));
    let names: Vec<String> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label().map(str::to_owned))
        .collect();
    assert!(!names.iter().any(|name| name == "trim +3.0"));
}

#[test]
fn an_open_sheet_puts_a_meter_under_each_name() {
    let mut app = blank_app();
    app.open_sheet(Sheet::Path { path: 0 });
    let tree = accesskit_frame(|ui| app.console_page(ui));
    for name in ["Input meter", "Main meter", "Master meter"] {
        let _ = node_named(&tree, name);
    }
}

fn top_of(tree: &eframe::egui::accesskit::TreeUpdate, name: &str) -> f64 {
    node_named(tree, name).bounds().expect("bounds").y0
}

#[test]
fn the_double_row_comes_first_and_not_on_a_return() {
    let mut app = blank_app();
    let tree = accesskit_frame(|ui| app.console_page(ui));
    assert!(top_of(&tree, "Double") < top_of(&tree, "Pitch"));
    assert!(top_of(&tree, "Pitch") < top_of(&tree, "Pre EQ"));
    assert_eq!(node_named(&tree, "Double").value(), Some("Off"));

    app.path_mut().mix.feed = rigwerk_audio::PathFeed::Sends;
    let tree = accesskit_frame(|ui| app.console_page(ui));
    assert!(
        !tree
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some("Double")),
        "a return has no double"
    );
}

/// `window` is the screenshot size.  The console is what is left under the
/// title bar and the status bar, inside the page margin.
fn console_at(
    app: &mut RigWerkApp,
    window: eframe::egui::Vec2,
) -> eframe::egui::accesskit::TreeUpdate {
    let ctx = eframe::egui::Context::default();
    configure_style(&ctx);
    ctx.enable_accesskit();
    let inner = eframe::egui::vec2(window.x - 24.0, window.y - 52.0 - 30.0 - 24.0);
    let input = eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            inner,
        )),
        ..Default::default()
    };
    run_frame(&ctx, input, |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree")
}

fn y_of(tree: &eframe::egui::accesskit::TreeUpdate, name: &str) -> (f64, f64) {
    let bounds = node_named(tree, name)
        .bounds()
        .unwrap_or_else(|| panic!("{name} has no bounds"));
    (bounds.y0, bounds.y1)
}

fn add_effect(app: &mut RigWerkApp) {
    // A missing file still takes a row, which is all the layout needs.
    let before = app.engine.plugin_views(0).len();
    let _ = app.engine.add_plugin(
        0,
        PluginPref {
            path: "Limiter.vst3".to_owned(),
            format: PluginFormat::Vst3,
            name: "Limiter".to_owned(),
            ..PluginPref::default()
        },
    );
    assert_eq!(app.engine.plugin_views(0).len(), before + 1);
}

#[test]
fn the_latency_line_stays_above_the_fader_when_the_chain_does_not_fit() {
    let mut app = blank_app();
    add_effect(&mut app);
    let tree = console_at(&mut app, eframe::egui::vec2(1040.0, 700.0));
    let (_, limiter_bottom) = y_of(&tree, "Limiter");
    let (_, add_bottom) = y_of(&tree, "+ Add effect");
    let (post_top, _) = y_of(&tree, "Post EQ");
    let (fader_top, _) = y_of(&tree, "Main level");
    assert!(
        limiter_bottom < fader_top,
        "the effect row ends at {limiter_bottom}, on the fader at {fader_top}"
    );
    assert!(
        add_bottom < fader_top + 8.0,
        "+ Add effect ends at {add_bottom}, fader at {fader_top}"
    );
    assert!(
        post_top > fader_top,
        "Post EQ at {post_top} is pinned above the fader at {fader_top}"
    );
}

#[test]
fn one_nam_at_the_design_size_keeps_the_tail_above_the_latency_line() {
    let mut app = blank_app();
    add_effect(&mut app);
    let tree = console_at(&mut app, eframe::egui::vec2(1440.0, 900.0));
    let (_, add_bottom) = y_of(&tree, "+ Add effect");
    let (gate_top, _) = y_of(&tree, "Gate");
    let (_, post_bottom) = y_of(&tree, "Post EQ");
    let (fader_top, _) = y_of(&tree, "Main level");
    assert!(add_bottom < gate_top, "the tail is out of order");
    assert!(
        post_bottom + 16.0 <= fader_top,
        "Post EQ ends at {post_bottom}, fader at {fader_top}"
    );
}

#[test]
fn two_nam_blocks_at_the_design_size_leave_the_latency_slot() {
    let mut app = blank_app();
    add_effect(&mut app);
    add_effect(&mut app);
    app.add_nam_block(0).expect("first block");
    app.add_nam_block(0).expect("second block");
    // The off Comp row is one more than the design size fits.  Hide the
    // off stages, as a player with this many blocks would; with every off
    // row shown the column scrolls, which is the intended fallback.
    app.toggle_hide_disabled();
    let tree = console_at(&mut app, eframe::egui::vec2(1440.0, 900.0));
    let (_, post_bottom) = y_of(&tree, "Post EQ");
    let (fader_top, _) = y_of(&tree, "Main level");
    assert!(
        post_bottom + 16.0 <= fader_top,
        "Post EQ ends at {post_bottom}, fader at {fader_top}"
    );
}

#[test]
fn each_path_strip_has_a_pan() {
    let mut app = blank_app();
    let tree = accesskit_frame(|ui| app.console_page(ui));
    assert_eq!(node_named(&tree, "Main pan").value(), Some("C"));
    app.set_path_pan(0, -0.4);
    let tree = accesskit_frame(|ui| app.console_page(ui));
    assert_eq!(node_named(&tree, "Main pan").value(), Some("L40"));
}

#[test]
fn hiding_disabled_takes_off_stages_out_of_the_chain() {
    let mut app = blank_app();
    app.set_stage_on(0, ChainStage::PreEq, false);
    app.toggle_hide_disabled();
    let tree = accesskit_frame(|ui| app.console_page(ui));
    let names: Vec<String> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label().map(str::to_owned))
        .collect();
    assert!(!names.iter().any(|name| name == "Pre EQ"));
    assert!(names.iter().any(|name| name == "NAM"), "the add row stays");
    let _ = node_named(&tree, "Show all");

    app.toggle_hide_disabled();
    let tree = accesskit_frame(|ui| app.console_page(ui));
    let _ = node_named(&tree, "Pre EQ");
}

#[test]
fn hiding_disabled_takes_bypassed_effects_out_of_the_chain() {
    let mut app = blank_app();
    app.engine.restore_plugins(
        0,
        vec![PluginPref {
            name: "Limiter".to_owned(),
            path: "Limiter.vst3".to_owned(),
            bypass: true,
            ..PluginPref::default()
        }],
    );
    app.toggle_hide_disabled();
    let tree = accesskit_frame(|ui| app.console_page(ui));
    let names: Vec<String> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label().map(str::to_owned))
        .collect();
    assert!(!names.iter().any(|name| name == "Limiter"));

    app.toggle_hide_disabled();
    let tree = accesskit_frame(|ui| app.console_page(ui));
    let _ = node_named(&tree, "Limiter");
}

#[test]
fn hiding_disabled_keeps_the_chain_inside_its_strip() {
    let mut app = blank_app();
    add_effect(&mut app);
    add_effect(&mut app);
    app.add_nam_block(0).expect("a NAM block");
    app.set_stage_on(0, ChainStage::Nam(0), false);
    app.set_stage_on(0, ChainStage::PreEq, false);
    app.toggle_hide_disabled();
    let _ = console_at(&mut app, eframe::egui::vec2(1040.0, 700.0));
    let _ = console_at(&mut app, eframe::egui::vec2(1440.0, 900.0));
}

fn click(input: &mut eframe::egui::RawInput, at: eframe::egui::Pos2) {
    input.events.push(eframe::egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        input.events.push(eframe::egui::Event::PointerButton {
            pos: at,
            button: eframe::egui::PointerButton::Primary,
            pressed,
            modifiers: eframe::egui::Modifiers::default(),
        });
    }
}

fn console_input() -> eframe::egui::RawInput {
    eframe::egui::RawInput {
        screen_rect: Some(eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(1440.0, 900.0),
        )),
        ..Default::default()
    }
}

fn center(tree: &eframe::egui::accesskit::TreeUpdate, name: &str) -> eframe::egui::Pos2 {
    let bounds = node_named(tree, name).bounds().expect(name);
    eframe::egui::pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    )
}

fn path_menu_tree(
    app: &mut RigWerkApp,
    ctx: &eframe::egui::Context,
    input: eframe::egui::RawInput,
) -> eframe::egui::accesskit::TreeUpdate {
    run_frame(ctx, input, |ui| app.path_menu(ui, 0, "Main"))
        .platform_output
        .accesskit_update
        .expect("accesskit tree")
}

fn has_label(tree: &eframe::egui::accesskit::TreeUpdate, name: &str) -> bool {
    tree.nodes
        .iter()
        .any(|(_, node)| node.label() == Some(name))
}

#[test]
fn the_path_menu_hides_a_stage_and_shows_it_off() {
    let mut app = blank_app();
    let ctx = eframe::egui::Context::default();
    configure_style(&ctx);
    ctx.enable_accesskit();
    let tree = path_menu_tree(&mut app, &ctx, test_input(None));
    let mut input = test_input(None);
    click(&mut input, center(&tree, "Stages ▸"));
    let _ = path_menu_tree(&mut app, &ctx, input);
    let _ = path_menu_tree(&mut app, &ctx, test_input(None));
    let tree = path_menu_tree(&mut app, &ctx, test_input(None));
    let mut input = test_input(None);
    click(&mut input, center(&tree, "Pre EQ"));
    let _ = path_menu_tree(&mut app, &ctx, input);
    assert!(!app.paths[0].as_ref().unwrap().shown.pre_eq);
    assert!(!app.stage_on(0, ChainStage::PreEq));
    let tree = accesskit_frame(|ui| app.console_page(ui));
    assert!(!has_label(&tree, "Pre EQ"), "the row is gone");

    let tree = path_menu_tree(&mut app, &ctx, test_input(None));
    let mut input = test_input(None);
    click(&mut input, center(&tree, "Stages ▸"));
    let _ = path_menu_tree(&mut app, &ctx, input);
    let _ = path_menu_tree(&mut app, &ctx, test_input(None));
    let tree = path_menu_tree(&mut app, &ctx, test_input(None));
    let mut input = test_input(None);
    click(&mut input, center(&tree, "Pre EQ"));
    let _ = path_menu_tree(&mut app, &ctx, input);
    assert!(app.paths[0].as_ref().unwrap().shown.pre_eq);
    assert!(!app.stage_on(0, ChainStage::PreEq), "it comes back off");
    let tree = accesskit_frame(|ui| app.console_page(ui));
    assert!(has_label(&tree, "Pre EQ"), "the row is back");
}

/// Right-clicks the row named `name` and returns the tree with its menu.
fn row_menu_tree(
    app: &mut RigWerkApp,
    ctx: &eframe::egui::Context,
    name: &str,
) -> eframe::egui::accesskit::TreeUpdate {
    let tree = run_frame(ctx, console_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = center(&tree, name);
    let mut input = console_input();
    input.events.push(eframe::egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        input.events.push(eframe::egui::Event::PointerButton {
            pos: at,
            button: eframe::egui::PointerButton::Secondary,
            pressed,
            modifiers: eframe::egui::Modifiers::default(),
        });
    }
    let _ = run_frame(ctx, input, |ui| app.console_page(ui));
    let _ = run_frame(ctx, console_input(), |ui| app.console_page(ui));
    run_frame(ctx, console_input(), |ui| app.console_page(ui))
        .platform_output
        .accesskit_update
        .expect("accesskit tree")
}

#[test]
fn the_row_menu_removes_a_builtin_from_the_console() {
    let mut app = blank_app();
    let ctx = eframe::egui::Context::default();
    configure_style(&ctx);
    ctx.enable_accesskit();
    let tree = row_menu_tree(&mut app, &ctx, "Gate");
    let at = center(&tree, "Remove");
    let mut input = console_input();
    click(&mut input, at);
    let _ = run_frame(&ctx, input, |ui| app.console_page(ui));
    assert!(!app.paths[0].as_ref().unwrap().shown.gate);
    let tree = accesskit_frame(|ui| app.console_page(ui));
    assert!(!has_label(&tree, "Gate"));
}

#[test]
fn an_effect_row_menu_remove_needs_a_second_click() {
    use crate::app::screen::ConfirmAction;

    let mut app = blank_app();
    add_effect(&mut app);
    let ctx = eframe::egui::Context::default();
    configure_style(&ctx);
    ctx.enable_accesskit();
    let run = |app: &mut RigWerkApp, input: eframe::egui::RawInput| {
        let mut frame = eframe::Frame::_new_kittest();
        run_frame(&ctx, input, |ui| app.ui(ui, &mut frame))
    };
    let tree = run(&mut app, console_input())
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = center(&tree, "Limiter");
    let mut input = console_input();
    input.events.push(eframe::egui::Event::PointerMoved(at));
    input.events.push(eframe::egui::Event::PointerButton {
        pos: at,
        button: eframe::egui::PointerButton::Secondary,
        pressed: true,
        modifiers: eframe::egui::Modifiers::default(),
    });
    let _ = run(&mut app, input);
    let mut input = console_input();
    input.events.push(eframe::egui::Event::PointerButton {
        pos: at,
        button: eframe::egui::PointerButton::Secondary,
        pressed: false,
        modifiers: eframe::egui::Modifiers::default(),
    });
    let _ = run(&mut app, input);
    let _ = run(&mut app, console_input());
    let tree = run(&mut app, console_input())
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = center(&tree, "Remove");
    let mut input = console_input();
    input.events.push(eframe::egui::Event::PointerMoved(at));
    input.events.push(eframe::egui::Event::PointerButton {
        pos: at,
        button: eframe::egui::PointerButton::Primary,
        pressed: true,
        modifiers: eframe::egui::Modifiers::default(),
    });
    let _ = run(&mut app, input);
    let mut input = console_input();
    input.events.push(eframe::egui::Event::PointerButton {
        pos: at,
        button: eframe::egui::PointerButton::Primary,
        pressed: false,
        modifiers: eframe::egui::Modifiers::default(),
    });
    let _ = run(&mut app, input);
    assert_eq!(app.engine.plugin_views(0).len(), 1, "one click removed it");
    assert!(app.confirm_armed(ConfirmAction::RemoveEffect(0, 0)));

    let _ = run(&mut app, console_input());
    let tree = run(&mut app, console_input())
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let at = center(&tree, "Remove: click again");
    let mut input = console_input();
    input.events.push(eframe::egui::Event::PointerMoved(at));
    input.events.push(eframe::egui::Event::PointerButton {
        pos: at,
        button: eframe::egui::PointerButton::Primary,
        pressed: true,
        modifiers: eframe::egui::Modifiers::default(),
    });
    let _ = run(&mut app, input);
    let mut input = console_input();
    input.events.push(eframe::egui::Event::PointerButton {
        pos: at,
        button: eframe::egui::PointerButton::Primary,
        pressed: false,
        modifiers: eframe::egui::Modifiers::default(),
    });
    let _ = run(&mut app, input);
    assert!(app.engine.plugin_views(0).is_empty());
}

#[test]
fn the_empty_nam_row_has_no_menu() {
    let mut app = blank_app();
    assert!(app.paths[0].as_ref().unwrap().nam.is_empty());
    let ctx = eframe::egui::Context::default();
    configure_style(&ctx);
    ctx.enable_accesskit();
    let tree = row_menu_tree(&mut app, &ctx, "NAM");
    assert!(!has_label(&tree, "Remove"));
    assert!(!has_label(&tree, "Bypass"));
    let tree = row_menu_tree(&mut app, &ctx, "Gate");
    assert!(has_label(&tree, "Remove"));
}

#[test]
fn removing_a_stage_drops_the_stage_count() {
    let mut app = blank_app();
    app.set_stage_on(0, ChainStage::Gate, true);
    assert_eq!(app.path_infos()[0].stages, 1);
    app.set_path_presence(0, ChainStage::Gate, false);
    assert_eq!(app.path_infos()[0].stages, 0);
}

#[test]
fn removing_a_stage_is_separate_from_hide_disabled() {
    let mut app = blank_app();
    app.set_path_presence(0, ChainStage::Gate, false);
    app.toggle_hide_disabled();
    let tree = accesskit_frame(|ui| app.console_page(ui));
    assert!(!has_label(&tree, "Gate"));
    app.toggle_hide_disabled();
    let tree = accesskit_frame(|ui| app.console_page(ui));
    assert!(!has_label(&tree, "Gate"), "showing all keeps it hidden");

    app.set_path_presence(0, ChainStage::Gate, true);
    let tree = accesskit_frame(|ui| app.console_page(ui));
    assert!(has_label(&tree, "Gate"));
    app.toggle_hide_disabled();
    let tree = accesskit_frame(|ui| app.console_page(ui));
    assert!(!has_label(&tree, "Gate"), "an off stage still hides");
    assert!(app.paths[0].as_ref().unwrap().shown.gate);
}

#[test]
fn a_removed_compressor_closes_its_sheet() {
    let mut app = blank_app();
    app.open_sheet(Sheet::Compressor { path: 0 });
    app.set_path_presence(0, ChainStage::Comp, false);
    assert_eq!(app.chrome.sheet, None);
}

#[test]
fn stepping_skips_a_removed_stage() {
    let mut app = blank_app();
    app.open_sheet(Sheet::Double { path: 0 });
    app.set_path_presence(0, ChainStage::Pitch, false);
    assert_eq!(
        app.sheet_neighbour(true),
        Some(Sheet::Compressor { path: 0 })
    );
}

#[test]
fn the_path_menu_opens_the_path_sheet() {
    let mut app = blank_app();
    let ctx = eframe::egui::Context::default();
    configure_style(&ctx);
    ctx.enable_accesskit();
    let tree = path_menu_tree(&mut app, &ctx, test_input(None));
    let mut input = test_input(None);
    click(&mut input, center(&tree, "Open path sheet"));
    let _ = path_menu_tree(&mut app, &ctx, input);
    assert_eq!(app.chrome.sheet, Some(Sheet::Path { path: 0 }));
}

#[test]
fn narrow_source_buttons_share_the_row_and_shorten_labels() {
    use super::input::source_switch_widths;
    use crate::ui::widgets::{lit_button, lit_button_width};

    let ctx = eframe::egui::Context::default();
    configure_style(&ctx);
    ctx.enable_accesskit();
    let mut app = blank_app();
    let frame = run_frame(&ctx, test_input(None), |ui| {
        ui.allocate_ui(eframe::egui::vec2(90.0, 40.0), |ui| {
            app.input_source_switch(ui, false);
        });
    });
    let tree = frame
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    let device = node_named(&tree, "Device").bounds().expect("device button");
    let file = node_named(&tree, "File").bounds().expect("file button");
    assert!(device.x0 >= -0.5 && file.x1 <= 90.5, "{device:?} {file:?}");
    assert!(device.x1 <= file.x0 + 0.5, "{device:?} {file:?}");
    assert!(
        ((device.x1 - device.x0) - (file.x1 - file.x0)).abs() < 0.5,
        "the buttons share the row: {device:?} {file:?}"
    );

    for locale in ["en", "de", "es"] {
        let labels = [
            t!("console.input.device", locale = locale).into_owned(),
            t!("common.file", locale = locale).into_owned(),
        ];
        let mut rects = Vec::new();
        let frame = run_frame(&ctx, test_input(None), |ui| {
            let natural = [
                lit_button_width(ui, &labels[0]),
                lit_button_width(ui, &labels[1]),
            ];
            let widths = source_switch_widths(90.0, natural, false, 4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (label, width) in labels.iter().zip(widths) {
                    let size = eframe::egui::vec2(width, 32.0);
                    rects.push(lit_button(ui, false, label, size).rect);
                }
            });
        });
        assert!(rects[1].right() <= 90.5, "{locale}: {rects:?}");
        let texts: Vec<_> = frame
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                eframe::egui::Shape::Text(text) => Some(text.visual_bounding_rect()),
                _ => None,
            })
            .collect();
        assert_eq!(texts.len(), 2, "{locale}");
        for (text, rect) in texts.iter().zip(&rects) {
            assert!(
                text.left() >= rect.left() - 0.5 && text.right() <= rect.right() + 0.5,
                "{locale}: {text:?} outside {rect:?}"
            );
        }
    }
}

#[test]
fn output_badges_fit_the_narrow_output_strip() {
    use super::output::badge_chip;
    use crate::app::output_devices::OutputBadge;

    let ctx = eframe::egui::Context::default();
    configure_style(&ctx);
    ctx.enable_accesskit();
    for (badge, label) in [
        (OutputBadge::Missing, "Missing · retrying"),
        (OutputBadge::Starting, "Starting"),
        (OutputBadge::Virtual, "Virtual"),
        (OutputBadge::InGraph, "In graph"),
        (OutputBadge::Error, "Error"),
    ] {
        let frame = run_frame(&ctx, test_input(None), |ui| {
            ui.allocate_ui(eframe::egui::vec2(80.0, 24.0), |ui| {
                badge_chip(ui, badge);
            });
        });
        let tree = frame
            .platform_output
            .accesskit_update
            .expect("accesskit tree");
        let bounds = tree
            .nodes
            .iter()
            .find(|(_, node)| {
                node.role() == eframe::egui::Role::Label && node.value() == Some(label)
            })
            .map(|(_, node)| node.bounds().expect("badge bounds"))
            .unwrap_or_else(|| panic!("no badge named {label}"));
        assert!(
            bounds.x0 >= -0.5 && bounds.x1 <= 80.5,
            "{label}: {bounds:?}"
        );
        let shown = frame
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                eframe::egui::Shape::Text(text) => Some(text),
                _ => None,
            })
            .expect("badge text");
        let ink = shown.visual_bounding_rect();
        assert!(
            ink.left() >= bounds.x0 as f32 - 0.5 && ink.right() <= bounds.x1 as f32 + 0.5,
            "{label}: {ink:?} outside {bounds:?}"
        );
        if badge == OutputBadge::Missing {
            assert!(
                shown.galley.text().ends_with('…'),
                "{label} was not shortened"
            );
        }
    }
}

#[test]
fn a_dismissed_path_menu_drops_its_rename_draft() {
    use crate::ui::theme::configure_style;
    let mut app = blank_app();
    let ctx = eframe::egui::Context::default();
    configure_style(&ctx);
    ctx.enable_accesskit();
    let tree = path_menu_tree(&mut app, &ctx, test_input(None));
    let bounds = node_named(&tree, "Rename").bounds().expect("rename field");
    let at = eframe::egui::pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    );
    let mut input = test_input(None);
    click(&mut input, at);
    let _ = path_menu_tree(&mut app, &ctx, input);
    let _ = path_menu_tree(&mut app, &ctx, {
        let mut input = test_input(None);
        input.events.push(eframe::egui::Event::Text("X".to_owned()));
        input
    });
    let tree = path_menu_tree(&mut app, &ctx, test_input(None));
    assert_eq!(
        node_named(&tree, "Rename").value(),
        Some("MainX"),
        "the field took the typed text"
    );

    let _ = run_frame(&ctx, test_input(None), |_| {});
    let tree = path_menu_tree(&mut app, &ctx, test_input(None));
    assert_eq!(
        node_named(&tree, "Rename").value(),
        Some("Main"),
        "a reopened menu showed the old draft"
    );

    let tree = run_frame(&ctx, test_input(None), |ui| app.path_menu(ui, 0, "Lead"))
        .platform_output
        .accesskit_update
        .expect("accesskit tree");
    assert_eq!(
        node_named(&tree, "Rename").value(),
        Some("Lead"),
        "an external rename left the old draft"
    );
}

#[test]
fn the_board_names_the_master_mute_with_its_hover_text() {
    let mut app = blank_app();
    app.chrome.board = true;
    let tree = accesskit_frame(|ui| app.console_page(ui));
    let mute = node_named(&tree, "Mute Master");
    assert_eq!(mute.role(), eframe::egui::Role::Button);
}

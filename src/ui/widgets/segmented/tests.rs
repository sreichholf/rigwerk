use super::{hint, segmented, segmented_hinted};
use crate::ui::widgets::{accesskit_frame, node_named, run_frame, test_input};
use eframe::egui::{self, accesskit::Toggled};

/// Clicks the segment AccessKit names `name` and runs `show` with that click.
fn click_segment(
    ctx: &egui::Context,
    tree: &egui::accesskit::TreeUpdate,
    name: &str,
    mut show: impl FnMut(&mut egui::Ui),
) {
    let bounds = node_named(tree, name).bounds().expect("bounds");
    let at = egui::pos2(
        ((bounds.x0 + bounds.x1) / 2.0) as f32,
        ((bounds.y0 + bounds.y1) / 2.0) as f32,
    );
    let mut click = test_input(None);
    click.events.push(egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        click.events.push(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        });
    }
    let _ = run_frame(ctx, click, |ui| show(ui));
}

#[test]
fn each_choice_is_a_named_radio_and_a_click_selects_it() {
    let mut selected = 0usize;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let output = run_frame(&ctx, test_input(None), |ui| {
        segmented(ui, &mut selected, &["Editor", "Controls"]);
    });
    let tree = output.platform_output.accesskit_update.expect("tree");
    let editor = node_named(&tree, "Editor");
    assert_eq!(editor.role(), egui::Role::RadioButton);
    assert_eq!(editor.toggled(), Some(Toggled::True));
    assert_eq!(
        node_named(&tree, "Controls").toggled(),
        Some(Toggled::False)
    );

    let mut changed = false;
    click_segment(&ctx, &tree, "Controls", |ui| {
        changed = segmented(ui, &mut selected, &["Editor", "Controls"]).changed();
    });
    assert!(changed);
    assert_eq!(selected, 1);
}

#[test]
fn five_options_keep_the_last_segment_clickable() {
    const LABELS: [&str; 5] = ["Log", "Performance", "Latency", "Scan", "Status"];
    let mut selected = 0usize;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let output = run_frame(&ctx, test_input(None), |ui| {
        segmented(ui, &mut selected, &LABELS);
    });
    let tree = output.platform_output.accesskit_update.expect("tree");
    let status = node_named(&tree, "Status");
    assert_eq!(status.role(), egui::Role::RadioButton);
    assert_eq!(status.toggled(), Some(Toggled::False));

    let mut changed = false;
    click_segment(&ctx, &tree, "Status", |ui| {
        changed = segmented(ui, &mut selected, &LABELS).changed();
    });
    assert!(changed);
    assert_eq!(selected, 4);
    let after = accesskit_frame(|ui| {
        segmented(ui, &mut selected, &LABELS);
    });
    assert_eq!(node_named(&after, "Status").toggled(), Some(Toggled::True));
}

#[test]
fn a_clicked_option_without_a_hint_selects_its_own_index() {
    const LABELS: [&str; 3] = ["Source", "Loopback", "Silent"];
    // Fewer hints than options: the last two are explained by their labels.
    const HINTS: [&str; 1] = ["What the input device hears"];
    let mut selected = 0usize;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let output = run_frame(&ctx, test_input(None), |ui| {
        segmented_hinted(ui, &mut selected, &LABELS, &HINTS);
    });
    let tree = output.platform_output.accesskit_update.expect("tree");

    let mut changed = false;
    click_segment(&ctx, &tree, "Silent", |ui| {
        changed = segmented_hinted(ui, &mut selected, &LABELS, &HINTS).changed();
    });
    assert!(changed);
    assert_eq!(selected, 2);
}

#[test]
fn a_hint_is_a_tooltip_only_when_it_adds_something() {
    assert_eq!(
        hint(&["Play what the device hears"], 0, "Source"),
        Some("Play what the device hears")
    );
    assert_eq!(hint(&["Play what the device hears"], 1, "Loopback"), None);
    assert_eq!(hint(&[], 0, "Source"), None);
    assert_eq!(hint(&["Source"], 0, "Source"), None);
    assert_eq!(hint(&[""], 0, "Source"), None);
    assert_eq!(hint(&[" "], 0, "Source"), None);
    assert_eq!(hint(&["one", "two", "three"], 2, "Silent"), Some("three"));
}

fn draw_segments(
    ctx: &egui::Context,
    time: f64,
    events: Vec<egui::Event>,
    hints: Option<&[&str]>,
    rect: &mut Option<egui::Rect>,
    tooltip: &mut bool,
) {
    const LABELS: [&str; 2] = ["Source", "Loopback"];
    let mut selected = 0usize;
    let mut input = test_input(None);
    input.time = Some(time);
    input.events = events;
    run_frame(ctx, input, |ui| {
        let response = match hints {
            Some(hints) => segmented_hinted(ui, &mut selected, &LABELS, hints),
            None => segmented(ui, &mut selected, &LABELS),
        };
        *rect = Some(response.rect);
        *tooltip |= response.is_tooltip_open();
    });
}

fn hovered_tooltip(hints: Option<&[&str]>) -> bool {
    let ctx = egui::Context::default();
    crate::ui::theme::configure_style(&ctx);
    let mut rect = None;
    let mut tooltip = false;
    draw_segments(&ctx, 0.0, Vec::new(), hints, &mut rect, &mut tooltip);
    let bounds = rect.expect("segment layout");
    let at = egui::pos2(bounds.left() + 6.0, bounds.center().y);
    draw_segments(
        &ctx,
        0.1,
        vec![egui::Event::PointerMoved(at)],
        hints,
        &mut rect,
        &mut tooltip,
    );
    draw_segments(&ctx, 1.0, Vec::new(), hints, &mut rect, &mut tooltip);
    draw_segments(&ctx, 1.5, Vec::new(), hints, &mut rect, &mut tooltip);
    tooltip
}

#[test]
fn a_segment_tooltip_appears_only_when_it_adds_information() {
    assert!(
        !hovered_tooltip(None),
        "a plain segment showed its own label as a tooltip"
    );
    assert!(
        !hovered_tooltip(Some(&["Source"])),
        "a hint equal to the label still opened a tooltip"
    );
    assert!(
        !hovered_tooltip(Some(&[" "])),
        "a blank hint still opened a tooltip"
    );
    assert!(
        hovered_tooltip(Some(&["Play what the device hears"])),
        "a hint with real explanation text opened no tooltip"
    );
}

#[test]
fn arrow_keys_move_the_focused_choice() {
    let ctx = egui::Context::default();
    let mut selected = 0usize;
    let show = |ui: &mut egui::Ui, selected: &mut usize| {
        segmented(ui, selected, &["Before effects", "After effects"])
    };
    let _ = run_frame(&ctx, test_input(None), |ui| {
        show(ui, &mut selected).request_focus();
    });
    let _ = run_frame(&ctx, test_input(None), |ui| {
        show(ui, &mut selected);
    });
    let _ = run_frame(&ctx, test_input(Some(egui::Key::ArrowRight)), |ui| {
        assert!(show(ui, &mut selected).changed());
    });
    assert_eq!(selected, 1);
}

#[test]
fn a_click_moves_the_focus_with_the_choice() {
    const LABELS: [&str; 4] = ["Auto", "Minimum", "Fixed", "Off"];
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut selected = 0usize;
    let show = |ui: &mut egui::Ui, selected: &mut usize| segmented(ui, selected, &LABELS);
    let output = run_frame(&ctx, test_input(None), |ui| {
        show(ui, &mut selected).request_focus();
    });
    let tree = output.platform_output.accesskit_update.expect("tree");
    let _ = run_frame(&ctx, test_input(None), |ui| {
        show(ui, &mut selected);
    });

    let mut clicked = false;
    click_segment(&ctx, &tree, "Fixed", |ui| {
        clicked = show(ui, &mut selected).changed();
    });
    assert!(clicked);
    assert_eq!(selected, 2);

    let mut moved = false;
    let _ = run_frame(&ctx, test_input(Some(egui::Key::ArrowRight)), |ui| {
        moved = show(ui, &mut selected).changed();
    });
    assert_eq!(
        selected, 3,
        "right does not continue from the clicked segment"
    );
    assert!(moved);
}

#[test]
fn tab_lands_on_the_chosen_segment() {
    const LABELS: [&str; 4] = ["Auto", "Minimum", "Fixed", "Off"];
    let ctx = egui::Context::default();
    let mut selected = 2usize;
    let show = |ui: &mut egui::Ui, selected: &mut usize| segmented(ui, selected, &LABELS);
    let _ = run_frame(&ctx, test_input(None), |ui| {
        show(ui, &mut selected);
    });
    let _ = run_frame(&ctx, test_input(Some(egui::Key::Tab)), |ui| {
        show(ui, &mut selected);
    });
    let mut changed = false;
    let _ = run_frame(&ctx, test_input(Some(egui::Key::ArrowRight)), |ui| {
        changed = show(ui, &mut selected).changed();
    });
    assert_eq!(selected, 3, "tab does not focus the chosen segment");
    assert!(changed);
}

#[test]
fn requesting_focus_lands_on_the_chosen_segment() {
    const LABELS: [&str; 4] = ["Auto", "Minimum", "Fixed", "Off"];
    let ctx = egui::Context::default();
    let mut selected = 2usize;
    let show = |ui: &mut egui::Ui, selected: &mut usize| segmented(ui, selected, &LABELS);
    let _ = run_frame(&ctx, test_input(None), |ui| {
        show(ui, &mut selected).request_focus();
    });
    let _ = run_frame(&ctx, test_input(None), |ui| {
        show(ui, &mut selected);
    });
    let mut changed = false;
    let _ = run_frame(&ctx, test_input(Some(egui::Key::ArrowRight)), |ui| {
        changed = show(ui, &mut selected).changed();
    });
    assert_eq!(
        selected, 3,
        "request_focus does not land on the chosen segment"
    );
    assert!(changed);
}

#[test]
fn repeated_arrows_reach_every_option_and_stop_at_the_ends() {
    const LABELS: [&str; 4] = ["Auto", "Minimum", "Fixed", "Off"];
    let ctx = egui::Context::default();
    let mut selected = 0usize;
    let press = |key: Option<egui::Key>, selected: &mut usize| {
        let mut changed = false;
        let _ = run_frame(&ctx, test_input(key), |ui| {
            changed = segmented(ui, selected, &LABELS).changed();
        });
        changed
    };
    let _ = run_frame(&ctx, test_input(None), |ui| {
        segmented(ui, &mut selected, &LABELS).request_focus();
    });
    let _ = press(None, &mut selected);
    for expected in 1..LABELS.len() {
        assert!(
            press(Some(egui::Key::ArrowRight), &mut selected),
            "right does not reach {expected}"
        );
        assert_eq!(selected, expected);
    }
    assert!(
        !press(Some(egui::Key::ArrowRight), &mut selected),
        "right at the last option reports a change"
    );
    assert_eq!(selected, LABELS.len() - 1);
    for expected in (0..LABELS.len() - 1).rev() {
        assert!(
            press(Some(egui::Key::ArrowLeft), &mut selected),
            "left does not reach {expected}"
        );
        assert_eq!(selected, expected);
    }
    assert!(
        !press(Some(egui::Key::ArrowLeft), &mut selected),
        "left at the first option reports a change"
    );
    assert_eq!(selected, 0);
}

#[test]
fn labels_survive_an_accesskit_pass() {
    let mut selected = 2usize;
    let tree = accesskit_frame(|ui| {
        segmented(ui, &mut selected, &["Auto", "Minimum", "Fixed"]);
    });
    assert_eq!(node_named(&tree, "Fixed").toggled(), Some(Toggled::True));
    assert_eq!(node_named(&tree, "Auto").toggled(), Some(Toggled::False));
}

use super::{
    body_note, control_row, control_value, editor_button, state_word, FILTER_MIN_CONTROLS,
};
use crate::app::{blank_app, RigWerkApp};
use crate::ui::theme;
use crate::ui::widgets::{accesskit_frame, node_named, run_frame, test_input};
use rigwerk_audio::{PluginFormat, PluginParamView, PluginPref, PluginView};

fn parameter(display: &str, unit: &str, value: f64) -> PluginParamView {
    PluginParamView {
        id: 1,
        name: "Gain".to_owned(),
        value,
        default: 0.5,
        step_count: 0,
        unit: unit.to_owned(),
        display: display.to_owned(),
        read_only: false,
    }
}

/// A published view in one of the states the sheet draws.
fn view(loaded: bool, has_editor: bool, error: Option<&str>) -> PluginView {
    view_of(PluginFormat::Vst3, loaded, has_editor, error)
}

fn view_of(
    format: PluginFormat,
    loaded: bool,
    has_editor: bool,
    error: Option<&str>,
) -> PluginView {
    PluginView {
        format,
        has_editor,
        error: error.map(str::to_owned),
        instance: loaded.then_some(1),
        ..PluginView::default()
    }
}

#[test]
fn the_state_word_names_a_failed_or_unopened_effect_first() {
    assert_eq!(state_word(false, false, true), "Active");
    assert_eq!(state_word(true, false, true), "Bypassed");
    assert_eq!(state_word(false, true, true), "Didn't load");
    assert_eq!(state_word(true, true, true), "Didn't load");
    assert_eq!(state_word(false, false, false), "Not loaded");
    assert_eq!(state_word(false, true, false), "Didn't load");
    assert_eq!(state_word(true, false, false), "Not loaded");
}

#[test]
fn a_control_prefers_the_plugin_own_display() {
    assert_eq!(
        control_value(&parameter("440.00 Hz", "Hz", 0.25)),
        "440.00 Hz"
    );
    assert_eq!(control_value(&parameter("", "", 0.25)), "25 %");
    assert_eq!(control_value(&parameter("", "dB", 0.25)), "0.25 dB");
}

#[test]
fn a_read_only_control_says_so() {
    let mut parameter = parameter("", "dB", 0.25);
    parameter.read_only = true;
    let tree = accesskit_frame(|ui| {
        let colours = theme::palette(ui.ctx());
        control_row(ui, &parameter, colours);
    });
    let gain = node_named(&tree, "Gain");
    assert!(gain.is_disabled());
    assert_eq!(gain.description(), Some("This control is read-only"));
}

#[test]
fn a_read_only_switch_says_so() {
    let mut parameter = parameter("", "", 1.0);
    parameter.step_count = 1;
    parameter.read_only = true;
    let tree = accesskit_frame(|ui| {
        let colours = theme::palette(ui.ctx());
        control_row(ui, &parameter, colours);
    });
    let gain = node_named(&tree, "Gain");
    assert!(gain.is_disabled());
    assert_eq!(gain.description(), Some("This control is read-only"));
}

#[test]
fn the_effect_body_texts_name_what_it_shows() {
    assert!(body_note(&view(true, false, None)).contains("no controls"));
    assert!(body_note(&view(true, true, None)).contains("draws its own"));
}

fn missing(path: &str) -> PluginPref {
    PluginPref {
        path: path.to_owned(),
        name: path.to_owned(),
        ..PluginPref::default()
    }
}

fn draw_effect(ctx: &egui::Context, app: &mut RigWerkApp, index: usize) {
    let _ = run_frame(ctx, test_input(None), |ui| app.effect_sheet(ui, 0, index));
}

fn clap_pref(tag: &str) -> PluginPref {
    PluginPref {
        name: tag.to_owned(),
        path: format!("{}{tag}", rigwerk_audio::TEST_PATH),
        format: PluginFormat::Clap,
        class_id: Some(tag.to_owned()),
        ..PluginPref::default()
    }
}

#[test]
fn a_short_control_list_shows_every_row_and_hides_the_filter() {
    let _main = rigwerk_audio::claim_main_thread();
    let _loader = rigwerk_audio::set_test_loader(|_pref, _rate| {
        Ok((
            rigwerk_audio::clap::tests::fake_plugin_with_params_for_test(),
            false,
        ))
    });
    let mut app = blank_app();
    app.engine
        .add_plugin(0, clap_pref("short"))
        .expect("load the fake effect");
    let views = app.engine_plugin_views(0);
    let view = views.first().expect("one effect");
    assert!(view.loaded());
    assert!(
        view.parameters.len() < FILTER_MIN_CONTROLS,
        "the fake reports two controls"
    );
    app.plugin_param_filter = "no such control".to_owned();

    let tree = accesskit_frame(|ui| app.effect_sheet(ui, 0, 0));
    for parameter in view.parameters.iter() {
        let _ = node_named(&tree, &parameter.name);
    }
    assert!(
        tree.nodes
            .iter()
            .all(|(_, node)| node.role() != egui::accesskit::Role::TextInput),
        "the filter field is hidden below {FILTER_MIN_CONTROLS} controls"
    );
}

#[test]
fn a_short_plugin_replacement_clears_the_filter() {
    let _main = rigwerk_audio::claim_main_thread();
    let _loader = rigwerk_audio::set_test_loader(|_pref, _rate| {
        Ok((
            rigwerk_audio::clap::tests::fake_plugin_with_params_for_test(),
            false,
        ))
    });
    let ctx = egui::Context::default();
    let mut app = blank_app();
    app.engine
        .add_plugin(0, clap_pref("first"))
        .expect("load the first fake effect");
    app.engine
        .add_plugin(0, clap_pref("second"))
        .expect("load the second fake effect");
    let views = app.engine_plugin_views(0);
    assert_eq!(views.len(), 2);
    assert!(views
        .iter()
        .all(|view| { view.loaded() && view.parameters.len() < FILTER_MIN_CONTROLS }));

    app.plugin_param_filter = "gain".to_owned();
    draw_effect(&ctx, &mut app, 0);
    draw_effect(&ctx, &mut app, 0);
    assert_eq!(app.plugin_param_filter, "gain");

    draw_effect(&ctx, &mut app, 1);
    assert!(
        app.plugin_param_filter.is_empty(),
        "a different plugin kind clears the filter even with fewer than {FILTER_MIN_CONTROLS} controls"
    );
}

#[test]
fn the_control_filter_belongs_to_the_plugin_that_showed_it() {
    let ctx = egui::Context::default();
    let mut app = blank_app();
    app.engine
        .restore_plugins(0, vec![missing("A.vst3"), missing("A.vst3")]);
    app.plugin_param_filter = "gain".to_owned();

    draw_effect(&ctx, &mut app, 0);
    draw_effect(&ctx, &mut app, 0);
    assert_eq!(
        app.plugin_param_filter, "gain",
        "the same effect keeps its filter"
    );

    // The same plugin at another chain position is still the same effect.
    draw_effect(&ctx, &mut app, 1);
    assert_eq!(
        app.plugin_param_filter, "gain",
        "the chain position is not the identity"
    );

    // A different plugin at the same position starts clean.
    app.engine
        .restore_plugins(0, vec![missing("B.vst3"), missing("A.vst3")]);
    draw_effect(&ctx, &mut app, 0);
    assert!(
        app.plugin_param_filter.is_empty(),
        "a replacement clears the filter"
    );

    app.plugin_param_filter = "mix".to_owned();
    app.engine
        .restore_plugins(0, vec![missing("A.vst3"), missing("A.vst3")]);
    draw_effect(&ctx, &mut app, 0);
    assert!(
        app.plugin_param_filter.is_empty(),
        "returning to the first plugin does not bring its old filter back"
    );
}

#[test]
fn an_unopened_effect_offers_the_button_that_loads_it() {
    // Its editor is unknown until the plugin loads, so the button loads it
    // on the way instead of claiming the effect has none.
    let (label, enabled) = editor_button(&view(false, false, None));
    assert_eq!(label, "Editor");
    assert!(enabled);
    // LV2 never has an editor here, but its unopened slot still needs a way
    // to load and show its controls.
    let (label, enabled) = editor_button(&view_of(PluginFormat::Lv2, false, false, None));
    assert_eq!(label, "Controls");
    assert!(enabled);
    let (label, enabled) = editor_button(&view(true, true, None));
    assert_eq!(label, "Editor");
    assert!(enabled);
    // Once loaded, no editor means the controls button, disabled.
    let (label, enabled) = editor_button(&view(true, false, None));
    assert_eq!(label, "Controls");
    assert!(!enabled);
    // A failed load never opens an editor.
    let (label, enabled) = editor_button(&view(false, false, Some("no such file")));
    assert_eq!(label, "Controls");
    assert!(!enabled);
    // A processing failure keeps the editor label, but disables it.
    let (label, enabled) = editor_button(&view(true, true, Some("processing failed")));
    assert_eq!(label, "Editor");
    assert!(!enabled);
}

#[test]
fn the_body_tells_an_unloaded_effect_from_one_without_controls() {
    assert_eq!(
        body_note(&view(false, false, None)),
        "This effect is not loaded yet."
    );
    assert_eq!(
        body_note(&view(true, true, None)),
        "This effect draws its own controls."
    );
    assert_eq!(
        body_note(&view(true, false, None)),
        "This effect reports no controls."
    );
    assert_eq!(
        body_note(&view(false, false, Some("no such file"))),
        "This effect did not load."
    );
    assert_eq!(
        body_note(&view(true, false, Some("processing failed"))),
        "This effect did not load."
    );
}

#[test]
fn the_sheet_remove_needs_a_second_click_with_the_press_and_release_apart() {
    use eframe::App as _;
    use egui::{Event, Modifiers, PointerButton};

    let mut app = blank_app();
    let _ = app.engine.add_plugin(0, missing("Limiter.vst3"));
    app.open_sheet(crate::app::screen::Sheet::Effect { path: 0, index: 0 });
    let ctx = egui::Context::default();
    theme::configure_style(&ctx);
    ctx.enable_accesskit();
    let run = |app: &mut RigWerkApp, events: Vec<Event>| {
        let mut input = test_input(None);
        input.events = events;
        let mut frame = eframe::Frame::_new_kittest();
        run_frame(&ctx, input, |ui| app.ui(ui, &mut frame))
            .platform_output
            .accesskit_update
            .expect("accesskit tree")
    };
    let click = |app: &mut RigWerkApp, name: &str| {
        let _ = run(app, Vec::new());
        let tree = run(app, Vec::new());
        let bounds = node_named(&tree, name).bounds().expect("button bounds");
        let at = egui::pos2(
            ((bounds.x0 + bounds.x1) / 2.0) as f32,
            ((bounds.y0 + bounds.y1) / 2.0) as f32,
        );
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::default(),
        };
        let _ = run(app, vec![Event::PointerMoved(at), button(true)]);
        let _ = run(app, vec![button(false)]);
    };
    click(&mut app, "Remove");
    assert_eq!(app.engine.plugin_views(0).len(), 1, "one click removed it");
    click(&mut app, "Remove: click again");
    assert!(app.engine.plugin_views(0).is_empty());
}

use super::{format_ms, Chrome, ConfirmAction, Sheet};
use crate::app::settings::rate_label;

#[test]
fn every_confirm_action_arms_and_takes() {
    let mut app = crate::app::blank_app();
    for action in [
        ConfirmAction::RemovePath(1),
        ConfirmAction::LoadSession(2),
        ConfirmAction::DeleteSession(3),
        ConfirmAction::AddNamBlock(4),
        ConfirmAction::RemoveExtraOutput(5),
        ConfirmAction::RemoveNamBlock(6, 7),
        ConfirmAction::RemoveEffect(8, 9),
    ] {
        assert!(!app.confirm_armed(action));
        app.arm_confirm(action);
        assert!(app.confirm_armed(action));
        assert!(app.take_confirm(action));
        assert!(!app.confirm_armed(action));
        assert!(!app.take_confirm(action), "a second take finds nothing");
    }
}

#[test]
fn arming_one_action_replaces_another() {
    let mut app = crate::app::blank_app();
    app.arm_confirm(ConfirmAction::RemovePath(0));
    app.arm_confirm(ConfirmAction::DeleteSession(1));
    assert!(!app.confirm_armed(ConfirmAction::RemovePath(0)));
    assert!(app.confirm_armed(ConfirmAction::DeleteSession(1)));
    assert!(!app.take_confirm(ConfirmAction::RemovePath(0)));
    assert!(app.take_confirm(ConfirmAction::DeleteSession(1)));
    assert!(app.chrome.confirm.is_none(), "the take cleared it");
}

#[test]
fn cancelling_reports_only_an_armed_confirm() {
    let mut app = crate::app::blank_app();
    assert!(!app.cancel_confirm());
    app.arm_confirm(ConfirmAction::LoadSession(0));
    assert!(app.cancel_confirm());
    assert!(!app.cancel_confirm());
}

#[test]
fn times_and_rates_follow_the_scale() {
    assert_eq!(format_ms(7.6), "7.6 ms");
    assert_eq!(format_ms(1.0), "1.0 ms");
    assert_eq!(format_ms(13.4), "13 ms");
    assert_eq!(rate_label(48_000), "48 kHz");
    assert_eq!(rate_label(44_100), "44.1 kHz");
}

#[test]
fn the_console_board_opens_from_the_stored_choice_or_the_page_key() {
    assert!(!Chrome::at_launch_for_page(0.0, false, "console").board);
    assert!(Chrome::at_launch_for_page(0.0, true, "console").board);
    assert!(Chrome::at_launch_for_page(0.0, false, "board").board);
    assert!(
        Chrome::at_launch_for_page(0.0, false, " Board ").board,
        "the key is trimmed and lowercased"
    );
    assert!(
        !Chrome::at_launch_for_page(0.0, false, "tuner").board,
        "another page key does not force the board"
    );
    assert!(!Chrome::at_launch_for_page(0.0, false, "setup").board);
}

#[test]
fn collapsed_paths_cover_the_paths_that_exist_and_leave_no_stale_slot() {
    let mut app = crate::app::blank_app();
    let second = app.add_path().expect("a free slot");
    assert!(!app.path_collapsed(0));
    app.set_path_collapsed(0, true);
    app.set_path_collapsed(second, true);
    assert!(app.path_collapsed(0) && app.path_collapsed(second));
    app.set_path_collapsed(0, false);
    assert!(!app.path_collapsed(0));
    assert!(app.path_collapsed(second));
    app.collapse_all_paths();
    assert!(app.path_collapsed(0) && app.path_collapsed(second));
    app.expand_all_paths();
    assert!(!app.path_collapsed(0) && !app.path_collapsed(second));

    app.collapse_all_paths();
    app.remove_path(second);
    app.collapse_all_paths();
    assert!(
        !app.chrome.collapsed.contains(&second),
        "a removed path leaves no entry"
    );
}

fn with_effects(names: &[&str]) -> crate::app::RigWerkApp {
    let app = crate::app::blank_app();
    app.engine.restore_plugins(
        0,
        names
            .iter()
            .map(|name| rigwerk_audio::PluginPref {
                name: (*name).to_owned(),
                path: format!("{name}.vst3"),
                ..Default::default()
            })
            .collect(),
    );
    app
}

#[test]
fn a_stage_sheet_selects_its_path_and_marks_its_stage() {
    use crate::app::chain::ChainSelection;
    let mut app = with_effects(&["A"]);
    let second = app.add_path().expect("a free slot");
    app.select_path(0);
    app.open_issues();
    app.open_sheet(Sheet::Eq {
        path: second,
        post: true,
    });
    assert_eq!(app.selected_path, second);
    assert_eq!(app.chain_selected, ChainSelection::PostEq);
    assert_eq!(app.chrome.drawer, None, "a sheet closes the drawer");
    app.open_sheet(Sheet::Effect { path: 0, index: 0 });
    assert_eq!(app.selected_path, 0);
    assert_eq!(app.chain_selected, ChainSelection::Plugin(0));
    let before = app.chrome.sheet;
    app.open_sheet(Sheet::Gate { path: 3 });
    assert_eq!(app.chrome.sheet, before, "no path in slot 3");
}

#[test]
fn previous_and_next_walk_the_chain_in_signal_order() {
    use rigwerk_audio::StagePlacement;
    let mut app = with_effects(&["A", "B"]);
    app.path_mut().mix.gate.slot = StagePlacement::BeforeEffects;
    app.open_sheet(Sheet::Double { path: 0 });
    assert_eq!(app.sheet_neighbour(false), None, "the double is first");
    let mut seen = vec![app.chrome.sheet.unwrap()];
    while app.step_sheet(true) {
        seen.push(app.chrome.sheet.unwrap());
    }
    assert_eq!(
        seen,
        [
            Sheet::Double { path: 0 },
            Sheet::Pitch { path: 0 },
            Sheet::Compressor { path: 0 },
            Sheet::Eq {
                path: 0,
                post: false
            },
            Sheet::Gate { path: 0 },
            Sheet::Nam { path: 0, index: 0 },
            Sheet::Effect { path: 0, index: 0 },
            Sheet::Effect { path: 0, index: 1 },
            Sheet::Cab { path: 0 },
            Sheet::Eq {
                path: 0,
                post: true
            },
        ]
    );
    app.path_mut().mix.gate.slot = StagePlacement::Output;
    assert!(app.step_sheet(false));
    assert_eq!(app.chrome.sheet, Some(Sheet::Gate { path: 0 }));
    app.open_sheet(Sheet::Path { path: 0 });
    assert_eq!(app.sheet_neighbour(true), None, "only stages step");
}

#[test]
fn a_return_has_no_double_or_pitch_stage() {
    use crate::app::chain::ChainSelection;
    use rigwerk_audio::PathFeed;
    let mut app = with_effects(&[]);
    app.open_sheet(Sheet::Pitch { path: 0 });
    assert_eq!(app.chain_selected, ChainSelection::Pitch);
    assert!(app.step_sheet(true));
    assert_eq!(app.chrome.sheet, Some(Sheet::Compressor { path: 0 }));
    assert_eq!(app.sheet_neighbour(false), Some(Sheet::Pitch { path: 0 }));
    app.path_mut().mix.feed = PathFeed::Sends;
    assert_eq!(
        app.sheet_neighbour(false),
        None,
        "a return starts at the compressor"
    );
    app.open_sheet(Sheet::Pitch { path: 0 });
    app.tidy_sheet();
    assert_eq!(app.chrome.sheet, None, "a return's pitch sheet closes");
    app.open_sheet(Sheet::Double { path: 0 });
    app.tidy_sheet();
    assert_eq!(app.chrome.sheet, None, "a return's double sheet closes");
}

#[test]
fn a_sheet_closes_when_what_it_edits_is_gone() {
    let mut app = with_effects(&["A"]);
    let second = app.add_path().expect("a free slot");
    app.open_sheet(Sheet::Path { path: second });
    app.remove_path(second);
    app.tidy_sheet();
    assert_eq!(app.chrome.sheet, None);
    app.open_sheet(Sheet::Effect { path: 0, index: 0 });
    app.tidy_sheet();
    assert!(app.chrome.sheet.is_some());
    app.remove_plugin(0);
    app.tidy_sheet();
    assert_eq!(app.chrome.sheet, None);
    app.chrome.sheet = Some(Sheet::Output { output: 1 });
    app.tidy_sheet();
    assert_eq!(app.chrome.sheet, None, "no extra output");
    app.chrome.sheet = Some(Sheet::Output { output: 0 });
    app.tidy_sheet();
    assert!(app.chrome.sheet.is_some(), "the clock output stays");
}

#[test]
fn a_hidden_stage_sheet_closes() {
    use crate::app::chain::ChainStage;
    let mut app = crate::app::blank_app();
    app.open_sheet(Sheet::Gate { path: 0 });
    app.path_mut().shown.gate = false;
    app.tidy_sheet();
    assert_eq!(app.chrome.sheet, None, "a hidden stage has no sheet");
    app.set_path_presence(0, ChainStage::Gate, true);
    app.open_sheet(Sheet::Gate { path: 0 });
    app.tidy_sheet();
    assert!(app.chrome.sheet.is_some(), "showing it opens again");
}

#[test]
fn the_sheet_grows_into_the_console_and_stops_at_its_edges() {
    let mut app = crate::app::blank_app();
    assert_eq!(app.sheet_draw_height(1000.0), 400.0, "40 % until a drag");
    app.chrome.sheet_height = 720.0;
    assert_eq!(app.sheet_draw_height(1000.0), 720.0);
    app.chrome.sheet_height = 2000.0;
    assert_eq!(
        app.sheet_draw_height(1000.0),
        1000.0,
        "the console area is the tallest"
    );
    app.chrome.sheet_height = 10.0;
    assert_eq!(app.sheet_draw_height(1000.0), 300.0);
    app.chrome.sheet_height = 10.0;
    assert_eq!(app.sheet_draw_height(200.0), 200.0, "a short window wins");
}

#[test]
fn sheet_keys_name_every_sheet() {
    assert_eq!(
        Sheet::from_key("eq", 2),
        Some(Sheet::Eq {
            path: 2,
            post: false
        })
    );
    assert_eq!(Sheet::from_key("Gate", 1), Some(Sheet::Gate { path: 1 }));
    assert_eq!(
        Sheet::from_key("comp", 1),
        Some(Sheet::Compressor { path: 1 })
    );
    assert_eq!(Sheet::from_key("pitch", 1), Some(Sheet::Pitch { path: 1 }));
    assert_eq!(
        Sheet::from_key("double", 1),
        Some(Sheet::Double { path: 1 })
    );
    assert_eq!(
        Sheet::from_key("amp", 0),
        Some(Sheet::Nam { path: 0, index: 0 })
    );
    assert_eq!(
        Sheet::from_key("nam", 0),
        Some(Sheet::Nam { path: 0, index: 0 })
    );
    assert_eq!(Sheet::from_key("cab", 0), Some(Sheet::Cab { path: 0 }));
    assert_eq!(
        Sheet::from_key("effect", 0),
        Some(Sheet::Effect { path: 0, index: 0 })
    );
    assert_eq!(Sheet::from_key("path", 0), Some(Sheet::Path { path: 0 }));
    assert_eq!(
        Sheet::from_key("output", 0),
        Some(Sheet::Output { output: 0 })
    );
    assert_eq!(Sheet::from_key(" scope ", 0), Some(Sheet::Scope));
    assert_eq!(Sheet::from_key("diagnostics", 0), Some(Sheet::Diagnostics));
    assert_eq!(Sheet::from_key("mixer", 0), None);
}

/// The status bar's *Log* button and the issues' action both call
/// `open_diagnostics`, so About cannot stay up behind the sheet.  Escape then
/// has one `Middle` window to close, and it is the sheet the user can see.
#[test]
fn the_log_action_leaves_one_middle_window_that_escape_closes() {
    let mut app = crate::app::blank_app();
    app.show_about = true;
    app.open_diagnostics();
    assert!(!app.show_about, "Log closes About");
    assert_eq!(app.chrome.sheet, Some(Sheet::Diagnostics));
    assert!(app.close_innermost());
    assert_eq!(
        app.chrome.sheet, None,
        "Escape closes the sheet that was up, not About"
    );
    assert!(!app.show_about);
    assert!(!app.close_innermost());
}

#[test]
fn opening_the_issues_drawer_closes_the_sheet_and_about() {
    let mut app = crate::app::blank_app();
    app.show_about = true;
    app.chrome.sheet = Some(Sheet::Scope);
    app.open_issues();
    assert!(app.chrome.drawer.is_some());
    assert_eq!(app.chrome.sheet, None, "only one overlay is up");
    assert!(!app.show_about, "only one overlay is up");
    assert!(app.close_innermost());
    assert!(app.chrome.drawer.is_none());
    assert!(!app.close_innermost());
}

#[test]
fn escape_closes_a_lone_about() {
    let mut app = crate::app::blank_app();
    app.show_about = true;
    assert!(app.close_innermost());
    assert!(!app.show_about);
    assert!(!app.close_innermost());
}

#[test]
fn opening_a_sheet_and_opening_about_close_each_other() {
    let mut app = crate::app::blank_app();
    app.show_about = true;
    app.open_diagnostics();
    assert!(!app.show_about, "only one Middle window is up");
    assert_eq!(app.chrome.sheet, Some(Sheet::Diagnostics));

    app.open_about();
    assert_eq!(app.chrome.sheet, None, "About closes the sheet");
    assert!(app.show_about);

    app.open_issues();
    assert_eq!(app.chrome.drawer, Some(crate::app::screen::Drawer::Issues));
    app.open_about();
    assert_eq!(app.chrome.drawer, None, "About closes the drawer");
    assert!(app.show_about);
}

#[test]
fn the_effect_browser_closes_the_sheet_and_about() {
    let mut app = crate::app::blank_app();
    app.show_about = true;
    app.chrome.sheet = Some(Sheet::Scope);
    app.open_effect_browser(0, 0);
    assert_eq!(app.chrome.drawer, Some(crate::app::screen::Drawer::Browser));
    assert_eq!(app.chrome.sheet, None);
    assert!(!app.show_about);
}

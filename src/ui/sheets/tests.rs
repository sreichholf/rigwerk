use eframe::egui;

use crate::app::blank_app;
use crate::app::screen::{format_ms, Sheet};
use crate::ui::sheets::sheet_top_stroke;
use crate::ui::widgets::{accesskit_frame, node_named, run_frame, test_input};

#[test]
fn sheet_top_stroke_takes_the_path_colour() {
    let line = egui::Color32::from_gray(90);
    let colour = egui::Color32::from_rgb(0x7f, 0xb2, 0xd6);
    assert_eq!(
        sheet_top_stroke(Some(colour), line),
        egui::Stroke::new(2.0, colour)
    );
    assert_eq!(sheet_top_stroke(None, line), egui::Stroke::new(1.0, line));
}

#[test]
fn the_scope_estimated_stat_is_the_heard_estimate() {
    let mut app = blank_app();
    app.sample_rate = 48_000;
    app.engine.screenshot_path_latency(0, 480);
    let heard = format_ms(app.heard_estimate().total_ms);
    let bridge = format_ms(app.latency_ms());
    assert_ne!(
        heard, bridge,
        "the chain latency is not in the bridge-only estimate"
    );
    let ctx = egui::Context::default();
    crate::ui::theme::configure_style(&ctx);
    let output = run_frame(&ctx, test_input(None), |ui| app.scope_sheet(ui));
    let texts: Vec<String> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|text| text == "Estimated"));
    assert!(texts.contains(&heard));
    assert!(!texts.contains(&bridge));
}

#[test]
fn a_stage_sheet_header_names_its_stage_and_its_controls() {
    let mut app = blank_app();
    app.open_sheet(Sheet::Eq {
        path: 0,
        post: false,
    });
    let tree = accesskit_frame(|ui| app.sheet_header(ui));
    for name in [
        "Pre EQ",
        "On",
        "Bypass",
        "Previous stage",
        "Next stage",
        "Close",
    ] {
        let _ = node_named(&tree, name);
    }
}

#[test]
fn the_sheet_ends_explain_why_step_is_disabled() {
    let mut app = blank_app();
    app.open_sheet(Sheet::Double { path: 0 });
    let tree = accesskit_frame(|ui| app.sheet_header(ui));
    let previous = node_named(&tree, "Previous stage");
    assert!(previous.is_disabled());
    assert_eq!(
        previous.description(),
        Some("This is the first stage in the chain")
    );

    app.open_sheet(Sheet::Eq {
        path: 0,
        post: true,
    });
    let tree = accesskit_frame(|ui| app.sheet_header(ui));
    let next = node_named(&tree, "Next stage");
    assert!(next.is_disabled());
    assert_eq!(
        next.description(),
        Some("This is the last stage in the chain")
    );
}

#[test]
fn sheet_titles_name_the_item() {
    let mut app = blank_app();
    app.open_sheet(Sheet::Eq {
        path: 0,
        post: false,
    });
    assert_eq!(app.sheet_title(app.chrome.sheet.unwrap()), "Pre EQ");
    assert!(app.step_sheet(true));
    assert_eq!(app.sheet_title(app.chrome.sheet.unwrap()), "NAM");
    assert!(app.step_sheet(true));
    assert_eq!(app.sheet_title(app.chrome.sheet.unwrap()), "Cab");
    assert!(app.step_sheet(true));
    assert_eq!(app.sheet_title(app.chrome.sheet.unwrap()), "Gate");
    assert_eq!(app.sheet_title(Sheet::Cab { path: 0 }), "Cab");
    assert_eq!(app.sheet_title(Sheet::Compressor { path: 0 }), "Comp");
    assert_eq!(app.sheet_title(Sheet::Scope), "Scope");
    assert_eq!(app.sheet_title(Sheet::Path { path: 0 }), "Path");
    assert_eq!(
        app.sheet_title(Sheet::Effect { path: 0, index: 0 }),
        "Effect"
    );
}

#[test]
fn gate_and_compressor_name_a_placement_alike_and_never_repeat_a_label() {
    use crate::app::presence::StagePresence;
    use crate::ui::sheets::compressor::compressor_positions;
    use crate::ui::sheets::gate::gate_positions;
    use rigwerk_audio::{NamBlockControls, NamPosition, NamStack};
    let stack = |positions: &[NamPosition]| {
        let mut stack = NamStack::default();
        for (id, position) in positions.iter().enumerate() {
            stack.push(NamBlockControls {
                id: id as u32,
                position: *position,
                ..NamBlockControls::default()
            });
        }
        stack
    };
    let stacks = [
        stack(&[]),
        stack(&[NamPosition::Pre]),
        stack(&[NamPosition::Post]),
        stack(&[NamPosition::Pre, NamPosition::Post]),
    ];
    for bits in 0..1u32 << 7 {
        let bit = |n: u32| bits & (1 << n) != 0;
        let shown = StagePresence {
            double: bit(0),
            pitch: bit(1),
            compressor: bit(2),
            gate: bit(3),
            cab: bit(4),
            pre_eq: bit(5),
            post_eq: bit(6),
        };
        for nam in &stacks {
            for is_return in [false, true] {
                let comp = compressor_positions(nam, is_return, &shown);
                let gate = gate_positions(nam, is_return, &shown);
                for options in [&comp[..], &gate[..]] {
                    for (index, option) in options.iter().enumerate() {
                        assert!(
                            options[index + 1..]
                                .iter()
                                .all(|other| other.label != option.label),
                            "{:?} repeats for {shown:?}",
                            option.label
                        );
                    }
                }
                for option in &gate {
                    if let Some(same) = comp
                        .iter()
                        .find(|other| other.placement == option.placement)
                    {
                        assert_eq!(same.label, option.label, "{shown:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_scope_sheet_shows_demo_without_fake_scan_counts() {
    use rigwerk_audio::EngineState;

    let mut app = blank_app();
    app.engine.state = EngineState::Preview;
    let ctx = egui::Context::default();
    crate::ui::theme::configure_style(&ctx);
    let mut input = test_input(None);
    input.time = Some(2.0);
    let output = run_frame(&ctx, input, |ui| app.scope_sheet(ui));
    let texts: Vec<String> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|text| text == "Demo"), "{texts:?}");
    assert!(
        texts.iter().any(|text| text.contains("demo device")),
        "{texts:?}"
    );
    assert!(!texts.iter().any(|text| text == "Stopped"), "{texts:?}");
    assert!(!texts.iter().any(|text| text.contains("96")), "{texts:?}");
    assert_eq!(
        texts.iter().filter(|text| text.as_str() == "—").count(),
        3,
        "peaks and sample count read em dash in Demo: {texts:?}"
    );
}

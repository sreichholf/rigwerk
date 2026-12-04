use eframe::egui;

use crate::app::blank_app;
use crate::app::screen::Sheet;
use crate::ui::sheets::sheet_top_stroke;
use crate::ui::widgets::{accesskit_frame, node_named};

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
    assert_eq!(app.sheet_title(Sheet::Compressor { path: 0 }), "Compressor");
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

//! The board body.  The layout owns every port and rect; this module reads
//! it, paints it, and sends every change through `RigWerkApp`.

mod cards;
mod geom;
mod paint;
mod pedal;

use eframe::egui;
use egui::{
    pos2, Align, Align2, Color32, CornerRadius, Layout, Rect, RichText, Sense, Stroke, UiBuilder,
    Vec2,
};

use crate::app::chain::{chain_stages, ChainStage};
use crate::app::paths::PathInfo;
use crate::app::screen::{format_ms, ConfirmAction, Sheet};
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::theme::{
    control_face, font, palette, pedal_material as material, with_alpha, Palette, TypeRole,
};
use crate::ui::widgets::{
    format_db, format_pan, horizontal_meter, pan_knob, popover, row_info, styled_slider,
    OutlineButton, SliderStyle, PAN_KNOB_W,
};
use geom::{layout, Band, Board, Input, PathInput, PathRow, Port, Side, Stroke as Cable, Tier};
use pedal::{PedalEvent, StageSnap};
use rigwerk_audio::path_level_gain;
use rigwerk_audio::{StagePlacement, MAX_EFFECTS, MAX_PATHS};

const INPUT_W: f32 = 184.0;
const GUTTER: f32 = 96.0;
const SIDE_W: f32 = 240.0;
const COLUMN_H: f32 = 30.0;
/// The scroll thumb's own strip under the lower pedals.
const BAR_STRIP: f32 = 6.0;
const MIN_BOARD_H: f32 = 520.0;
const ADD_H: f32 = 44.0;
/// The path name's floor: a two-word name stays readable before it ellipsizes.
const NAME_MIN_W: f32 = 96.0;
/// A long name cannot reserve more than this; it ellipsizes instead, so the
/// optional header items and the collapse chevron keep their room.
const NAME_MAX_W: f32 = 160.0;
/// The chevron's square, shared by the header budget and the button.
const CHEVRON_W: f32 = 18.0;
/// The level fader's width, and the floor it stops at before an optional
/// header item drops.
const LEVEL_W: f32 = 96.0;
const LEVEL_MIN_W: f32 = 64.0;
/// The header's horizontal meter.
const HEADER_METER_W: f32 = 40.0;
/// The value readout's padding around its worst-case `-60.0 dB`.
const READOUT_PAD: f32 = 2.0;
/// The widest DSP label: the marker plus a full share.
const DSP_WORST: &str = "▲ DSP 100 %";
/// An outline button's inner padding; [`crate::ui::widgets::fit_text`] needs
/// this much to show the label without an ellipsis.
const SOURCE_PAD: f32 = 16.0;
const ADD_GAP: f32 = 12.0;
/// The lower tier starts this far above the well, so its inset shadow shows
/// behind the first row of pedals.
const LOWER_LIFT: f32 = 8.0;

struct SnapContext<'a> {
    any_solo: bool,
    infos: &'a [PathInfo],
    marker: Option<usize>,
    sheet: Option<Sheet>,
    rate: u32,
}

struct PathSnap {
    slot: usize,
    name: String,
    colour: u8,
    is_return: bool,
    audible: bool,
    level_db: f32,
    pan: f32,
    mute: bool,
    solo: bool,
    meter: f32,
    stages: Vec<StageSnap>,
    collapsed: bool,
    chain_bypass: bool,
    effects: usize,
    feeds: [bool; 2],
    sends: [f32; MAX_PATHS],
    latency_ms: f32,
    dsp_load: Option<f32>,
    dsp_peak: Option<f32>,
    dsp_marker: bool,
    source: String,
    gate: StagePlacement,
    compressor: StagePlacement,
    scroll: f32,
}

impl RigWerkApp {
    pub(crate) fn board_page(&mut self, ui: &mut egui::Ui) {
        let colours = palette(ui.ctx());
        let full = ui.available_rect_before_wrap();
        let slots = self.path_slots();
        let output_count = self.output_device_rows().len();
        let infos = self.path_infos();
        let snap_context = SnapContext {
            any_solo: self.any_solo(),
            infos: &infos,
            marker: self.dsp_marker_path(),
            sheet: self.chrome.sheet,
            rate: self.nam_rate().max(1),
        };

        let body_top = full.top() + COLUMN_H;
        let side_left = full.right() - SIDE_W;
        let path_left = full.left() + INPUT_W + GUTTER;
        let path_w = (side_left - GUTTER - path_left).max(320.0);

        let snaps: Vec<PathSnap> = slots
            .into_iter()
            .filter_map(|slot| {
                let scroll = ui.data(|data| data.get_temp::<f32>(middle_id(slot)).unwrap_or(0.0));
                self.path_snap(slot, &snap_context, scroll)
            })
            .collect();

        self.column_header(ui, colours, full, path_left, side_left, snaps.len());

        let probe_master = Rect::from_min_size(
            pos2(side_left, body_top),
            Vec2::new(cards::MASTER_W, cards::MASTER_H),
        );
        let probe_outputs = cards::output_rects(&probe_master, full.right(), output_count);
        let probe = layout(&Input {
            input_card: Rect::from_min_size(pos2(full.left(), body_top), Vec2::new(INPUT_W, 1.0)),
            channels: Vec::new(),
            origin: pos2(path_left, body_top),
            paths: path_inputs(&snaps, path_w),
            master: probe_master,
            outputs: probe_outputs.clone(),
        });
        let rows_h = probe
            .rows
            .last()
            .map_or(0.0, |row| row.rect.bottom() - body_top);
        let right_h = probe_outputs
            .last()
            .map_or(cards::MASTER_H, |rect| rect.bottom() - body_top);
        let content_h = (rows_h + ADD_GAP + ADD_H)
            .max(right_h + ADD_GAP + ADD_H)
            .max(MIN_BOARD_H);

        let body_rect = Rect::from_min_max(pos2(full.left(), body_top), full.max);
        let mut body_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(body_rect)
                .layout(Layout::top_down(Align::Min)),
        );
        body_ui.shrink_clip_rect(body_rect.intersect(ui.clip_rect()));
        let scroll_style = &mut body_ui.spacing_mut().scroll;
        scroll_style.bar_width = 3.0;
        scroll_style.floating = true;
        scroll_style.floating_width = 3.0;
        scroll_style.floating_allocated_width = 0.0;
        egui::ScrollArea::vertical()
            .id_salt("console_board_body")
            .auto_shrink([false, false])
            .show(&mut body_ui, |ui| {
                let (content, _) =
                    ui.allocate_exact_size(Vec2::new(full.width(), content_h), Sense::hover());
                self.board_content(ui, colours, &snaps, content);
            });
        ui.allocate_rect(full, Sense::hover());
    }

    fn column_header(
        &mut self,
        ui: &mut egui::Ui,
        colours: &Palette,
        full: Rect,
        path_left: f32,
        side_left: f32,
        paths: usize,
    ) {
        self.input_group_label(ui, pos2(full.left(), full.top()));
        let end = super::group_label(
            ui,
            pos2(path_left, full.top()),
            &t!("common.paths_count_of_max", count = paths, max = MAX_PATHS),
        );
        let mut x = end + 12.0;
        for (label, expand) in [
            (t!("console.board.header.expand_all"), true),
            (t!("console.board.header.collapse_all"), false),
        ] {
            let (response, width) = header_button(ui, colours, x, full.top(), &label);
            if response.clicked() {
                if expand {
                    self.expand_all_paths();
                } else {
                    self.collapse_all_paths();
                }
            }
            x += width + 6.0;
        }
        let label = if self.hide_disabled {
            t!("console.board.header.show_all")
        } else {
            t!("common.hide_disabled")
        };
        let (response, _) = header_button(ui, colours, x, full.top(), &label);
        if response
            .on_hover_text(t!(
                "common.hide_stages_that_are_off_or_bypassed_in_every_path"
            ))
            .clicked()
        {
            self.toggle_hide_disabled();
        }
        super::group_label(
            ui,
            pos2(side_left + 8.0, full.top()),
            &t!("console.board.header.master_outputs"),
        );
    }

    fn path_snap(&self, slot: usize, context: &SnapContext<'_>, scroll: f32) -> Option<PathSnap> {
        let path = self.paths.get(slot)?.as_ref()?;
        let views = self.engine_plugin_views(slot);
        let nam = path.nam_stack();
        let stages: Vec<ChainStage> = chain_stages(
            views.len(),
            path.mix.gate.slot,
            path.mix.compressor.slot,
            &nam,
            path.mix.is_return(),
            &path.shown,
        )
        .into_iter()
        .filter(|stage| self.stage_visible(slot, *stage))
        .collect();
        let infos = context.infos.iter().find(|info| info.slot == slot);
        let time = self.engine_path_dsp_time(slot);
        let stage_snaps = stages
            .iter()
            .map(|&stage| match stage {
                ChainStage::Double => StageSnap {
                    stage,
                    remove_armed: false,
                    colour: path.colour,
                    enamel: material::BONE,
                    name: "Double".to_owned(),
                    title: "Double".to_owned(),
                    eq_curve: None,
                    readout: crate::ui::sheets::double::row_mark(path.mix.double),
                    on: path.mix.double.enabled,
                    off: !path.mix.double.enabled,
                    bypass: false,
                    failed: false,
                    reason: None,
                    selected: context.sheet == Some(Sheet::Double { path: slot }),
                    paused: false,
                    empty: false,
                },
                ChainStage::Pitch => StageSnap {
                    stage,
                    remove_armed: false,
                    colour: path.colour,
                    enamel: material::PITCH_RED,
                    name: "Pitch".to_owned(),
                    title: "Pitch".to_owned(),
                    eq_curve: None,
                    readout: crate::ui::sheets::pitch::row_mark(path.mix.pitch),
                    on: path.mix.pitch.enabled,
                    off: !path.mix.pitch.enabled,
                    bypass: false,
                    failed: false,
                    reason: None,
                    selected: context.sheet == Some(Sheet::Pitch { path: slot }),
                    paused: false,
                    empty: false,
                },
                ChainStage::Comp => StageSnap {
                    stage,
                    remove_armed: false,
                    colour: path.colour,
                    enamel: material::COMP_BLUE,
                    name: "Comp".to_owned(),
                    title: "Comp".to_owned(),
                    eq_curve: None,
                    readout: crate::ui::sheets::compressor::row_mark(path.mix.compressor),
                    on: path.mix.compressor.enabled,
                    off: !path.mix.compressor.enabled,
                    bypass: false,
                    failed: false,
                    reason: None,
                    selected: context.sheet == Some(Sheet::Compressor { path: slot }),
                    paused: false,
                    empty: false,
                },
                ChainStage::PreEq => StageSnap {
                    stage,
                    remove_armed: false,
                    colour: path.colour,
                    enamel: material::SILVER,
                    name: "Pre EQ".to_owned(),
                    title: "Pre EQ".to_owned(),
                    eq_curve: Some(crate::ui::widgets::curve_db(&path.mix.eqs[0], context.rate)),
                    readout: "EQ".to_owned(),
                    on: path.mix.eqs[0].enabled,
                    off: !path.mix.eqs[0].enabled,
                    bypass: false,
                    failed: false,
                    reason: None,
                    selected: context.sheet
                        == Some(Sheet::Eq {
                            path: slot,
                            post: false,
                        }),
                    paused: false,
                    empty: false,
                },
                ChainStage::Gate => StageSnap {
                    stage,
                    remove_armed: false,
                    colour: path.colour,
                    enamel: material::BONE,
                    name: "Gate".to_owned(),
                    title: "Gate".to_owned(),
                    eq_curve: None,
                    readout: format_db(path.mix.gate.threshold_db, 0),
                    on: path.mix.gate.enabled,
                    off: !path.mix.gate.enabled,
                    bypass: false,
                    failed: false,
                    reason: None,
                    selected: context.sheet == Some(Sheet::Gate { path: slot }),
                    paused: false,
                    empty: false,
                },
                ChainStage::Nam(index) => {
                    let block = path.nam.get(index);
                    let on = block.is_some_and(|block| block.controls.enabled);
                    let (title, readout) = match block {
                        Some(block) => (
                            if block.name.is_empty() {
                                "NAM".to_owned()
                            } else {
                                block.name.clone()
                            },
                            if block.model.trim().is_empty() {
                                t!("common.off").to_string()
                            } else {
                                format!("{:.0} %", block.load_share(context.rate) * 100.0)
                            },
                        ),
                        None => ("NAM".to_owned(), t!("common.off").to_string()),
                    };
                    StageSnap {
                        stage,
                        remove_armed: self
                            .confirm_armed(ConfirmAction::RemoveNamBlock(slot, index)),
                        colour: path.colour,
                        enamel: material::CREAM,
                        name: "NAM".to_owned(),
                        title,
                        eq_curve: None,
                        readout,
                        on,
                        off: !on,
                        bypass: false,
                        failed: block.is_some_and(|block| block.error.is_some()),
                        reason: block.and_then(|block| block.error.clone()),
                        selected: context.sheet == Some(Sheet::Nam { path: slot, index }),
                        paused: false,
                        empty: block.is_none(),
                    }
                }
                ChainStage::Effect(index) => {
                    let view = views.get(index);
                    let latency = view.map_or(0.0, |view| {
                        view.latency as f32 * 1000.0 / context.rate as f32
                    });
                    StageSnap {
                        stage,
                        remove_armed: self.confirm_armed(ConfirmAction::RemoveEffect(slot, index)),
                        colour: path.colour,
                        enamel: material::effect_enamel(
                            view.map_or("", |view| view.category.as_str()),
                        ),
                        name: view.map_or_else(
                            || t!("common.effect").to_string(),
                            |view| view.name.clone(),
                        ),
                        title: view.map_or_else(
                            || t!("common.effect").to_string(),
                            |view| view.name.clone(),
                        ),
                        eq_curve: None,
                        readout: format_ms(latency),
                        on: view.is_some_and(|view| !view.bypass),
                        off: false,
                        bypass: view.is_some_and(|view| view.bypass),
                        failed: view.is_some_and(|view| view.error.is_some()),
                        reason: view.and_then(|view| view.error.clone()),
                        selected: context.sheet == Some(Sheet::Effect { path: slot, index }),
                        paused: view.is_some_and(|view| view.paused),
                        empty: false,
                    }
                }
                ChainStage::Cab => {
                    let none = path.cab_file.trim().is_empty();
                    StageSnap {
                        stage,
                        remove_armed: false,
                        colour: path.colour,
                        enamel: material::CAB_FRAME,
                        name: "Cab".to_owned(),
                        title: "Cab".to_owned(),
                        eq_curve: None,
                        readout: if none {
                            t!("common.off").to_string()
                        } else if path.cab_name.is_empty() {
                            "…".to_owned()
                        } else {
                            path.cab_name.clone()
                        },
                        on: path.mix.cab.enabled,
                        off: !path.mix.cab.enabled,
                        bypass: false,
                        failed: path.cab_error.is_some(),
                        reason: path.cab_error.clone(),
                        selected: context.sheet == Some(Sheet::Cab { path: slot }),
                        paused: false,
                        empty: false,
                    }
                }
                ChainStage::PostEq => StageSnap {
                    stage,
                    remove_armed: false,
                    colour: path.colour,
                    enamel: material::SILVER,
                    name: "Post EQ".to_owned(),
                    title: "Post EQ".to_owned(),
                    eq_curve: Some(crate::ui::widgets::curve_db(&path.mix.eqs[1], context.rate)),
                    readout: "EQ".to_owned(),
                    on: path.mix.eqs[1].enabled,
                    off: !path.mix.eqs[1].enabled,
                    bypass: false,
                    failed: false,
                    reason: None,
                    selected: context.sheet
                        == Some(Sheet::Eq {
                            path: slot,
                            post: true,
                        }),
                    paused: false,
                    empty: false,
                },
            })
            .collect();
        let [left, right] = self.meters.path_levels[slot];
        Some(PathSnap {
            slot,
            name: path.name.clone(),
            colour: path.colour,
            is_return: path.mix.is_return(),
            audible: Self::mix_audible(&path.mix, context.any_solo),
            level_db: path.mix.level_db,
            pan: path.mix.pan,
            mute: path.mix.mute,
            solo: path.mix.solo,
            meter: left.max(right).clamp(0.0, 1.0),
            stages: stage_snaps,
            collapsed: self.path_collapsed(slot),
            chain_bypass: path.mix.chain_bypass,
            effects: views.len(),
            feeds: [
                path.mix.routes[0][0] || path.mix.routes[0][1],
                path.mix.routes[1][0] || path.mix.routes[1][1],
            ],
            sends: path.mix.sends,
            latency_ms: infos.map_or(0.0, |info| info.latency_ms),
            dsp_load: time.map(|time| time.avg_share() * 100.0),
            dsp_peak: time.map(|time| time.peak_share() * 100.0),
            dsp_marker: context.marker == Some(slot),
            source: self.source_label(slot),
            gate: path.mix.gate.slot,
            compressor: path.mix.compressor.slot,
            scroll,
        })
    }

    fn board_content(
        &mut self,
        ui: &mut egui::Ui,
        colours: &Palette,
        snaps: &[PathSnap],
        content: Rect,
    ) {
        let output_count = self.output_device_rows().len();
        let side_left = content.right() - SIDE_W;
        let path_w = (side_left - GUTTER - (content.left() + INPUT_W + GUTTER)).max(320.0);
        let top = content.top();
        let input_card = Rect::from_min_size(
            pos2(content.left(), top),
            Vec2::new(INPUT_W, content.height()),
        );
        let master = Rect::from_min_size(
            pos2(side_left, top),
            Vec2::new(cards::MASTER_W, cards::MASTER_H),
        );
        let outputs = cards::output_rects(&master, content.right(), output_count);
        let channels = cards::channel_rects(&input_card);
        let board = layout(&Input {
            input_card,
            channels,
            origin: pos2(content.left() + INPUT_W + GUTTER, top),
            paths: path_inputs(snaps, path_w),
            master,
            outputs: outputs.clone(),
        });

        cards::input(self, ui, input_card);
        cards::master(self, ui, master);
        for (device, rect) in outputs.iter().enumerate() {
            cards::output(self, ui, device, *rect);
        }

        for (row, snap) in board.rows.iter().zip(snaps) {
            self.path_row(ui, colours, row, snap);
        }

        for stroke in &board.strokes {
            paint::paint_cable(
                ui,
                middle_stroke_clip(&board, stroke, content),
                &board.points(stroke),
                stroke,
                colours,
            );
        }
        board_sockets(ui, &board, snaps, colours);

        let rows_bottom = board.rows.last().map_or(top, |row| row.rect.bottom());
        let add_path_rect = Rect::from_min_size(
            pos2(content.left() + INPUT_W + GUTTER, rows_bottom + ADD_GAP),
            Vec2::new(path_w, ADD_H),
        );
        cards::add_path(self, ui, add_path_rect);

        let outputs_bottom = outputs.last().map_or(master.bottom(), |rect| rect.bottom());
        // Output cards sit in from the master's left by the bus margin.
        // The add control uses that same edge, so it lines up with them.
        let output_left = master.left() + cards::OUTPUT_INSET;
        let add_output_rect = Rect::from_min_size(
            pos2(output_left, outputs_bottom + ADD_GAP),
            Vec2::new((content.right() - output_left).max(48.0), ADD_H),
        );
        cards::add_output(self, ui, add_output_rect);
    }

    fn path_row(&mut self, ui: &mut egui::Ui, colours: &Palette, row: &PathRow, snap: &PathSnap) {
        let fill = if row.tier == Tier::Collapsed {
            colours.slot
        } else {
            colours.strip
        };
        let path_colour = colours.path[snap.colour as usize % colours.path.len()];
        let selected = self.chrome.sheet.and_then(Sheet::path) == Some(snap.slot);
        let hovered = ui.rect_contains_pointer(row.rect);
        paint::card(ui, row.rect, fill, colours.line, 4);

        if row.tier != Tier::Collapsed {
            let well = row.middle_well();
            let lower_top = well.map_or(row.rect.bottom(), |well| well.top() - LOWER_LIFT);
            let floor_radius = if row.tier == Tier::One {
                CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 4,
                    se: 4,
                }
            } else {
                CornerRadius::ZERO
            };
            paint::tier(
                ui,
                Rect::from_min_max(
                    pos2(row.rect.left(), row.header().bottom()),
                    pos2(row.rect.right(), lower_top),
                ),
                colours,
                floor_radius,
            );
            if let Some(well) = well {
                paint::lower_tier(
                    ui,
                    Rect::from_min_max(pos2(row.rect.left(), lower_top), row.rect.max),
                    colours,
                    CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: 4,
                        se: 4,
                    },
                );
                paint::well_band(ui, well, colours);
            }
            paint::outline(ui, row.rect, colours.line, CornerRadius::same(4));
            if let Some(well) = well {
                self.middle_scroll(ui, well, row, snap);
            }
        }

        // The floor covers the card, so the path mark goes on last.
        if selected {
            ui.painter()
                .rect_filled(row.rect, CornerRadius::same(4), with_alpha(path_colour, 26));
        }
        if selected || hovered {
            ui.painter().rect_stroke(
                row.rect,
                CornerRadius::same(4),
                Stroke::new(if selected { 1.5 } else { 1.0 }, path_colour),
                egui::StrokeKind::Inside,
            );
        }
        paint_cap(ui, row, path_colour);

        self.path_header(ui, colours, row, snap);

        if row.tier == Tier::Collapsed {
            return;
        }
        let well = row.middle_well();
        for (index, pedal) in row.pedals.iter().enumerate() {
            // The well's pedals end on its bottom edge; keep the pad below
            // in the clip so their drop shadows are not cut off with them.
            let in_well = well.is_some()
                && (pedal.band == Band::Middle || (row.back_in_well() && pedal.band == Band::Back));
            let clip = if in_well {
                well.map_or(row.rect, |well| {
                    Rect::from_min_max(well.min, pos2(well.right(), row.rect.bottom()))
                })
            } else {
                row.rect
            };
            let id = ui.make_persistent_id(("board_pedal", snap.slot, index));
            match pedal.kind {
                geom::PedalKind::Stage(stage) => {
                    let Some(stage_snap) = snap.stages.iter().find(|snap| snap.stage == stage)
                    else {
                        continue;
                    };
                    let (event, held) = pedal::paint_pedal(
                        ui, colours, pedal.rect, stage_snap, snap.slot, id, clip,
                    );
                    if held {
                        self.hold_confirm();
                    }
                    if event.is_some() {
                        self.select_path(snap.slot);
                    }
                    match event {
                        Some(PedalEvent::Open) => {
                            self.open_sheet(Sheet::for_stage(snap.slot, stage));
                        }
                        Some(PedalEvent::OpenEditor) => {
                            if let ChainStage::Effect(index) = stage {
                                self.open_effect(snap.slot, index);
                            }
                        }
                        Some(PedalEvent::Bypass) => {
                            self.set_stage_on(snap.slot, stage, !stage_snap.on);
                        }
                        Some(PedalEvent::Chain(event)) => {
                            self.chain_row_event(
                                snap.slot,
                                stage,
                                Some(event),
                                stage_snap.menu_on(),
                            );
                        }
                        Some(PedalEvent::Drop { from, delta }) => match stage {
                            ChainStage::Effect(_) => self.move_effect(snap.slot, from, delta),
                            ChainStage::Nam(_) => {
                                self.move_nam_block(snap.slot, from, delta);
                            }
                            _ => {}
                        },
                        None => {}
                    }
                }
                geom::PedalKind::AddEffect => {
                    if pedal::paint_add(
                        ui,
                        pedal.rect,
                        snap.effects < MAX_EFFECTS,
                        clip,
                        id.with("add"),
                    ) && self.select_path(snap.slot)
                    {
                        self.open_effect_browser(snap.slot, snap.effects);
                    }
                }
            }
        }
        if row.tier == Tier::One {
            group_tags(ui, row);
        }
    }

    fn middle_scroll(&mut self, ui: &mut egui::Ui, well: Rect, row: &PathRow, snap: &PathSnap) {
        let max = row.middle_scroll_max();
        if max <= 0.0 {
            ui.data_mut(|data| data.remove::<f32>(middle_id(snap.slot)));
            return;
        }
        // The thumb gets the row's padding under the pedals; egui would
        // otherwise draw it in the pedal strip, where the pedals cover it.
        let bar = Rect::from_min_max(well.min, pos2(well.right(), well.bottom() + BAR_STRIP));
        let mut well_ui = ui.new_child(
            UiBuilder::new()
                .max_rect(bar)
                .layout(Layout::left_to_right(Align::Min)),
        );
        well_ui.shrink_clip_rect(bar.intersect(ui.clip_rect()));
        let style = &mut well_ui.spacing_mut().scroll;
        style.bar_width = 3.0;
        style.floating = true;
        style.floating_width = 3.0;
        style.floating_allocated_width = 0.0;
        let output = egui::ScrollArea::horizontal()
            .id_salt(("console_board_middle", snap.slot))
            .horizontal_scroll_offset(snap.scroll)
            .auto_shrink([false, false])
            .show(&mut well_ui, |ui| {
                ui.allocate_exact_size(
                    Vec2::new(well.width() + max, well.height()),
                    Sense::hover(),
                );
            });
        let offset = output.state.clamped_offset().x;
        ui.data_mut(|data| data.insert_temp(middle_id(snap.slot), offset));
    }

    fn path_header(
        &mut self,
        ui: &mut egui::Ui,
        colours: &Palette,
        row: &PathRow,
        snap: &PathSnap,
    ) {
        let header = row.header();
        // Empty header space opens the path sheet, as empty strip space does
        // on the mixer.  The header's own controls sit above it.
        let surface = ui.interact(
            header.intersect(ui.clip_rect()),
            egui::Id::unique(("board_path_header", snap.slot)),
            Sense::click(),
        );
        row_info(
            &surface,
            egui::Role::Button,
            true,
            t!("console.path.surface", name = &snap.name),
            None,
            None,
        );
        let content = Rect::from_min_max(
            pos2(header.left() + 8.0, header.top() + 5.0),
            pos2(header.right() - 8.0, header.bottom() - 3.0),
        );
        let mut hui = ui.new_child(
            UiBuilder::new()
                .max_rect(content)
                .layout(Layout::right_to_left(Align::Center)),
        );
        hui.shrink_clip_rect(content.intersect(ui.clip_rect()));
        hui.spacing_mut().item_spacing.x = 4.0;

        // The pan, the name and its chevron never drop.  Source is the last
        // optional item to go, then Bypass all, the DSP load, and the meter
        // with its level value; each needs the items nearer the name too.
        let gap = hui.spacing().item_spacing.x;
        let text_w =
            |text: &str, face, role| crate::ui::widgets::text_width(&hui, text, &font(face, role));
        let latency = format_ms(snap.latency_ms);
        let latency_w = text_w(&latency, Face::Mono, TypeRole::Secondary);
        let dsp_show_w = text_w(DSP_WORST, Face::Mono, TypeRole::Secondary) + gap;
        let source_w = text_w(&snap.source, Face::SansMedium, TypeRole::Control) + SOURCE_PAD + gap;
        let wants_bypass = !snap.collapsed && snap.effects > 0;
        let bypass_w = if wants_bypass {
            let bypass = t!("widgets.chain.bypass_all");
            text_w(&bypass, Face::Sans, TypeRole::Control) + 20.0 + gap
        } else {
            0.0
        };
        let level_text = format_db(snap.level_db, 1);
        let worst_level = format_db(rigwerk_audio::PATH_LEVEL_MIN_DB, 1);
        let readout_show_w =
            text_w(&worst_level, Face::Mono, TypeRole::Secondary) + READOUT_PAD + gap;
        let meter_w = HEADER_METER_W + gap;
        // "L100" is the widest readout. A label sized to its text would
        // grow the slot as the pan moves and shove the slider sideways.
        let pan_value_w = text_w("L100", Face::Mono, TypeRole::GridHeader);
        let pan_w = PAN_KNOB_W;
        let caret_w = text_w(" ▾", Face::SansMedium, TypeRole::Control);
        // The name menu's padding plus the caret; `path_name` fits the text
        // into this width and adds a 2 pt margin.
        let name_need = (text_w(&snap.name, Face::SansMedium, TypeRole::Control) + caret_w + 8.0)
            .clamp(NAME_MIN_W, NAME_MAX_W);
        // The drop decision uses the worst-case value and DSP text and the
        // name floor, so it does not move with the live numbers.
        let base = (pan_value_w + gap + pan_w)
            + gap
            + if snap.is_return {
                0.0
            } else {
                super::TOGGLE_W + gap
            }
            + super::TOGGLE_W
            + gap
            + latency_w
            + gap
            + NAME_MIN_W
            + gap
            + CHEVRON_W;
        // The name's text is reserved before any optional item, so a wider
        // header shows more items without ellipsizing the name.
        let name_extra = (name_need - NAME_MIN_W).max(0.0);
        let fixed = base + LEVEL_MIN_W + gap + name_extra;
        let room = (content.width() - fixed).max(0.0);
        let show_source = room >= source_w;
        let show_bypass = wants_bypass && room >= source_w + bypass_w;
        let show_dsp = room >= source_w + bypass_w + dsp_show_w;
        let show_readout = room >= source_w + bypass_w + dsp_show_w + readout_show_w + meter_w;
        // Lay out with the widths that survived, so a live number never
        // truncates the Source or the name.  The name gets its text before
        // the fader grows past its floor.
        let optional = (if show_source { source_w } else { 0.0 })
            + (if show_bypass { bypass_w } else { 0.0 })
            + (if show_dsp { dsp_show_w } else { 0.0 })
            + (if show_readout {
                readout_show_w + meter_w
            } else {
                0.0
            });
        let level_w =
            (content.width() - base - optional - gap - name_extra).clamp(LEVEL_MIN_W, LEVEL_W);

        // Same order as the mixer strip: level, M, S, then the pan.
        // The header lays out right to left, so the pan is allocated first.
        let mut pan = snap.pan;
        let (value_rect, _) = hui.allocate_exact_size(Vec2::new(pan_value_w, 22.0), Sense::hover());
        hui.painter().text(
            value_rect.right_center(),
            Align2::RIGHT_CENTER,
            format_pan(pan),
            font(Face::Mono, TypeRole::GridHeader),
            colours.text2,
        );
        if pan_knob(
            &mut hui,
            &mut pan,
            &t!("common.name_pan", name = &snap.name),
        )
        .changed()
        {
            self.set_path_pan(snap.slot, pan);
        }
        if !snap.is_return
            && header_toggle(
                &mut hui,
                snap.solo,
                "S",
                &t!("common.solo_name", name = &snap.name),
            )
        {
            self.set_path_solo(snap.slot, !snap.solo);
        }
        if header_toggle(
            &mut hui,
            snap.mute,
            "M",
            &t!("common.mute_name", name = &snap.name),
        ) {
            self.set_path_mute(snap.slot, !snap.mute);
        }
        if show_readout {
            let (rect, _) =
                hui.allocate_exact_size(Vec2::new(readout_show_w - gap, 20.0), Sense::hover());
            hui.painter().text(
                rect.right_center(),
                Align2::RIGHT_CENTER,
                &level_text,
                font(Face::Mono, TypeRole::Secondary),
                colours.text2,
            );
        }
        let mut level = snap.level_db;
        let shown = format_db(level, 1);
        if styled_slider(
            &mut hui,
            &mut level,
            rigwerk_audio::PATH_LEVEL_MIN_DB,
            rigwerk_audio::PATH_LEVEL_MAX_DB,
            0.1,
            SliderStyle::named(
                colours.meter,
                t!("common.name_level", name = &snap.name).to_string(),
            )
            .value(shown)
            .fader()
            .width(level_w),
        )
        .changed()
        {
            self.set_path_level(snap.slot, level);
        }
        if show_readout {
            hui.allocate_ui_with_layout(
                Vec2::new(HEADER_METER_W, 10.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    horizontal_meter(ui, snap.meter, &t!("common.name_meter", name = &snap.name));
                },
            );
        }
        if show_dsp {
            dsp_label(&mut hui, colours, snap, dsp_show_w - gap);
        }
        hui.label(
            RichText::new(latency)
                .font(font(Face::Mono, TypeRole::Secondary))
                .color(colours.text2),
        )
        .on_hover_text(t!("common.the_chain_s_latency"));

        if show_bypass {
            let mut bypassed = snap.chain_bypass;
            if crate::ui::widgets::bypass_all(&mut hui, &mut bypassed).changed()
                && self.select_path(snap.slot)
            {
                self.set_chain_bypass(bypassed);
            }
        }
        if show_source {
            let width = source_w - gap;
            hui.allocate_ui_with_layout(
                Vec2::new(width, content.height()),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let name = t!("common.source");
                    // Match SOURCE_PAD so the button stays inside its reserved width.
                    ui.spacing_mut().button_padding.x = SOURCE_PAD / 2.0;
                    let button = OutlineButton::new(&snap.source)
                        .name(&name)
                        .full_width()
                        .show(ui)
                        .on_hover_text(t!(
                            "common.which_input_channels_feed_this_path_and_stereo_or_mono"
                        ));
                    popover(ui, &button, |ui| self.source_popover(ui, snap.slot));
                },
            );
        }
        // The budget reserves the name floor; share any room the fader could
        // not take with it, and never push the chevron off.
        let name_w = (hui.available_width() - (CHEVRON_W + gap)).max(0.0);
        hui.allocate_ui_with_layout(
            Vec2::new(name_w, content.height()),
            Layout::left_to_right(Align::Center),
            |ui| self.path_name(ui, snap.slot, &snap.name),
        );
        if chevron(&mut hui, !snap.collapsed, &snap.name).clicked() {
            self.set_path_collapsed(snap.slot, !snap.collapsed);
        }
        if surface.clicked() {
            self.open_sheet(Sheet::Path { path: snap.slot });
        }
    }
}

fn path_inputs(snaps: &[PathSnap], width: f32) -> Vec<PathInput> {
    snaps
        .iter()
        .enumerate()
        .map(|(index, snap)| {
            let mut sends = Vec::new();
            if !snap.is_return {
                for (other, target) in snaps.iter().enumerate() {
                    if other == index || !target.is_return {
                        continue;
                    }
                    if path_level_gain(snap.sends[target.slot]) > 0.0 {
                        sends.push(other);
                    }
                }
            }
            PathInput {
                stages: snap.stages.iter().map(|stage| stage.stage).collect(),
                gate: snap.gate,
                compressor: snap.compressor,
                width,
                collapsed: snap.collapsed,
                feeds: snap.feeds,
                sends,
                is_return: snap.is_return,
                muted: !snap.audible,
                level: snap.meter,
                colour: snap.colour,
                middle_scroll: snap.scroll,
            }
        })
        .collect()
}

fn middle_id(slot: usize) -> egui::Id {
    egui::Id::unique(("console_board_middle_offset", slot))
}

fn header_button(
    ui: &mut egui::Ui,
    colours: &Palette,
    x: f32,
    top: f32,
    label: &str,
) -> (egui::Response, f32) {
    let text_font = font(Face::Sans, TypeRole::Secondary);
    let width = ui
        .painter()
        .layout_no_wrap(label.to_owned(), text_font.clone(), colours.text)
        .size()
        .x
        + 16.0;
    let rect = Rect::from_min_size(
        pos2(x, top + (COLUMN_H - 22.0) / 2.0),
        Vec2::new(width, 22.0),
    );
    let response = ui.allocate_rect(rect, Sense::click());
    let (fill, stroke, ink) = control_face(
        colours,
        false,
        response.hovered(),
        response.is_pointer_button_down_on(),
        colours.slot,
        colours.text2,
    );
    ui.painter().rect_filled(rect, CornerRadius::same(3), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, stroke),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        text_font,
        ink,
    );
    row_info(&response, egui::Role::Button, true, label, None, None);
    crate::ui::widgets::palette_focus(ui, &response, rect);
    (response.on_hover_text(label), width)
}

fn header_toggle(ui: &mut egui::Ui, on: bool, label: &str, name: &str) -> bool {
    let response = super::toggle_visual(ui, on, label);
    row_info(&response, egui::Role::Button, true, name, Some(on), None);
    response.on_hover_text(name).clicked()
}

fn dsp_label(ui: &mut egui::Ui, colours: &Palette, snap: &PathSnap, width: f32) {
    let load_text = match snap.dsp_load {
        Some(share) => format!("DSP {share:.0} %"),
        None => "DSP –".to_owned(),
    };
    let detail = match (snap.dsp_load, snap.dsp_peak) {
        (Some(share), Some(peak)) => t!(
            "console.board.path.dsp_detail",
            avg = share : {:.0},
            peak = peak : {:.0},
        )
        .to_string(),
        _ => t!("common.this_path_s_share_of_the_buffer_time").to_string(),
    };
    let text = if snap.dsp_marker {
        format!("▲ {load_text}")
    } else {
        load_text
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
    ui.painter().text(
        rect.right_center(),
        Align2::RIGHT_CENTER,
        &text,
        font(Face::Mono, TypeRole::Secondary),
        if snap.dsp_marker {
            colours.warn
        } else {
            colours.text3
        },
    );
    if snap.dsp_marker {
        response.on_hover_text(t!(
            "common.the_paths_need_more_of_the_buffer_than_it_has_this_path_takes_the_most_detail",
            detail = detail
        ));
    } else {
        response.on_hover_text(detail);
    }
}

fn chevron(ui: &mut egui::Ui, expanded: bool, name: &str) -> egui::Response {
    let colours = palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(CHEVRON_W), Sense::click());
    // Pressed is also hovered, so the line fill has to win.  Rest is the
    // glyph alone.
    if response.is_pointer_button_down_on() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), colours.line);
    } else if response.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), colours.slot);
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        if expanded { "▾" } else { "▸" },
        font(Face::SansMedium, TypeRole::Control),
        colours.text2,
    );
    let label = if expanded {
        t!("console.board.label.collapse", name = name).to_string()
    } else {
        t!("console.board.label.expand", name = name).to_string()
    };
    row_info(
        &response,
        egui::Role::Button,
        true,
        label.clone(),
        None,
        None,
    );
    crate::ui::widgets::palette_focus(ui, &response, rect);
    response.on_hover_text(label)
}

fn paint_cap(ui: &egui::Ui, row: &PathRow, colour: Color32) {
    // Inside the 1 pt border, with its inner corner radius, so the cap is
    // clipped by the row's rounded corner instead of spilling past it.
    let cap = Rect::from_min_size(
        row.rect.min + Vec2::new(1.0, 1.0),
        Vec2::new(row.rect.width() - 2.0, 3.0),
    );
    ui.painter().rect_filled(
        cap,
        CornerRadius {
            nw: 3,
            ne: 3,
            sw: 0,
            se: 0,
        },
        colour,
    );
}

fn group_tags(ui: &egui::Ui, row: &PathRow) {
    let middle: Vec<&geom::Pedal> = row
        .pedals
        .iter()
        .filter(|pedal| pedal.band == Band::Middle)
        .collect();
    let Some(top) = middle.first().map(|pedal| pedal.rect.top() - 3.0) else {
        return;
    };
    let span = |wanted: fn(&geom::PedalKind) -> bool| {
        let mut found = middle.iter().filter(|pedal| wanted(&pedal.kind));
        let first = found.next()?;
        let last = found.next_back().unwrap_or(first);
        Some((first.rect.left(), last.rect.left()))
    };
    if let Some((left, _)) = span(|kind| matches!(kind, geom::PedalKind::Stage(ChainStage::Nam(_))))
    {
        paint::group_tag(ui, pos2(left + 2.0, top), "Amp");
    }
    if let Some((left, _)) =
        span(|kind| matches!(kind, geom::PedalKind::Stage(ChainStage::Effect(_))))
    {
        paint::group_tag(ui, pos2(left + 2.0, top), &t!("common.effects"));
    }
}

fn board_sockets(ui: &egui::Ui, board: &Board, snaps: &[PathSnap], colours: &Palette) {
    for (index, (row, snap)) in board.rows.iter().zip(snaps).enumerate() {
        let colour = colours.path[snap.colour as usize % colours.path.len()];
        paint::socket(ui, board.ports.inlets[index], 4.5, colour, colours.slot);
        paint::socket(ui, board.ports.outlets[index], 4.5, colour, colours.slot);
        if let Some(at) = board.ports.middle_in[index] {
            paint::socket(ui, at, 4.5, colour, colours.well);
        }
        if !row.back_in_well() {
            if let Some(at) = board.ports.middle_out[index] {
                paint::socket(ui, at, 4.5, colour, colours.well);
            }
        }
    }
    for points in std::iter::once(&board.ports.master_in).chain(&board.ports.inputs) {
        let Some(first) = points.first().copied() else {
            continue;
        };
        let (low, high) = points
            .iter()
            .fold((f32::MAX, f32::MIN), |(low, high), point| {
                (low.min(point.y), high.max(point.y))
            });
        let centre = egui::pos2(first.x, (low + high) * 0.5);
        paint::terminal(ui, centre, high - low + 10.0, colours.line2, colours.slot);
    }
    for at in &board.ports.outputs {
        paint::socket(ui, *at, 4.5, colours.line2, colours.slot);
    }
}

fn middle_well_of(board: &Board, port: Port) -> Option<Rect> {
    match port {
        Port::Jack(path, index, _) => {
            let row = board.rows.get(path)?;
            let pedal = row.pedals.get(index)?;
            let in_well =
                pedal.band == Band::Middle || (row.back_in_well() && pedal.band == Band::Back);
            in_well.then(|| row.middle_well()).flatten()
        }
        Port::MiddleIn(path) | Port::MiddleOut(path) => board.rows.get(path)?.middle_well(),
        _ => None,
    }
}

/// The middle band's wires stay in the well; the elbows reach out of it.
fn middle_stroke_clip(board: &Board, stroke: &Cable, default: Rect) -> Rect {
    if let (Some(well), Some(_)) = (
        middle_well_of(board, stroke.start),
        middle_well_of(board, stroke.end),
    ) {
        return well;
    }
    // The row's inlet or outlet lead starts or ends on a pedal's jack.  When
    // that pedal is scrolled past the well edge, the lead must stop there
    // instead of running over the board.
    let lead = match (stroke.start, stroke.end) {
        (Port::Inlet(row), Port::Jack(path, index, _)) if row == path => Some((path, index)),
        (Port::Jack(path, index, _), Port::Outlet(row)) if row == path => Some((path, index)),
        _ => None,
    };
    if let Some((path, index)) = lead {
        if let Some(well) = middle_well_of(board, Port::Jack(path, index, Side::Left)) {
            return well;
        }
    }
    default
}

#[cfg(test)]
mod tests;

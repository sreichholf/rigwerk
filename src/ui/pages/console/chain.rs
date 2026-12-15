//! A path's chain on its strip, no taller than the height it is given, so
//! the latency line under it stays put.
//!
//! When the rows above the effects, the tail and one effect row fit, only
//! the effects group scrolls and the tail stays pinned.  Otherwise the
//! column scrolls and the effects are not a scroll of their own.  Rows
//! left below that scroll get the same fade as the effects group.

use eframe::egui;
use egui::{Stroke, Vec2};

use super::DensityStep;
use crate::app::chain::ChainStage;
use crate::app::screen::{format_ms, ConfirmAction, Sheet};
use crate::app::RigWerkApp;
use crate::ui::theme::palette;
use crate::ui::widgets::{
    add_effect_row, chain_event, chain_held, chain_row, effects_header, format_db, scroll_fade,
    ChainEvent, ChainMark, ChainRow, EffectDrag, NamDrag, CHAIN_ROW_H,
};
use rigwerk_audio::{NamPosition, StagePlacement, MAX_EFFECTS};

/// Includes the gap under the row.
const ROW_PITCH: f32 = CHAIN_ROW_H + 4.0;
/// The effects header follows the bypass chip, which is taller than a
/// chain row.  The fit uses that height so the tail is not reserved short.
const HEADER_H: f32 = 32.0;
/// A dragged row scrolls the list inside this distance of an edge.
const EDGE: f32 = 16.0;

/// Scrolls the chain while a dragged row sits near its top or bottom edge.
fn drag_edge_scroll(ui: &mut egui::Ui) {
    if let Some(pointer) = ui.ctx().pointer_hover_pos() {
        let clip = ui.clip_rect();
        if clip.x_range().contains(pointer.x) {
            if pointer.y < clip.top() + EDGE {
                ui.scroll_with_delta(Vec2::new(0.0, 4.0));
            } else if pointer.y > clip.bottom() - EDGE {
                ui.scroll_with_delta(Vec2::new(0.0, -4.0));
            }
        }
    }
}

/// How the effects sit in the column.  One scroll at a time.
#[derive(Clone, Copy, Debug, PartialEq)]
enum EffectRows {
    /// The group scrolls in this many points and the tail stays under it.
    Scroll(f32),
    /// Laid out with the other rows.  The column is the scroll.
    Inline,
}

/// `Pinned` keeps the tail under a scrolling effects group.  `effects` is
/// that group's height, or zero when the chain has no effects.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ChainFit {
    Pinned { effects: f32 },
    Column,
}

/// Chain rows above the effects, not counting the header.  An empty NAM
/// group is still the one Off row.
fn rows_above(
    double: bool,
    pitch: bool,
    comp_input: bool,
    pre_eq: bool,
    gate_pre: bool,
    pre_nam: usize,
    nam_empty: bool,
) -> usize {
    usize::from(double)
        + usize::from(pitch)
        + usize::from(comp_input)
        + usize::from(pre_eq)
        + usize::from(gate_pre)
        + if nam_empty { 1 } else { pre_nam }
}

/// *+ Add effect*, the NAM rows after the effects, *Cab*, *Comp* when it
/// sits there, *Gate* when it sits there, and *Post EQ*.
fn rows_tail(
    post_nam: usize,
    comp_output: bool,
    gate_post: bool,
    cab: bool,
    post_eq: bool,
) -> usize {
    1 + usize::from(cab)
        + usize::from(comp_output)
        + usize::from(gate_post)
        + usize::from(post_eq)
        + post_nam
}

/// Cursor advance of the rows above the effects, including the header and
/// the gap after it.
fn above_advance(rows: usize, gap: f32) -> f32 {
    let rows = rows as f32;
    rows * CHAIN_ROW_H + HEADER_H + gap * (rows + 1.0)
}

fn tail_advance(rows: usize, gap: f32) -> f32 {
    rows as f32 * (CHAIN_ROW_H + gap)
}

/// `above` and `tail` include the gap after each of those rows.  `gap` is
/// the extra gap a scrolling effects group adds before the tail.  One
/// effect row is [`ROW_PITCH`].  A shorter budget is not given a viewport:
/// that viewport would push the tail out of `height`.
fn chain_fit(above: f32, tail: f32, gap: f32, height: f32, effects: usize) -> ChainFit {
    if effects == 0 {
        if above + tail <= height {
            ChainFit::Pinned { effects: 0.0 }
        } else {
            ChainFit::Column
        }
    } else {
        let group = height - above - gap - tail;
        if group >= ROW_PITCH {
            ChainFit::Pinned { effects: group }
        } else {
            ChainFit::Column
        }
    }
}

/// The smallest move that brings `top`..`bottom` into view.  The paths
/// group uses it sideways too.
pub(super) fn offset_to_show(top: f32, bottom: f32, offset: f32, viewport: f32) -> f32 {
    if top < offset {
        top.max(0.0)
    } else if bottom > offset + viewport {
        (bottom - viewport).max(0.0)
    } else {
        offset
    }
}

pub(super) fn rows_below(content: f32, offset: f32, viewport: f32) -> usize {
    let hidden = content - offset - viewport;
    if hidden <= 1.0 {
        0
    } else {
        (hidden / ROW_PITCH).ceil() as usize
    }
}

#[derive(Clone, Debug)]
struct NamRow {
    index: usize,
    shown: Option<String>,
    mark: String,
    failed: bool,
    reason: Option<String>,
    position: NamPosition,
}

impl RigWerkApp {
    fn chain_colour(&self, ui: &egui::Ui, slot: usize) -> Option<egui::Color32> {
        let colours = palette(ui.ctx());
        self.paths
            .get(slot)
            .and_then(Option::as_ref)
            .map(|path| colours.path[path.colour as usize % colours.path.len()])
    }

    pub(super) fn chain_column(
        &mut self,
        ui: &mut egui::Ui,
        slot: usize,
        height: f32,
        step: DensityStep,
    ) {
        // A NAM row shows its capture across the row, like an effect shows
        // its plugin; a block with none reads "Off".  The cabinet row does
        // the same for the impulse response.
        let Some((mix, shown, nam, nam_empty, cab_shown, cab_mark, cab_failed, cab_reason)) =
            self.paths[slot].as_ref().map(|path| {
                let nam_empty = path.nam.is_empty();
                let nam: Vec<NamRow> = path
                    .nam
                    .iter()
                    .enumerate()
                    .filter(|(_, block)| !self.hide_disabled || block.controls.enabled)
                    .map(|(index, block)| NamRow {
                        index,
                        shown: (!block.name.is_empty()).then(|| block.name.clone()),
                        mark: if block.model.trim().is_empty() {
                            t!("common.off").to_string()
                        } else {
                            format!("{:.0} %", block.load_share(self.nam_rate()) * 100.0)
                        },
                        failed: block.error.is_some(),
                        reason: block.error.clone(),
                        position: block.controls.position,
                    })
                    .collect();
                let cab_none = path.cab_file.trim().is_empty();
                let cab_shown =
                    (!cab_none && !path.cab_name.is_empty()).then(|| path.cab_name.clone());
                let cab_mark = if cab_none {
                    t!("common.off").to_string()
                } else {
                    String::new()
                };
                (
                    path.mix,
                    path.shown,
                    nam,
                    nam_empty,
                    cab_shown,
                    cab_mark,
                    path.cab_error.is_some(),
                    path.cab_error.clone(),
                )
            })
        else {
            return;
        };
        let rate = match self.snapshot.output_rate {
            0 => self.sample_rate.max(1),
            rate => rate,
        };
        let show_curve = matches!(step, DensityStep::Normal | DensityStep::CompactOutputs);
        let open = self.chrome.sheet;
        let gate_text = format_db(mix.gate.threshold_db, 0);
        let comp_text = crate::ui::sheets::compressor::row_mark(mix.compressor);
        let double_text = crate::ui::sheets::double::row_mark(mix.double);
        let pitch_text = crate::ui::sheets::pitch::row_mark(mix.pitch);
        let views = self.engine_plugin_views(slot);
        let total = views.len();
        let visible: Vec<usize> = views
            .iter()
            .enumerate()
            .filter(|(_, view)| !self.hide_disabled || !view.bypass)
            .map(|(index, _)| index)
            .collect();
        let count = visible.len();
        let pre: Vec<NamRow> = nam
            .iter()
            .filter(|row| row.position == NamPosition::Pre)
            .cloned()
            .collect();
        let post: Vec<NamRow> = nam
            .iter()
            .filter(|row| row.position == NamPosition::Post)
            .cloned()
            .collect();
        let overloaded =
            self.issue_state.dsp.severity() == Some(crate::app::issues::IssueSeverity::Error);
        let gap = ui.spacing().item_spacing.y;
        let double_on =
            !mix.is_return() && shown.double && self.stage_visible(slot, ChainStage::Double);
        let pitch_on =
            !mix.is_return() && shown.pitch && self.stage_visible(slot, ChainStage::Pitch);
        let comp_input = mix.compressor.slot == StagePlacement::Input
            && shown.compressor
            && self.stage_visible(slot, ChainStage::Comp);
        let comp_after_effects = mix.compressor.slot == StagePlacement::AfterEffects
            && shown.compressor
            && self.stage_visible(slot, ChainStage::Comp);
        let pre_eq_on = shown.pre_eq && self.stage_visible(slot, ChainStage::PreEq);
        let gate_pre = mix.gate.slot == StagePlacement::BeforeEffects
            && shown.gate
            && self.stage_visible(slot, ChainStage::Gate);
        let cab_on = shown.cab && self.stage_visible(slot, ChainStage::Cab);
        let comp_output = mix.compressor.slot == StagePlacement::Output
            && shown.compressor
            && self.stage_visible(slot, ChainStage::Comp);
        let gate_post = mix.gate.slot == StagePlacement::Output
            && shown.gate
            && self.stage_visible(slot, ChainStage::Gate);
        let post_eq_on = shown.post_eq && self.stage_visible(slot, ChainStage::PostEq);
        let above = above_advance(
            rows_above(
                double_on,
                pitch_on,
                comp_input,
                pre_eq_on,
                gate_pre,
                pre.len(),
                nam_empty,
            ),
            gap,
        );
        let tail = tail_advance(
            rows_tail(post.len(), comp_output, gate_post, cab_on, post_eq_on),
            gap,
        );
        // The group the effects scroll in holds the compressor row too when
        // it sits after them.
        let group_rows = count + usize::from(comp_after_effects);
        let fit = chain_fit(above, tail, gap, height, group_rows);
        let follow = match (self.chrome.follow_stage, open) {
            (true, Some(Sheet::Effect { path, index })) if path == slot => {
                visible.iter().position(|&visible| visible == index)
            }
            _ => None,
        };

        let mut lay = |ui: &mut egui::Ui, effects: EffectRows| {
            let start = ui.cursor().top();
            if double_on {
                self.builtin_row(
                    ui,
                    slot,
                    ChainStage::Double,
                    "Double",
                    None,
                    ChainMark::Label(&double_text),
                    false,
                    None,
                    show_curve,
                    rate,
                );
            }
            if pitch_on {
                self.builtin_row(
                    ui,
                    slot,
                    ChainStage::Pitch,
                    "Pitch",
                    None,
                    ChainMark::Label(&pitch_text),
                    false,
                    None,
                    show_curve,
                    rate,
                );
            }
            if comp_input {
                self.builtin_row(
                    ui,
                    slot,
                    ChainStage::Comp,
                    "Comp",
                    None,
                    ChainMark::Label(&comp_text),
                    false,
                    None,
                    show_curve,
                    rate,
                );
            }
            if pre_eq_on {
                self.builtin_row(
                    ui,
                    slot,
                    ChainStage::PreEq,
                    "Pre EQ",
                    None,
                    ChainMark::Eq(&mix.eqs[0]),
                    false,
                    None,
                    show_curve,
                    rate,
                );
            }
            if gate_pre {
                self.builtin_row(
                    ui,
                    slot,
                    ChainStage::Gate,
                    "Gate",
                    None,
                    ChainMark::Threshold(&gate_text),
                    false,
                    None,
                    show_curve,
                    rate,
                );
            }
            if nam_empty {
                // The stack's way in: the row opens the sheet's add view.
                self.builtin_row(
                    ui,
                    slot,
                    ChainStage::Nam(0),
                    "NAM",
                    None,
                    ChainMark::Label(&t!("common.off")),
                    false,
                    None,
                    show_curve,
                    rate,
                );
            }
            self.nam_rows(ui, slot, &pre, show_curve, rate, open, overloaded);

            let mut bypassed = mix.chain_bypass;
            let latency: u32 = views.iter().map(|view| view.latency).sum();
            let latency = if latency == 0 {
                String::new()
            } else {
                format_ms(latency as f32 * 1000.0 / rate as f32)
            };
            if effects_header(ui, count, &latency, &mut bypassed).changed()
                && self.select_path(slot)
            {
                self.set_chain_bypass(bypassed);
            }
            let used = ui.cursor().top() - start;
            debug_assert!(
                (used - above).abs() < 0.5,
                "rows above the effects measured {used}, estimated {above}"
            );

            self.effect_rows(
                ui,
                slot,
                effects,
                comp_after_effects.then_some(comp_text.as_str()),
                show_curve,
                rate,
                open,
            );

            let add = add_effect_row(ui, total < MAX_EFFECTS);
            if add.clicked() {
                self.open_effect_browser(slot, total);
            }
            self.nam_rows(ui, slot, &post, show_curve, rate, open, overloaded);
            if cab_on {
                self.builtin_row(
                    ui,
                    slot,
                    ChainStage::Cab,
                    "Cab",
                    cab_shown.as_deref(),
                    ChainMark::Label(&cab_mark),
                    cab_failed,
                    cab_reason.as_deref(),
                    show_curve,
                    rate,
                );
            }
            if comp_output {
                self.builtin_row(
                    ui,
                    slot,
                    ChainStage::Comp,
                    "Comp",
                    None,
                    ChainMark::Label(&comp_text),
                    false,
                    None,
                    show_curve,
                    rate,
                );
            }
            if gate_post {
                self.builtin_row(
                    ui,
                    slot,
                    ChainStage::Gate,
                    "Gate",
                    None,
                    ChainMark::Threshold(&gate_text),
                    false,
                    None,
                    show_curve,
                    rate,
                );
            }
            if post_eq_on {
                self.builtin_row(
                    ui,
                    slot,
                    ChainStage::PostEq,
                    "Post EQ",
                    None,
                    ChainMark::Eq(&mix.eqs[1]),
                    false,
                    None,
                    show_curve,
                    rate,
                );
            }
            if matches!(effects, EffectRows::Scroll(_)) {
                let end = ui.cursor().top() - start;
                debug_assert!(end <= height + 0.5, "chain used {end}, height {height}");
            }
        };

        match fit {
            ChainFit::Pinned { effects } => lay(ui, EffectRows::Scroll(effects)),
            ChainFit::Column => {
                let offset_id = egui::Id::unique(("console_chain_column_offset", slot));
                // The scroll is one item, so the gap after it counts toward
                // `height`.  Both stay inside it and the latency line keeps
                // the row the strip reserved.
                let viewport = (height - gap).max(0.0);
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt(("console_chain_column", slot))
                    .max_height(viewport)
                    .min_scrolled_height(0.0)
                    .auto_shrink([false, true]);
                if let Some(ordinal) = follow {
                    let offset: f32 = ui.data(|data| data.get_temp(offset_id)).unwrap_or(0.0);
                    let top = above + ordinal as f32 * (CHAIN_ROW_H + gap);
                    scroll = scroll.vertical_scroll_offset(offset_to_show(
                        top,
                        top + CHAIN_ROW_H,
                        offset,
                        viewport,
                    ));
                }
                let output = ui
                    .scope(|ui| {
                        let scroll_style = &mut ui.spacing_mut().scroll;
                        scroll_style.bar_width = 3.0;
                        scroll_style.floating = true;
                        scroll_style.floating_width = 3.0;
                        scroll_style.floating_allocated_width = 0.0;
                        scroll.show(ui, |ui| lay(ui, EffectRows::Inline))
                    })
                    .inner;
                ui.data_mut(|data| data.insert_temp(offset_id, output.state.clamped_offset().y));
                let below = rows_below(
                    output.content_size.y,
                    output.state.clamped_offset().y,
                    output.inner_rect.height(),
                );
                if below > 0 {
                    scroll_fade(ui, output.inner_rect, below, palette(ui.ctx()).strip);
                }
            }
        }
    }

    /// The heaviest block's mark turns to the warning colour while the DSP
    /// alarm is an error.
    #[allow(clippy::too_many_arguments)]
    fn nam_rows(
        &mut self,
        ui: &mut egui::Ui,
        slot: usize,
        rows: &[NamRow],
        show_curve: bool,
        rate: u32,
        open: Option<Sheet>,
        overloaded: bool,
    ) {
        let heaviest = if overloaded {
            self.nam_heaviest(slot).first().map(|(index, _, _)| *index)
        } else {
            None
        };
        let mut moved = None;
        for row in rows {
            let stage = ChainStage::Nam(row.index);
            let on = self.stage_on(slot, stage);
            let selected = open
                == Some(Sheet::Nam {
                    path: slot,
                    index: row.index,
                });
            let response = chain_row(
                ui,
                &ChainRow {
                    name: "NAM",
                    shown: row.shown.as_deref(),
                    index: row.index,
                    on,
                    selected,
                    path_colour: self.chain_colour(ui, slot),
                    failed: row.failed,
                    fail_reason: row.reason.as_deref(),
                    paused: false,
                    mark: ChainMark::Label(&row.mark),
                    show_curve,
                    sample_rate: rate,
                    menu: crate::ui::widgets::RowMenu::Nam,
                    remove_armed: self
                        .confirm_armed(ConfirmAction::RemoveNamBlock(slot, row.index)),
                    warn: heaviest == Some(row.index),
                },
            );
            if let Some(drag) = response.dnd_hover_payload::<NamDrag>() {
                if drag.0 != row.index {
                    let y = if drag.0 < row.index {
                        response.rect.bottom() + 1.5
                    } else {
                        response.rect.top() - 1.5
                    };
                    ui.painter().hline(
                        response.rect.x_range(),
                        y,
                        Stroke::new(2.0, palette(ui.ctx()).accent),
                    );
                }
            }
            if let Some(drag) = response.dnd_release_payload::<NamDrag>() {
                if drag.0 != row.index {
                    moved = Some((drag.0, row.index));
                }
            }
            if chain_held(&response) {
                self.hold_confirm();
            }
            self.chain_row_event(slot, stage, chain_event(&response), on);
        }
        if egui::DragAndDrop::has_payload_of_type::<NamDrag>(ui.ctx()) {
            drag_edge_scroll(ui);
        }
        if let Some((from, to)) = moved {
            let index = self
                .move_nam_block(slot, from, to as isize - from as isize)
                .unwrap_or(from);
            self.open_sheet(Sheet::Nam { path: slot, index });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn builtin_row(
        &mut self,
        ui: &mut egui::Ui,
        slot: usize,
        stage: ChainStage,
        name: &str,
        shown: Option<&str>,
        mark: ChainMark<'_>,
        failed: bool,
        fail_reason: Option<&str>,
        show_curve: bool,
        rate: u32,
    ) {
        let on = self.stage_on(slot, stage);
        let selected = self.chrome.sheet == Some(Sheet::for_stage(slot, stage));
        let response = chain_row(
            ui,
            &ChainRow {
                name,
                shown,
                index: 0,
                on,
                selected,
                path_colour: self.chain_colour(ui, slot),
                failed,
                fail_reason,
                paused: false,
                mark,
                show_curve,
                sample_rate: rate,
                menu: match stage {
                    ChainStage::Double | ChainStage::Pitch => crate::ui::widgets::RowMenu::Switch,
                    // Only the empty stack's add row is drawn here.
                    ChainStage::Nam(_) => crate::ui::widgets::RowMenu::None,
                    _ => crate::ui::widgets::RowMenu::Builtin,
                },
                remove_armed: false,
                warn: false,
            },
        );
        if chain_held(&response) {
            self.hold_confirm();
        }
        self.chain_row_event(slot, stage, chain_event(&response), on);
    }

    #[allow(clippy::too_many_arguments)]
    fn effect_rows(
        &mut self,
        ui: &mut egui::Ui,
        slot: usize,
        mode: EffectRows,
        comp_after: Option<&str>,
        show_curve: bool,
        rate: u32,
        open: Option<Sheet>,
    ) {
        let views = self.engine_plugin_views(slot);
        let visible: Vec<usize> = views
            .iter()
            .enumerate()
            .filter(|(_, view)| !self.hide_disabled || !view.bypass)
            .map(|(index, _)| index)
            .collect();
        let count = visible.len();
        let rows = count + usize::from(comp_after.is_some());
        if rows == 0 {
            return;
        }
        let colours = palette(ui.ctx());
        let path_colour = self.chain_colour(ui, slot);
        let follow_stage = self.chrome.follow_stage;
        let mut events = Vec::new();
        let mut moved = None;
        {
            let mut paint = |ui: &mut egui::Ui| {
                for &index in &visible {
                    let view = &views[index];
                    let latency = if view.latency == 0 {
                        String::new()
                    } else {
                        format_ms(view.latency as f32 * 1000.0 / rate as f32)
                    };
                    let response = chain_row(
                        ui,
                        &ChainRow {
                            name: &view.name,
                            shown: None,
                            index,
                            on: !view.bypass,
                            selected: open == Some(Sheet::Effect { path: slot, index }),
                            path_colour,
                            failed: view.error.is_some(),
                            fail_reason: view.error.as_deref(),
                            paused: view.paused,
                            mark: ChainMark::Latency(&latency),
                            show_curve,
                            sample_rate: rate,
                            menu: crate::ui::widgets::RowMenu::Effect,
                            remove_armed: self
                                .confirm_armed(ConfirmAction::RemoveEffect(slot, index)),
                            warn: false,
                        },
                    );
                    if let Some(drag) = response.dnd_hover_payload::<EffectDrag>() {
                        if drag.0 != index {
                            let y = if drag.0 < index {
                                response.rect.bottom() + 1.5
                            } else {
                                response.rect.top() - 1.5
                            };
                            ui.painter().hline(
                                response.rect.x_range(),
                                y,
                                Stroke::new(2.0, colours.accent),
                            );
                        }
                    }
                    if let Some(drag) = response.dnd_release_payload::<EffectDrag>() {
                        if drag.0 != index {
                            moved = Some((drag.0, index));
                        }
                    }
                    if chain_held(&response) {
                        self.hold_confirm();
                    }
                    if let Some(event) = chain_event(&response) {
                        events.push((index, event, !view.bypass));
                    }
                }
                if let Some(text) = comp_after {
                    self.builtin_row(
                        ui,
                        slot,
                        ChainStage::Comp,
                        "Comp",
                        None,
                        ChainMark::Label(text),
                        false,
                        None,
                        show_curve,
                        rate,
                    );
                }
                if egui::DragAndDrop::has_payload_of_type::<EffectDrag>(ui.ctx()) {
                    drag_edge_scroll(ui);
                }
            };
            if let EffectRows::Scroll(height) = mode {
                let content = rows as f32 * ROW_PITCH;
                let viewport = content.min(height);
                let offset_id = egui::Id::unique(("console_chain_offset", slot));
                let offset: f32 = ui.data(|data| data.get_temp(offset_id)).unwrap_or(0.0);
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt(("console_chain", slot))
                    .max_height(viewport)
                    // egui's default minimum is 64, taller than one row, so a
                    // short group would push the tail out of the strip.
                    .min_scrolled_height(0.0)
                    .auto_shrink([false, true]);
                if follow_stage {
                    let ordinal = match open {
                        Some(Sheet::Effect { path, index }) if path == slot => {
                            visible.iter().position(|&visible| visible == index)
                        }
                        // The compressor after the effects is the last row in
                        // this group.
                        Some(Sheet::Compressor { path })
                            if path == slot && comp_after.is_some() =>
                        {
                            Some(visible.len())
                        }
                        _ => None,
                    };
                    if let Some(ordinal) = ordinal {
                        let top = ordinal as f32 * ROW_PITCH;
                        scroll = scroll.vertical_scroll_offset(offset_to_show(
                            top,
                            top + CHAIN_ROW_H,
                            offset,
                            viewport,
                        ));
                    }
                }
                let output = ui
                    .scope(|ui| {
                        let scroll_style = &mut ui.spacing_mut().scroll;
                        scroll_style.bar_width = 3.0;
                        scroll_style.floating = true;
                        scroll_style.floating_width = 3.0;
                        scroll_style.floating_allocated_width = 0.0;
                        scroll.show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            paint(ui);
                        })
                    })
                    .inner;
                ui.data_mut(|data| data.insert_temp(offset_id, output.state.clamped_offset().y));
                let below = rows_below(
                    output.content_size.y,
                    output.state.clamped_offset().y,
                    output.inner_rect.height(),
                );
                if below > 0 {
                    scroll_fade(ui, output.inner_rect, below, palette(ui.ctx()).strip);
                }
            } else {
                paint(ui);
            }
        }
        for (index, event, on) in events {
            self.chain_row_event(slot, ChainStage::Effect(index), Some(event), on);
        }
        if let Some((from, to)) = moved {
            self.move_effect(slot, from, to as isize - from as isize);
        }
    }

    pub(crate) fn chain_row_event(
        &mut self,
        slot: usize,
        stage: ChainStage,
        event: Option<ChainEvent>,
        on: bool,
    ) {
        let Some(event) = event else {
            return;
        };
        match (event, stage) {
            (ChainEvent::Select, _) => self.open_sheet(Sheet::for_stage(slot, stage)),
            (ChainEvent::Bypass, _) => self.set_stage_on(slot, stage, !on),
            (ChainEvent::Open, ChainStage::Effect(index)) => self.open_effect(slot, index),
            (ChainEvent::Editor, ChainStage::Effect(index)) if self.select_path(slot) => {
                self.open_plugin_editor(index);
            }
            (ChainEvent::Controls, ChainStage::Effect(index)) => {
                self.open_sheet(Sheet::Effect { path: slot, index });
            }
            (ChainEvent::MoveUp, ChainStage::Effect(index)) => self.move_effect(slot, index, -1),
            (ChainEvent::MoveDown, ChainStage::Effect(index)) => self.move_effect(slot, index, 1),
            (ChainEvent::Remove, ChainStage::Effect(index)) => {
                let _ = self.request_remove_effect(slot, index);
            }
            (ChainEvent::MoveUp, ChainStage::Nam(index)) => {
                self.move_nam_block(slot, index, -1);
            }
            (ChainEvent::MoveDown, ChainStage::Nam(index)) => {
                self.move_nam_block(slot, index, 1);
            }
            (ChainEvent::Remove, ChainStage::Nam(index)) => {
                let _ = self.request_remove_nam_block(slot, index);
            }
            (ChainEvent::Remove, stage) => self.set_path_presence(slot, stage, false),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;

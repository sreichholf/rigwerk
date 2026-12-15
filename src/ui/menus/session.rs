//! The session menu.  The live latency figure is only the open session
//! while it is not edited.

use eframe::egui;
use egui::{Align2, CornerRadius, FontId, Rect, RichText, Sense, Stroke, Vec2};

use crate::app::screen::{format_ms, ConfirmAction};
use crate::app::settings::rate_label;
use crate::app::RigWerkApp;
use crate::ui::theme::{
    control_face, font, palette, tune_ghost_visuals, with_alpha, Face, TypeRole,
};
use crate::ui::widgets::{fit_text, palette_focus, row_info, OutlineButton, TextField};

/// Allocated height of one row, including the gap under it.
pub(crate) const SESSION_ROW_H: f32 = 72.0;
const ROW_GAP: f32 = 4.0;
pub(crate) const SESSION_FILTER_FROM: usize = 8;
pub(crate) const SESSION_SCROLL_AFTER: usize = 12;

fn load_warning() -> String {
    t!("menus.session.load_warning").to_string()
}

pub(crate) fn session_list_shows_filter(saved: usize) -> bool {
    saved >= SESSION_FILTER_FROM
}

/// Fewer rows are not placed in a scroll area.
pub(crate) fn session_list_scroll_height(rows: usize) -> Option<f32> {
    (rows > SESSION_SCROLL_AFTER).then_some(SESSION_ROW_H * SESSION_SCROLL_AFTER as f32)
}

/// A blank filter matches all.
pub(crate) fn session_matches_filter(name: &str, filter: &str) -> bool {
    let filter = filter.trim();
    filter.is_empty() || name.to_lowercase().contains(&filter.to_lowercase())
}

pub(crate) fn session_devices(input: &str, output: &str) -> String {
    match (input.is_empty(), output.is_empty()) {
        (false, false) => format!("{input} → {output}"),
        (false, true) => input.to_owned(),
        (true, false) => output.to_owned(),
        (true, true) => String::new(),
    }
}

pub(crate) fn session_rate_text(rate: u32, output_rate: u32) -> String {
    if output_rate != 0 && output_rate != rate {
        let full = rate_label(rate);
        let head = full.trim_end_matches(" kHz");
        format!("{head} → {}", rate_label(output_rate))
    } else {
        rate_label(rate)
    }
}

pub(crate) fn session_buffer_text(buffer: usize, output_buffer: usize) -> String {
    if output_buffer == 0 || output_buffer == buffer {
        format!("{buffer} smp")
    } else {
        format!("{buffer} / {output_buffer} smp")
    }
}

pub(crate) fn session_latency_text(ms: f32) -> String {
    format!("≈ {}", format_ms(ms))
}

pub(crate) fn session_facts(
    rate: u32,
    output_rate: u32,
    buffer: usize,
    output_buffer: usize,
    latency_ms: f32,
) -> String {
    format!(
        "{} · {} · {}",
        session_rate_text(rate, output_rate),
        session_buffer_text(buffer, output_buffer),
        session_latency_text(latency_ms)
    )
}

/// `bridge_buffer_ms` is added only when both rates are non-zero and differ.
/// A zero output rate or buffer follows the input.
pub(crate) fn buffers_only_ms(
    rate: u32,
    buffer: usize,
    output_rate: u32,
    output_buffer: usize,
    bridge_buffer_ms: f32,
) -> f32 {
    let input_rate = rate.max(1);
    let playback_rate = if output_rate == 0 {
        input_rate
    } else {
        output_rate.max(1)
    };
    let playback_buffer = if output_buffer == 0 {
        buffer
    } else {
        output_buffer
    };
    let input_ms = buffer as f32 / input_rate as f32 * 1000.0;
    let output_ms = playback_buffer as f32 / playback_rate as f32 * 1000.0;
    let bridge = if rate != 0 && output_rate != 0 && rate != output_rate {
        bridge_buffer_ms
    } else {
        0.0
    };
    input_ms + output_ms + bridge
}

pub(crate) fn session_detail(devices: &str, confirm: bool) -> String {
    if confirm {
        format!("{devices}\n{}", load_warning())
    } else {
        devices.to_owned()
    }
}

/// Which confirm a row is armed for.  A load and a delete can both be
/// waiting on the same row.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RowConfirm {
    pub(crate) delete: bool,
    pub(crate) load: bool,
}

/// A second line carries the load warning while that load needs a confirm.
/// `live_estimate` selects the clock-output hover; otherwise the hover says
/// the figure is buffers only.
pub(crate) fn session_row(
    ui: &mut egui::Ui,
    name: &str,
    detail: &str,
    facts: &str,
    selected: bool,
    confirm: RowConfirm,
    live_estimate: bool,
) -> (SessionAction, bool) {
    let (devices, warning) = if confirm.load {
        detail.split_once('\n').unwrap_or((detail, ""))
    } else {
        (detail, "")
    };
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, SESSION_ROW_H), Sense::click());
    let card = Rect::from_min_size(rect.min, Vec2::new(rect.width(), rect.height() - ROW_GAP));
    // Registered after the row, so a click here is delete and not load.
    let delete_label = if confirm.delete {
        t!("menus.session.delete_confirm").to_string()
    } else {
        t!("menus.session.delete").to_string()
    };
    let delete_font = font(Face::Sans, TypeRole::Secondary);
    let delete_w = measure(ui, &delete_label, &delete_font) + 16.0;
    let delete_rect = Rect::from_min_size(
        egui::pos2(card.right() - 8.0 - delete_w, card.top() + 8.0),
        Vec2::new(delete_w, 24.0),
    );
    let delete = ui.interact(delete_rect, response.id.with("delete"), Sense::click());

    let colours = palette(ui.ctx());
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    // At rest the card border is the quiet `line`, one step under a control.
    let (fill, border, _) = if !selected && !hovered && !pressed {
        (colours.slot, colours.line, colours.text)
    } else {
        control_face(
            colours,
            selected,
            hovered,
            pressed,
            colours.slot,
            colours.text,
        )
    };
    let stroke = Stroke::new(1.0, border);
    let painter = ui.painter();
    painter.rect_filled(card, CornerRadius::same(4), fill);
    painter.rect_stroke(
        card,
        CornerRadius::same(4),
        stroke,
        egui::StrokeKind::Inside,
    );

    let name_font = font(Face::Sans, TypeRole::Body);
    let secondary = font(Face::Sans, TypeRole::Secondary);
    let facts_font = font(Face::Mono, TypeRole::Secondary);
    let name_y = card.top() + 20.0;
    let devices_y = card.top() + 44.0;
    let facts_y = card.top() + 58.0;
    let left = card.left() + 8.0;
    let right = card.right() - 8.0;
    let name_shown = fit_text(
        ui,
        name,
        &name_font,
        (delete_rect.left() - 8.0 - left).max(8.0),
    );
    painter.text(
        egui::pos2(left, name_y),
        Align2::LEFT_CENTER,
        name_shown,
        name_font,
        colours.text,
    );
    let warn_w = if warning.is_empty() {
        0.0
    } else {
        measure(ui, warning, &secondary) + 8.0
    };
    if !devices.is_empty() {
        let shown = fit_text(ui, devices, &secondary, (right - warn_w - left).max(8.0));
        painter.text(
            egui::pos2(left, devices_y),
            Align2::LEFT_CENTER,
            shown,
            secondary.clone(),
            colours.text2,
        );
    }
    if !warning.is_empty() {
        let (pos, align) = if devices.is_empty() {
            (egui::pos2(left, devices_y), Align2::LEFT_CENTER)
        } else {
            (egui::pos2(right, devices_y), Align2::RIGHT_CENTER)
        };
        painter.text(pos, align, warning, secondary, colours.error_text);
    }
    let facts_shown = fit_text(ui, facts, &facts_font, (right - left).max(8.0));
    painter.text(
        egui::pos2(left, facts_y),
        Align2::LEFT_CENTER,
        facts_shown,
        facts_font,
        colours.text2,
    );

    // Confirm stays the error wash.  An unconfirmed delete is the clear
    // face, so hover is the accent border.
    let (delete_fill, delete_stroke, delete_ink) = if confirm.delete {
        (
            with_alpha(colours.error, 48),
            Stroke::new(1.0, colours.error),
            colours.error_text,
        )
    } else {
        let (fill, border, ink) = control_face(
            colours,
            false,
            delete.hovered(),
            delete.is_pointer_button_down_on(),
            egui::Color32::TRANSPARENT,
            colours.text,
        );
        (fill, Stroke::new(1.0, border), ink)
    };
    painter.rect_filled(delete_rect, CornerRadius::same(4), delete_fill);
    painter.rect_stroke(
        delete_rect,
        CornerRadius::same(4),
        delete_stroke,
        egui::StrokeKind::Inside,
    );
    painter.text(
        delete_rect.center(),
        Align2::CENTER_CENTER,
        &delete_label,
        delete_font,
        delete_ink,
    );

    row_info(
        &response,
        egui::Role::Button,
        ui.is_enabled(),
        name,
        Some(selected),
        Some(row_value(devices, warning, facts)),
    );
    row_info(
        &delete,
        egui::Role::Button,
        ui.is_enabled(),
        delete_label,
        None,
        None,
    );
    let response = if delete.hovered() {
        response
    } else {
        response.on_hover_text(if live_estimate {
            t!("menus.session.live_hover").to_string()
        } else {
            t!("menus.session.buffers_hover").to_string()
        })
    };
    let delete = delete.on_hover_text(if confirm.delete {
        t!("menus.session.delete_hover_final").to_string()
    } else {
        t!("menus.session.delete_hover").to_string()
    });
    palette_focus(ui, &response, card);
    palette_focus(ui, &delete, delete_rect);
    // A confirming control keeps its confirm through its own press, so the
    // release can still take it.
    let pressed = ui.input(|i| i.pointer.any_pressed());
    let held = pressed
        && ((confirm.delete && delete.contains_pointer())
            || (confirm.load && response.contains_pointer() && !delete.contains_pointer()));
    let action = if delete.clicked() {
        SessionAction::Delete
    } else if response.clicked() {
        SessionAction::Load
    } else {
        SessionAction::None
    };
    (action, held)
}

fn row_value(devices: &str, warning: &str, facts: &str) -> String {
    let mut lines = Vec::new();
    if !devices.is_empty() {
        lines.push(devices);
    }
    if !warning.is_empty() {
        lines.push(warning);
    }
    if !facts.is_empty() {
        lines.push(facts);
    }
    lines.join("\n")
}

fn measure(ui: &egui::Ui, text: &str, font_id: &FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font_id.clone(), palette(ui.ctx()).text)
        .size()
        .x
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SessionAction {
    None,
    Load,
    Delete,
}

impl RigWerkApp {
    /// The session button's label: the name it shows when it has none, and
    /// the edited mark when that is needed.
    pub(crate) fn session_label(&self) -> String {
        let name = if self.session_name.trim().is_empty() {
            t!("common.untitled_session").to_string()
        } else {
            self.session_name.clone()
        };
        if self.session_edited() {
            format!("{name} · {}", t!("menus.session.edited"))
        } else {
            name
        }
    }

    /// `max_width` caps the button.  A name that does not fit ends in "…".
    pub(crate) fn session_button(&mut self, ui: &mut egui::Ui, max_width: f32) {
        let colours = palette(ui.ctx());
        let label = self.session_label();
        let label_font = font(Face::Sans, TypeRole::Control);
        let pad = ui.spacing().button_padding.x * 2.0;
        let shown = fit_text(ui, &label, &label_font, (max_width - pad).max(0.0));
        let button = ui
            .scope(|ui| {
                tune_ghost_visuals(ui);
                ui.add(
                    egui::Button::new(RichText::new(shown).font(label_font).color(colours.text))
                        .corner_radius(CornerRadius::same(4))
                        .min_size(Vec2::new(32.0, 32.0))
                        .frame_when_inactive(false),
                )
            })
            .inner;
        let popup_id = egui::Popup::default_response_id(&button);
        if self.chrome.open_session_menu {
            egui::Popup::open_id(ui.ctx(), popup_id);
        }
        let mut action = None;
        egui::Popup::menu(&button)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_min_width(360.0);
                action = self.session_menu(ui);
            });
        if !egui::Popup::is_id_open(ui.ctx(), popup_id) {
            self.chrome.session_draft = None;
        }
        if let Some((index, choice)) = action {
            self.apply_session_action(index, choice);
        }
    }

    fn session_menu(&mut self, ui: &mut egui::Ui) -> Option<(usize, SessionAction)> {
        menu_corners(ui);
        ui.horizontal_wrapped(|ui| {
            let save = t!("menus.session.save");
            if OutlineButton::new(&save)
                .show(ui)
                .on_hover_text(t!("menus.session.save_hover").to_string())
                .clicked()
            {
                self.save_session();
            }
            let save_as = t!("menus.session.save_as");
            if OutlineButton::new(&save_as)
                .show(ui)
                .on_hover_text(t!("menus.session.save_as_hover").to_string())
                .clicked()
            {
                self.chrome.session_draft = Some(crate::app::screen::SessionDraft::SaveAs(
                    self.unused_session_name(&self.session_name),
                ));
            }
            let rename = t!("common.rename");
            if OutlineButton::new(&rename)
                .show(ui)
                .on_hover_text(t!("menus.session.rename_hover").to_string())
                .clicked()
            {
                self.chrome.session_draft = Some(crate::app::screen::SessionDraft::Rename(
                    self.session_name.clone(),
                ));
            }
            let start_new = t!("menus.session.start_new");
            if OutlineButton::new(&start_new)
                .show(ui)
                .on_hover_text(t!("menus.session.start_new_hover").to_string())
                .clicked()
            {
                self.start_new_session();
                self.chrome.session_draft = None;
            }
        });
        if let Some(draft) = self.chrome.session_draft.clone() {
            let mut text = match &draft {
                crate::app::screen::SessionDraft::SaveAs(text)
                | crate::app::screen::SessionDraft::Rename(text) => text.clone(),
            };
            if matches!(&draft, crate::app::screen::SessionDraft::SaveAs(_)) {
                let current = self.session_name.trim();
                if text.trim().eq_ignore_ascii_case(current)
                    && self.session_named(current).is_some()
                {
                    text = self.unused_session_name(current);
                }
            }
            let name_label = t!("menus.session.name");
            let response = TextField::new(&mut text, &name_label)
                .hint(&name_label)
                .width(280.0)
                .show(ui);
            if self.chrome.open_session_menu {
                response.request_focus();
                self.chrome.open_session_menu = false;
            }
            let enter =
                response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            self.chrome.session_draft = Some(match draft {
                crate::app::screen::SessionDraft::SaveAs(_) => {
                    crate::app::screen::SessionDraft::SaveAs(text.clone())
                }
                crate::app::screen::SessionDraft::Rename(_) => {
                    crate::app::screen::SessionDraft::Rename(text.clone())
                }
            });
            if enter {
                let saved = match self.chrome.session_draft.clone() {
                    Some(crate::app::screen::SessionDraft::SaveAs(name)) => {
                        self.save_session_as(&name)
                    }
                    Some(crate::app::screen::SessionDraft::Rename(name)) => {
                        self.rename_session(&name)
                    }
                    None => true,
                };
                if saved {
                    self.chrome.session_draft = None;
                } else {
                    // A refused name stays in the field for another try.
                    response.request_focus();
                }
            }
        }
        if self.sessions.is_empty() {
            let colours = palette(ui.ctx());
            ui.label(
                RichText::new(t!("menus.session.none"))
                    .font(font(Face::Sans, TypeRole::Body))
                    .color(colours.text2),
            );
            return None;
        }
        let filter = if session_list_shows_filter(self.sessions.len()) {
            session_filter(ui)
        } else {
            String::new()
        };
        let live_index = if self.session_edited() {
            None
        } else {
            self.session_named(&self.session_name)
        };
        let live_ms = self.heard_estimate().total_ms;
        let shown: Vec<(usize, String, String, String, bool)> = self
            .sessions
            .iter()
            .enumerate()
            .filter(|(_, session)| session_matches_filter(&session.name, &filter))
            .map(|(index, session)| {
                let live = Some(index) == live_index;
                let ms = if live {
                    live_ms
                } else {
                    buffers_only_ms(
                        session.rate,
                        session.buffer,
                        session.output_rate,
                        session.output_buffer,
                        session.bridge_buffer_ms,
                    )
                };
                (
                    index,
                    session.name.clone(),
                    session_devices(&session.input, &session.output),
                    session_facts(
                        session.rate,
                        session.output_rate,
                        session.buffer,
                        session.output_buffer,
                        ms,
                    ),
                    live,
                )
            })
            .collect();
        let mut chosen = None;
        let mut paint_rows = |ui: &mut egui::Ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (index, name, devices, facts, live) in &shown {
                    let load = ConfirmAction::LoadSession(*index);
                    let confirm_load = self.confirm_armed(load);
                    let detail = session_detail(devices, confirm_load);
                    let (action, held) = session_row(
                        ui,
                        name,
                        &detail,
                        facts,
                        Some(*index) == self.selected_session,
                        RowConfirm {
                            delete: self.confirm_armed(ConfirmAction::DeleteSession(*index)),
                            load: confirm_load,
                        },
                        *live,
                    );
                    if held {
                        self.hold_confirm();
                    }
                    if action != SessionAction::None {
                        chosen = Some((*index, action));
                    }
                }
            });
        };
        if let Some(height) = session_list_scroll_height(shown.len()) {
            egui::ScrollArea::vertical()
                .id_salt("saved-sessions")
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| paint_rows(ui));
        } else {
            paint_rows(ui);
        }
        chosen
    }

    fn apply_session_action(&mut self, index: usize, action: SessionAction) {
        match action {
            SessionAction::None => {}
            SessionAction::Load => {
                let load = ConfirmAction::LoadSession(index);
                if self.session_edited() && !self.take_confirm(load) {
                    self.arm_confirm(load);
                } else {
                    self.apply_session(index);
                    self.cancel_confirm();
                    self.chrome.session_draft = None;
                }
            }
            SessionAction::Delete => {
                let delete = ConfirmAction::DeleteSession(index);
                if self.take_confirm(delete) {
                    self.delete_session(index);
                } else {
                    self.arm_confirm(delete);
                }
            }
        }
    }
}

fn menu_corners(ui: &mut egui::Ui) {
    let widgets = &mut ui.visuals_mut().widgets;
    for widget in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(4);
    }
}

fn session_filter(ui: &mut egui::Ui) -> String {
    let id = egui::Id::unique("session-menu-filter");
    let mut text = ui
        .ctx()
        .data(|data| data.get_temp::<String>(id))
        .unwrap_or_default();
    let filter = t!("menus.session.filter");
    TextField::new(&mut text, &filter).hint(&filter).show(ui);
    ui.ctx().data_mut(|data| data.insert_temp(id, text.clone()));
    text
}

#[cfg(test)]
mod tests;

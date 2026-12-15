//! One chain row.  A switched row is on or off, not bypassed, but the event
//! is still [`ChainEvent::Bypass`].  Moving an effect closes its open editor.

use std::borrow::Cow;

use eframe::egui;
use egui::{CornerRadius, Rect, Sense, Stroke, Vec2};

use crate::ui::fonts::Face;
use crate::ui::theme::{
    dash_colour, font, led_colour, palette, row_fill, tune_ghost_visuals, with_alpha, TypeRole,
};
use crate::ui::widgets::{
    clickable_surface, disabled_reason, fit_text, palette_focus, row_info, text_width,
};
use rigwerk_audio::EqSettings;

/// Row height, fixed so a chain can scroll by rows.
pub(crate) const CHAIN_ROW_H: f32 = 28.0;
const MENU_MIN_W: f32 = 160.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChainEvent {
    Select,
    Bypass,
    /// Double-click an effect: its editor or its controls.
    Open,
    Editor,
    Controls,
    MoveUp,
    MoveDown,
    Remove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EffectDrag(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NamDrag(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowMenu {
    Builtin,
    /// A built-in stage that is on or off, out of the chain when off: the
    /// double and the pitch shifter.
    Switch,
    Effect,
    Nam,
    /// The empty NAM stack's add row: nothing to bypass or remove.
    None,
}

#[derive(Clone, Copy)]
pub(crate) enum ChainMark<'a> {
    Eq(&'a EqSettings),
    Threshold(&'a str),
    /// Effect latency, already formatted.  An empty string draws nothing.
    Latency(&'a str),
    /// A built-in row's text, drawn like the threshold.  Not an effect:
    /// the row does not drag.
    Label(&'a str),
}

pub(crate) struct ChainRow<'a> {
    /// What screen readers call the row, and what it shows unless `shown`
    /// says otherwise.
    pub name: &'a str,
    /// Text drawn in place of the name: a NAM row shows its capture.
    /// Screen readers get it as the description, and hover shows it whole.
    pub shown: Option<&'a str>,
    pub index: usize,
    pub on: bool,
    pub selected: bool,
    /// The path's identity colour, for the selected row.  `None` keeps the
    /// global accent, as the tests and a colourless caller use.
    pub path_colour: Option<egui::Color32>,
    pub failed: bool,
    pub fail_reason: Option<&'a str>,
    pub paused: bool,
    pub mark: ChainMark<'a>,
    /// Density steps that drop the mini curve set this false.
    pub show_curve: bool,
    pub sample_rate: u32,
    pub menu: RowMenu,
    /// The row's remove item is already armed for its second click.
    pub remove_armed: bool,
    /// Draws the mark in the warning colour (an overloaded block).
    pub warn: bool,
}

impl ChainRow<'_> {
    fn effect(&self) -> bool {
        matches!(self.menu, RowMenu::Effect)
    }

    fn switched(&self) -> bool {
        matches!(self.menu, RowMenu::Switch)
    }

    fn movable(&self) -> bool {
        matches!(self.menu, RowMenu::Effect | RowMenu::Nam)
    }
}

/// The row, and what it did.  Read the event with [`chain_event`] as well
/// as the [`egui::Response`] this returns: the LED, the menu and the arrow
/// keys are not a plain click.
pub(crate) fn chain_row(ui: &mut egui::Ui, row: &ChainRow<'_>) -> egui::Response {
    let width = {
        let available = ui.available_width();
        if available.is_finite() {
            available.max(80.0)
        } else {
            180.0
        }
    };
    let sense = if row.movable() {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    // Before allocation: Enter on a focused clickable row is also a click.
    let open_editor = row.effect() && ctrl_enter(ui);
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(width, CHAIN_ROW_H), sense);
    if response.dragged() {
        response = response.on_hover_and_drag_cursor(egui::CursorIcon::Grabbing);
    }
    let led = Rect::from_center_size(
        egui::pos2(rect.left() + 14.0, rect.center().y),
        Vec2::splat(14.0),
    );
    let (led_name, led_toggled) = if row.switched() {
        (t!("common.name_on", name = row.name).into_owned(), row.on)
    } else {
        (
            t!("common.bypass_name", name = row.name).into_owned(),
            !row.on,
        )
    };
    paint(
        ui,
        row,
        rect,
        led,
        ui.rect_contains_pointer(rect),
        ui.rect_contains_pointer(led),
    );
    if row.effect() {
        let grip = Rect::from_min_size(rect.left_top(), Vec2::new(6.0, rect.height()));
        let _ = ui
            .interact(grip, response.id.with("grip"), Sense::hover())
            .on_hover_text(t!("widgets.chain.drag_hover"));
    }
    let enabled = ui.is_enabled();
    // A child UI keeps the LED's allocation from pulling the row's cursor
    // back up to the LED.
    let mut led_ui = ui.new_child(egui::UiBuilder::new().max_rect(led));
    let led_response = clickable_surface(
        &mut led_ui,
        led,
        egui::Role::Button,
        enabled,
        led_name,
        Some(led_toggled),
        None,
    );

    let mut event = None;
    let pointer = response
        .interact_pointer_pos()
        .or(led_response.interact_pointer_pos());
    let on_led = pointer.is_some_and(|pos| led.contains(pos));
    if open_editor {
        event = Some(ChainEvent::Editor);
    } else if led_response.clicked() || (response.clicked() && on_led) {
        event = Some(ChainEvent::Bypass);
    } else if response.double_clicked() && row.effect() && !on_led {
        event = Some(ChainEvent::Open);
    } else if response.clicked() && !on_led {
        event = Some(ChainEvent::Select);
    }
    if row.movable() {
        match row.menu {
            RowMenu::Effect => response.dnd_set_drag_payload(EffectDrag(row.index)),
            RowMenu::Nam => response.dnd_set_drag_payload(NamDrag(row.index)),
            RowMenu::Builtin | RowMenu::Switch | RowMenu::None => {}
        }
        event = event.or(arrows(ui, &response));
    }

    let remove_armed =
        matches!(row.menu, RowMenu::Effect | RowMenu::Nam).then_some(row.remove_armed);
    let held = row_menu(&response, row.menu, row.on, remove_armed, &mut event);
    store_held(ui, response.id, held);

    let value = if row.failed {
        t!("common.didn_t_load")
    } else if row.paused {
        t!("common.paused")
    } else if row.switched() {
        // A switched row shows its mark, such as a delay or a shift, which
        // must not read as "On".
        mark_text(row).unwrap_or_else(|| {
            if row.on {
                t!("common.on")
            } else {
                t!("common.off")
            }
        })
    } else if row.on {
        t!("common.on")
    } else {
        t!("common.bypassed")
    };
    row_info(
        &response,
        egui::Role::Button,
        ui.is_enabled(),
        row.name,
        Some(row.selected),
        Some(value.into_owned()),
    );
    if let (Some(shown), false) = (row.shown, row.failed) {
        // The text may be shortened; the whole of it is on hover.
        response = response.on_hover_text(shown);
        let shown = shown.to_owned();
        ui.ctx().accesskit_node_builder(response.id, |builder| {
            builder.set_description(shown);
        });
    }
    if let Some(reason) = row.fail_reason.filter(|_| row.failed) {
        response = response.on_hover_text(reason);
        let reason = reason.to_owned();
        ui.ctx().accesskit_node_builder(response.id, |builder| {
            builder.set_description(reason);
        });
    }
    store_event(ui, response.id, event);
    palette_focus(ui, &response, rect);
    response
}

pub(crate) fn chain_event(response: &egui::Response) -> Option<ChainEvent> {
    response.ctx.data(|data| data.get_temp(response.id))
}

/// Whether the row's armed remove control is under a press this frame.
pub(crate) fn chain_held(response: &egui::Response) -> bool {
    response
        .ctx
        .data(|data| data.get_temp(response.id.with("held")))
        .unwrap_or(false)
}

fn store_event(ui: &egui::Ui, id: egui::Id, event: Option<ChainEvent>) {
    ui.data_mut(|data| match event {
        Some(event) => {
            data.insert_temp(id, event);
        }
        None => data.remove::<ChainEvent>(id),
    });
}

fn store_held(ui: &egui::Ui, id: egui::Id, held: bool) {
    ui.data_mut(|data| data.insert_temp(id.with("held"), held));
}

/// Ctrl+Enter on the widget about to be allocated, and only while it has
/// focus.  The press is consumed so it is not also a click.
fn ctrl_enter(ui: &egui::Ui) -> bool {
    let id = ui.next_auto_id();
    let focused = ui.input(|input| input.focused) && ui.memory(|memory| memory.has_focus(id));
    focused && ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter))
}

/// The context menu a row kind offers, shared with the board's pedals.
/// A switch row reads *Turn on* / *Turn off*, not *Bypass*.
pub(crate) fn row_menu(
    response: &egui::Response,
    menu: RowMenu,
    on: bool,
    remove_armed: Option<bool>,
    event: &mut Option<ChainEvent>,
) -> bool {
    let remove_label = if remove_armed == Some(true) {
        t!("common.remove_click_again")
    } else {
        t!("common.remove")
    };
    let mut held = false;
    match menu {
        RowMenu::Effect => {
            show_context_menu(response, |ui| {
                held = effect_menu(
                    ui,
                    event,
                    &remove_label,
                    remove_armed != Some(false),
                    remove_armed == Some(true),
                );
            });
        }
        RowMenu::Nam => {
            show_context_menu(response, |ui| {
                held = nam_menu(
                    ui,
                    event,
                    &remove_label,
                    remove_armed != Some(false),
                    remove_armed == Some(true),
                );
            });
        }
        RowMenu::Builtin => {
            show_context_menu(response, |ui| {
                ui.set_min_width(MENU_MIN_W);
                for (label, item) in [
                    (t!("common.bypass"), ChainEvent::Bypass),
                    (remove_label, ChainEvent::Remove),
                ] {
                    if menu_item(ui, &label).clicked() {
                        *event = Some(item);
                        ui.close();
                    }
                }
            });
        }
        RowMenu::Switch => {
            show_context_menu(response, |ui| {
                ui.set_min_width(MENU_MIN_W);
                let switch = if on {
                    t!("widgets.chain.menu.turn_off")
                } else {
                    t!("widgets.chain.menu.turn_on")
                };
                for (label, item) in [
                    (switch, ChainEvent::Bypass),
                    (remove_label, ChainEvent::Remove),
                ] {
                    if menu_item(ui, &label).clicked() {
                        *event = Some(item);
                        ui.close();
                    }
                }
            });
        }
        RowMenu::None => {}
    }
    held
}

fn show_context_menu(response: &egui::Response, add: impl FnOnce(&mut egui::Ui)) {
    egui::Popup::context_menu(response)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(add);
}

/// Alt+↑ / Alt+↓ on a focused row.  The focus lock is what keeps the
/// surrounding scroll area from taking them.
pub(crate) fn arrows(ui: &egui::Ui, response: &egui::Response) -> Option<ChainEvent> {
    if !response.has_focus() {
        return None;
    }
    ui.memory_mut(|memory| {
        memory.set_focus_lock_filter(
            response.id,
            egui::EventFilter {
                vertical_arrows: true,
                ..Default::default()
            },
        );
    });
    ui.input(|input| {
        if !input.modifiers.alt {
            return None;
        }
        if input.key_pressed(egui::Key::ArrowUp) {
            Some(ChainEvent::MoveUp)
        } else if input.key_pressed(egui::Key::ArrowDown) {
            Some(ChainEvent::MoveDown)
        } else {
            None
        }
    })
}

fn nam_menu(
    ui: &mut egui::Ui,
    event: &mut Option<ChainEvent>,
    remove_label: &str,
    close_remove: bool,
    remove_armed: bool,
) -> bool {
    menu_items(
        ui,
        event,
        remove_label,
        close_remove,
        remove_armed,
        &[
            (t!("common.bypass"), ChainEvent::Bypass),
            (t!("widgets.chain.menu.move_up"), ChainEvent::MoveUp),
            (t!("widgets.chain.menu.move_down"), ChainEvent::MoveDown),
            (t!("common.remove"), ChainEvent::Remove),
        ],
    )
}

fn effect_menu(
    ui: &mut egui::Ui,
    event: &mut Option<ChainEvent>,
    remove_label: &str,
    close_remove: bool,
    remove_armed: bool,
) -> bool {
    menu_items(
        ui,
        event,
        remove_label,
        close_remove,
        remove_armed,
        &[
            (t!("common.editor"), ChainEvent::Editor),
            (t!("common.controls"), ChainEvent::Controls),
            (t!("common.bypass"), ChainEvent::Bypass),
            (t!("widgets.chain.menu.move_up"), ChainEvent::MoveUp),
            (t!("widgets.chain.menu.move_down"), ChainEvent::MoveDown),
            (t!("common.remove"), ChainEvent::Remove),
        ],
    )
}

fn menu_items(
    ui: &mut egui::Ui,
    event: &mut Option<ChainEvent>,
    remove_label: &str,
    close_remove: bool,
    remove_armed: bool,
    items: &[(std::borrow::Cow<'_, str>, ChainEvent)],
) -> bool {
    ui.set_min_width(MENU_MIN_W);
    let pressed = ui.input(|input| input.pointer.any_pressed());
    let mut held = false;
    for (label, item) in items {
        let label = if *item == ChainEvent::Remove {
            remove_label
        } else {
            label
        };
        let response = menu_item(ui, label);
        if remove_armed && *item == ChainEvent::Remove && pressed && response.contains_pointer() {
            held = true;
        }
        if response.clicked() {
            *event = Some(*item);
            if *item != ChainEvent::Remove || close_remove {
                ui.close();
            }
        }
    }
    held
}

fn menu_item(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let colours = palette(ui.ctx());
    // `frame(false)` drops the hover frame along with the rest frame.
    ui.scope(|ui| {
        tune_ghost_visuals(ui);
        ui.add(
            egui::Button::new(
                egui::RichText::new(label)
                    .font(font(Face::Sans, TypeRole::Body))
                    .color(colours.text),
            )
            .frame_when_inactive(false),
        )
    })
    .inner
}

fn paint(
    ui: &egui::Ui,
    row: &ChainRow<'_>,
    rect: Rect,
    led: Rect,
    hovered: bool,
    led_hovered: bool,
) {
    let colours = palette(ui.ctx());
    let selected_colour = row.path_colour.unwrap_or(colours.accent);
    let painter = ui.painter();
    // Hover only lifts an unselected row.  A selected row keeps its path wash.
    let fill = if row.selected {
        with_alpha(selected_colour, 40)
    } else {
        row_fill(colours, false, hovered)
    };
    painter.rect_filled(rect, CornerRadius::same(3), fill);
    if row.selected {
        painter.rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.5, selected_colour),
            egui::StrokeKind::Inside,
        );
    }
    let led_centre = led.center();
    // A failed load stays the error colour.  `led_colour` has no failure case.
    if row.failed {
        painter.circle_stroke(led_centre, 3.5, Stroke::new(1.5, colours.error));
    } else if row.on {
        painter.circle_filled(led_centre, 4.0, led_colour(colours, true, led_hovered));
    } else {
        painter.circle_stroke(
            led_centre,
            3.5,
            Stroke::new(1.5, led_colour(colours, false, led_hovered)),
        );
    }
    let mut x = led.right() + 6.0;
    if row.failed {
        paint_failed_icon(painter, egui::pos2(x + 6.0, rect.center().y), colours.error);
        x += 16.0;
    }
    let name_colour = if row.failed {
        colours.error_text
    } else {
        colours.text
    };
    let name_font = font(Face::Sans, TypeRole::Body);
    let mark_w = mark_width(ui, row);
    let name_right = rect.right() - 8.0 - mark_w - if row.paused { 14.0 } else { 0.0 };
    let name = super::fit_text(
        ui,
        row.shown.unwrap_or(row.name),
        &name_font,
        (name_right - x).max(8.0),
    );
    painter.text(
        egui::pos2(x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        name,
        name_font,
        name_colour,
    );
    if row.paused {
        paint_pause(
            painter,
            egui::pos2(name_right - 10.0, rect.center().y),
            colours.text,
        );
    }
    paint_mark(ui, row, rect, colours);
}

/// The widest a text mark gets.  A longer one is shortened with "…".
const MARK_MAX_W: f32 = 96.0;

/// The text mark as drawn, before it is fitted: a failed row says so.
fn mark_text<'a>(row: &ChainRow<'a>) -> Option<Cow<'a, str>> {
    match row.mark {
        ChainMark::Threshold(text) | ChainMark::Latency(text) | ChainMark::Label(text)
            if !text.is_empty() =>
        {
            Some(if row.failed {
                t!("common.didn_t_load")
            } else {
                Cow::Borrowed(text)
            })
        }
        _ => None,
    }
}

fn mark_width(ui: &egui::Ui, row: &ChainRow<'_>) -> f32 {
    match (row.mark, mark_text(row)) {
        (ChainMark::Eq(_), _) if row.show_curve => 44.0,
        (_, Some(text)) => measure(ui, &text).min(MARK_MAX_W),
        _ => 0.0,
    }
}

fn measure(ui: &egui::Ui, text: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(
            text.to_owned(),
            font(Face::Mono, TypeRole::Secondary),
            palette(ui.ctx()).text2,
        )
        .size()
        .x
        + 4.0
}

fn paint_mark(ui: &egui::Ui, row: &ChainRow<'_>, rect: Rect, colours: &crate::ui::theme::Palette) {
    let painter = ui.painter();
    match row.mark {
        ChainMark::Eq(eq) if row.show_curve => {
            let curve = Rect::from_min_size(
                egui::pos2(rect.right() - 48.0, rect.center().y - 8.0),
                Vec2::new(40.0, 16.0),
            );
            let ink = if row.on { colours.text } else { colours.text3 };
            painter.add(egui::Shape::line(
                curve_points(eq, row.sample_rate, curve),
                Stroke::new(1.0, ink),
            ));
        }
        ChainMark::Threshold(_) | ChainMark::Latency(_) | ChainMark::Label(_) => {
            let Some(text) = mark_text(row) else {
                return;
            };
            let mark_font = font(Face::Mono, TypeRole::Secondary);
            // `measure` pads by 4: the text gets what is left of the width.
            let shown = super::fit_text(ui, &text, &mark_font, mark_width(ui, row) - 4.0);
            let colour = if row.failed {
                colours.error_text
            } else if row.warn {
                colours.warn
            } else {
                colours.text2
            };
            painter.text(
                egui::pos2(rect.right() - 8.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                shown,
                mark_font,
                colour,
            );
        }
        ChainMark::Eq(_) => {}
    }
}

/// The mini curve, 20 Hz to 20 kHz, as dB.  The painter maps it into the row.
pub(crate) fn curve_db(eq: &EqSettings, sample_rate: u32) -> [f32; 24] {
    let rate = sample_rate.max(1);
    std::array::from_fn(|index| {
        let t = index as f32 / 23.0;
        let hz = 20.0 * 1_000.0_f32.powf(t);
        eq.response_db(hz, rate)
    })
}

fn curve_points(eq: &EqSettings, sample_rate: u32, rect: Rect) -> Vec<egui::Pos2> {
    curve_db(eq, sample_rate)
        .into_iter()
        .enumerate()
        .map(|(index, db)| {
            let t = index as f32 / 23.0;
            let y = rect.center().y - (db.clamp(-12.0, 12.0) / 12.0) * (rect.height() * 0.5);
            egui::pos2(rect.left() + t * rect.width(), y)
        })
        .collect()
}

fn paint_failed_icon(painter: &egui::Painter, centre: egui::Pos2, colour: egui::Color32) {
    painter.circle_stroke(centre, 5.0, Stroke::new(1.2, colour));
    painter.line_segment(
        [centre + Vec2::new(0.0, -2.5), centre + Vec2::new(0.0, 1.0)],
        Stroke::new(1.2, colour),
    );
    painter.circle_filled(centre + Vec2::new(0.0, 3.0), 0.8, colour);
}

fn paint_pause(painter: &egui::Painter, centre: egui::Pos2, colour: egui::Color32) {
    for dx in [-2.5, 1.0] {
        let bar = Rect::from_center_size(centre + Vec2::new(dx, 0.0), Vec2::new(2.0, 8.0));
        painter.rect_filled(bar, CornerRadius::same(1), colour);
    }
}

/// *Bypass all*.  Lit with the accent while `on`.
pub(crate) fn bypass_all(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    super::chip::chip(ui, on, &t!("widgets.chain.bypass_all"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct EffectsHeaderFit {
    show_latency: bool,
    heading_room: f32,
}

fn effects_header_fit(
    available: f32,
    heading_w: f32,
    latency_w: f32,
    bypass_w: f32,
    gap: f32,
) -> EffectsHeaderFit {
    let show_latency =
        latency_w > 0.0 && heading_w + gap + latency_w + gap + bypass_w <= available + 0.5;
    EffectsHeaderFit {
        show_latency,
        heading_room: (available - bypass_w - gap).max(0.0),
    }
}

/// The effects heading: *Effects n*, the group's latency, and [`bypass_all`].
pub(crate) fn effects_header(
    ui: &mut egui::Ui,
    count: usize,
    latency: &str,
    bypassed: &mut bool,
) -> egui::Response {
    let colours = palette(ui.ctx());
    let heading_text = t!("widgets.chain.effects", count = count).into_owned();
    let heading_font = font(Face::Sans, TypeRole::Body);
    let latency_font = font(Face::Mono, TypeRole::Secondary);
    let bypass_text = t!("widgets.chain.bypass_all").into_owned();
    let gap = 6.0;
    let latency_w = if latency.is_empty() {
        0.0
    } else {
        text_width(ui, latency, &latency_font)
    };
    let fit = effects_header_fit(
        ui.available_width(),
        text_width(ui, &heading_text, &heading_font),
        latency_w,
        super::chip_width(ui, &bypass_text),
        gap,
    );
    let shown_heading = fit_text(ui, &heading_text, &heading_font, fit.heading_room);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let heading = ui.label(
            egui::RichText::new(shown_heading)
                .font(heading_font)
                .color(colours.text),
        );
        row_info(
            &heading,
            egui::Role::Heading,
            true,
            heading_text,
            None,
            Some(latency.to_owned()),
        );
        if !fit.show_latency && !latency.is_empty() {
            let _ = heading.on_hover_text(latency);
        }
        if fit.show_latency {
            ui.label(
                egui::RichText::new(latency)
                    .font(latency_font)
                    .color(colours.text2),
            );
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            super::chip::chip(ui, bypassed, &bypass_text)
        })
        .inner
    })
    .inner
}

/// The dashed *+ Add effect* row.  Disabled at 32 effects, with the reason
/// on hover.
pub(crate) fn add_effect_row(ui: &mut egui::Ui, enabled: bool) -> egui::Response {
    let width = {
        let available = ui.available_width();
        if available.is_finite() {
            available.max(80.0)
        } else {
            180.0
        }
    };
    let rect = Rect::from_min_size(ui.next_widget_position(), Vec2::new(width, CHAIN_ROW_H));
    let colours = palette(ui.ctx());
    let label = t!("widgets.chain.add_effect").into_owned();
    let hovered = ui.rect_contains_pointer(rect);
    if enabled && hovered {
        ui.painter()
            .rect_filled(rect.shrink(1.0), CornerRadius::same(3), colours.line);
    }
    dashed_rect(
        ui.painter(),
        rect.shrink(1.0),
        dash_colour(colours, enabled, hovered),
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        &label,
        font(Face::Sans, TypeRole::Body),
        match (enabled, hovered) {
            (false, _) => colours.text3,
            (true, false) => colours.text2,
            (true, true) => colours.text,
        },
    );
    let response = clickable_surface(ui, rect, egui::Role::Button, enabled, label, None, None);
    if enabled {
        response
    } else {
        disabled_reason(
            response,
            &t!(
                "common.count_effects_is_the_most",
                count = rigwerk_audio::MAX_EFFECTS
            ),
        )
    }
}

pub(crate) fn dashed_rect(painter: &egui::Painter, rect: Rect, colour: egui::Color32) {
    let stroke = Stroke::new(1.0, colour);
    dash_h(painter, rect.left(), rect.right(), rect.top(), stroke);
    dash_h(painter, rect.left(), rect.right(), rect.bottom(), stroke);
    dash_v(painter, rect.top(), rect.bottom(), rect.left(), stroke);
    dash_v(painter, rect.top(), rect.bottom(), rect.right(), stroke);
}

fn dash_h(painter: &egui::Painter, x0: f32, x1: f32, y: f32, stroke: Stroke) {
    let mut x = x0;
    while x < x1 {
        let end = (x + 4.0).min(x1);
        painter.line_segment([egui::pos2(x, y), egui::pos2(end, y)], stroke);
        x = end + 3.0;
    }
}

fn dash_v(painter: &egui::Painter, y0: f32, y1: f32, x: f32, stroke: Stroke) {
    let mut y = y0;
    while y < y1 {
        let end = (y + 4.0).min(y1);
        painter.line_segment([egui::pos2(x, y), egui::pos2(x, end)], stroke);
        y = end + 3.0;
    }
}

#[cfg(test)]
mod tests;

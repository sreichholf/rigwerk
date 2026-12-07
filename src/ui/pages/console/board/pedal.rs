//! A pedal paints from `StageSnap` and reports through `PedalEvent`; it
//! never touches the app.

use eframe::egui;
use egui::{pos2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};

use super::paint;
use crate::app::chain::ChainStage;
use crate::ui::fonts::Face;
use crate::ui::theme::{
    dash_colour, font, led_colour, palette, row_fill, with_alpha, Palette, TypeRole,
};
use crate::ui::widgets::{
    arrows, dashed_rect, fit_text, palette_focus, row_info, row_menu, ChainEvent, EffectDrag,
    NamDrag, RowMenu,
};
use rigwerk_audio::MAX_EFFECTS;

const LED_R: f32 = 4.0;
const READOUT_H: f32 = 22.0;
const FOOT_R: f32 = 19.0;
const FOOT_GAP: f32 = 10.0;
const BAR_H: f32 = 4.0;
const BAR_INSET: f32 = 8.0;

/// What a pedal shows, taken once so painting does not read the app.
pub(super) struct StageSnap {
    pub(super) stage: ChainStage,
    /// The path's identity colour index, for the tab at the top.
    pub(super) colour: u8,
    /// What screen readers call it: the stage or the effect's name.
    pub(super) name: String,
    /// The nameplate: a NAM capture's name, or the stage's.
    pub(super) title: String,
    pub(super) readout: String,
    pub(super) on: bool,
    /// Out of the chain, so it draws dashed on the background.
    pub(super) off: bool,
    /// In the chain but not processing.
    pub(super) bypass: bool,
    pub(super) failed: bool,
    pub(super) reason: Option<String>,
    pub(super) selected: bool,
    /// A plugin restart is in progress; the stage is not processing.
    pub(super) paused: bool,
    /// The empty NAM stack's way into its sheet: nothing to bypass, move or
    /// remove.
    pub(super) empty: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PedalEvent {
    Open,
    /// A double-click on an effect pedal: its editor or its controls.
    OpenEditor,
    Bypass,
    /// A menu item, or Alt+↑ / Alt+↓.
    Chain(ChainEvent),
    /// A drag released on this pedal.
    Drop {
        from: usize,
        delta: isize,
    },
}

/// Where the current drag started, so a drop on another path is ignored.
fn drag_origin_id() -> egui::Id {
    egui::Id::unique("console_board_drag_origin")
}

/// The delta a drop lands with; `None` for another path's drag or for the
/// pedal it started on.
pub(super) fn drop_delta(
    origin: Option<usize>,
    path: usize,
    from: usize,
    to: usize,
) -> Option<isize> {
    (origin == Some(path) && from != to).then(|| to as isize - from as isize)
}

impl StageSnap {
    pub(super) fn menu(&self) -> RowMenu {
        match self.stage {
            _ if self.empty => RowMenu::None,
            ChainStage::Effect(_) => RowMenu::Effect,
            ChainStage::Nam(_) => RowMenu::Nam,
            ChainStage::Double | ChainStage::Pitch => RowMenu::Switch,
            _ => RowMenu::Builtin,
        }
    }

    /// What a *Turn off* item acts on.
    pub(super) fn menu_on(&self) -> bool {
        self.on
    }

    /// The index inside its group; an effect and a NAM block are the only
    /// stages that drag.
    pub(super) fn drag_index(&self) -> Option<usize> {
        match self.stage {
            _ if self.empty => None,
            ChainStage::Effect(index) | ChainStage::Nam(index) => Some(index),
            _ => None,
        }
    }

    fn state_word(&self) -> String {
        if self.failed {
            "!".to_owned()
        } else if self.paused {
            t!("common.paused").to_string()
        } else if self.on {
            t!("common.on").to_string()
        } else if self.bypass {
            t!("common.bypass").to_string()
        } else {
            t!("common.off").to_string()
        }
    }

    fn ink(&self, colours: &Palette) -> egui::Color32 {
        if self.failed {
            colours.error_text
        } else if self.off {
            colours.text3
        } else if self.bypass {
            colours.text2
        } else {
            colours.text
        }
    }
}

pub(super) fn paint_pedal(
    ui: &mut egui::Ui,
    colours: &Palette,
    rect: Rect,
    snap: &StageSnap,
    slot: usize,
    id: egui::Id,
    clip: Rect,
) -> Option<PedalEvent> {
    let visible = rect.intersect(clip);
    if !visible.is_positive() {
        // Keep the hover glow from freezing at its last value when the
        // pedal scrolls out from under the pointer.
        ui.ctx()
            .animate_bool_with_time(id.with("foot_glow"), false, 0.09);
        return None;
    }
    let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
    // An off pedal is square throughout: a rounded fill behind the square
    // dash shows through on a light board.
    let radius = if snap.off {
        CornerRadius::ZERO
    } else {
        CornerRadius::same(8)
    };
    let path = colours.path[snap.colour as usize % colours.path.len()];
    // The fill and the dash read hover off this response.
    let sense = if snap.drag_index().is_some() {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let mut body = ui.interact(visible, id, sense);
    paint::pedal_shadow(&painter, rect, colours, radius);
    // Hover only lifts an unselected pedal.  Selection is the path stroke,
    // so a hovered selected pedal stays `slot`.
    let fill = if snap.off {
        colours.bg
    } else if snap.selected {
        colours.slot
    } else {
        row_fill(colours, false, body.hovered())
    };
    painter.rect_filled(rect, radius, fill);
    if snap.off {
        dashed_rect(
            &painter,
            rect.shrink(2.0),
            dash_colour(colours, true, body.hovered()),
        );
    } else {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, colours.line2),
            egui::StrokeKind::Inside,
        );
    }
    painter.rect_filled(
        Rect::from_min_size(
            pos2(rect.left() + BAR_INSET, rect.top() + 1.0),
            Vec2::new(rect.width() - BAR_INSET * 2.0, BAR_H),
        ),
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: 3,
            se: 3,
        },
        if snap.off {
            colours.line2
        } else if snap.bypass || snap.paused {
            with_alpha(path, 90)
        } else {
            path
        },
    );

    if snap.selected {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.5, path),
            egui::StrokeKind::Inside,
        );
    }

    for x in [rect.left(), rect.right()] {
        let jack = Rect::from_center_size(pos2(x, rect.center().y), Vec2::new(8.0, 12.0));
        painter.rect_filled(jack, CornerRadius::same(2), colours.line2);
    }

    let led_centre = pos2(rect.left() + 14.0, rect.top() + 16.0);
    let led_hit = Rect::from_center_size(led_centre, Vec2::splat(16.0)).intersect(clip);
    let led = led_hit
        .is_positive()
        .then(|| ui.interact(led_hit, id.with("led"), Sense::click()));
    let led_hovered = led.as_ref().is_some_and(|led| led.hovered());
    // A failed load stays the error colour.  `led_colour` has no failure case.
    if snap.failed {
        painter.circle_stroke(led_centre, LED_R, Stroke::new(1.5, colours.error));
    } else if snap.on {
        painter.circle_filled(led_centre, LED_R, led_colour(colours, true, led_hovered));
    } else {
        // Bypass stays the amber ring.  Hover only recolours the on fill and
        // the off ring.
        let ring = if snap.bypass {
            colours.warn
        } else {
            led_colour(colours, false, led_hovered)
        };
        painter.circle_stroke(led_centre, LED_R - 0.5, Stroke::new(1.5, ring));
    }
    painter.text(
        pos2(rect.right() - 9.0, rect.top() + 16.0),
        egui::Align2::RIGHT_CENTER,
        snap.state_word(),
        font(Face::Sans, TypeRole::GridHeader),
        if snap.on {
            colours.accent_text
        } else if snap.bypass {
            colours.warn
        } else {
            colours.text3
        },
    );

    let title_font = font(Face::SansMedium, TypeRole::Control);
    let title = fit_text(ui, &snap.title, &title_font, rect.width() - 16.0);
    painter.text(
        pos2(rect.left() + 8.0, rect.top() + 36.0),
        egui::Align2::LEFT_CENTER,
        title,
        title_font,
        snap.ink(colours),
    );

    let readout = Rect::from_min_size(
        pos2(rect.left() + 8.0, rect.top() + 48.0),
        Vec2::new(rect.width() - 16.0, READOUT_H),
    );
    painter.rect_filled(readout, CornerRadius::same(4), colours.well);
    painter.rect_stroke(
        readout,
        CornerRadius::same(4),
        Stroke::new(1.0, colours.line),
        egui::StrokeKind::Inside,
    );
    let readout_font = font(Face::Mono, TypeRole::Secondary);
    let shown = fit_text(ui, &snap.readout, &readout_font, readout.width() - 8.0);
    painter.text(
        readout.center(),
        egui::Align2::CENTER_CENTER,
        shown,
        readout_font,
        if snap.off {
            colours.text3
        } else {
            colours.text2
        },
    );

    let open_editor = matches!(snap.stage, ChainStage::Effect(_))
        && ui.input(|input| input.focused)
        && ui.memory(|memory| memory.has_focus(id))
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
    palette_focus(ui, &body, visible);
    if body.dragged() {
        body = body.on_hover_and_drag_cursor(egui::CursorIcon::Grabbing);
    }
    row_info(
        &body,
        egui::Role::Button,
        true,
        snap.name.clone(),
        Some(snap.selected),
        Some(snap.readout.clone()),
    );
    if let Some(reason) = snap.reason.as_deref().filter(|_| snap.failed) {
        body = body.on_hover_text(reason);
    }

    let menu_on = snap.menu_on();
    if let Some(led) = &led {
        let (name, on) = match snap.stage {
            ChainStage::Double | ChainStage::Pitch => {
                (t!("common.name_on", name = &snap.name), snap.on)
            }
            _ => (t!("common.bypass_name", name = &snap.name), !snap.on),
        };
        row_info(led, egui::Role::Button, true, name, Some(on), None);
        palette_focus(ui, led, led_hit);
    }
    let pointer = body
        .interact_pointer_pos()
        .or_else(|| led.as_ref().and_then(|led| led.interact_pointer_pos()));
    let on_led = pointer.is_some_and(|pos| led_hit.contains(pos));

    let mut event = open_editor.then_some(PedalEvent::OpenEditor);
    if event.is_none() {
        if led.as_ref().is_some_and(|led| led.clicked()) || (body.clicked() && on_led) {
            event = Some(PedalEvent::Bypass);
        } else if body.double_clicked() && matches!(snap.stage, ChainStage::Effect(_)) && !on_led {
            event = Some(PedalEvent::OpenEditor);
        } else if body.clicked() && !on_led {
            event = Some(PedalEvent::Open);
        }
    }

    if let Some(target) = snap.drag_index() {
        match snap.stage {
            ChainStage::Effect(at) => body.dnd_set_drag_payload(EffectDrag(at)),
            ChainStage::Nam(at) => body.dnd_set_drag_payload(NamDrag(at)),
            _ => {}
        }
        if body.drag_started() {
            ui.data_mut(|data| data.insert_temp(drag_origin_id(), slot));
        }
        if event.is_none() {
            if let Some(chain) = arrows(ui, &body) {
                event = Some(PedalEvent::Chain(chain));
            }
        }
        let origin: Option<usize> = ui.data(|data| data.get_temp(drag_origin_id()));
        if let Some(from) = drag_hover(&body, snap.stage) {
            if let Some(delta) = drop_delta(origin, slot, from, target) {
                let x = if delta > 0 {
                    rect.right() + 2.0
                } else {
                    rect.left() - 2.0
                };
                ui.painter()
                    .with_clip_rect(clip.intersect(ui.clip_rect()))
                    .vline(x, rect.y_range(), Stroke::new(2.0, colours.accent));
            }
        }
        if let Some(from) = drag_release(&body, snap.stage) {
            if let Some(delta) = drop_delta(origin, slot, from, target) {
                event = Some(PedalEvent::Drop { from, delta });
            }
        }
    }

    let mut chain = None;
    row_menu(&body, snap.menu(), menu_on, &mut chain);
    if let Some(chain) = chain {
        event = Some(PedalEvent::Chain(chain));
    }

    if let Some(foot) = footswitch(ui, colours, rect, snap, id, clip) {
        event = event.or(Some(foot));
    }
    event
}

fn drag_hover(body: &egui::Response, stage: ChainStage) -> Option<usize> {
    match stage {
        ChainStage::Effect(_) => body.dnd_hover_payload::<EffectDrag>().map(|drag| drag.0),
        ChainStage::Nam(_) => body.dnd_hover_payload::<NamDrag>().map(|drag| drag.0),
        _ => None,
    }
}

fn drag_release(body: &egui::Response, stage: ChainStage) -> Option<usize> {
    match stage {
        ChainStage::Effect(_) => body.dnd_release_payload::<EffectDrag>().map(|drag| drag.0),
        ChainStage::Nam(_) => body.dnd_release_payload::<NamDrag>().map(|drag| drag.0),
        _ => None,
    }
}

fn footswitch(
    ui: &mut egui::Ui,
    colours: &Palette,
    rect: Rect,
    snap: &StageSnap,
    id: egui::Id,
    clip: Rect,
) -> Option<PedalEvent> {
    let rest = pos2(rect.center().x, rect.bottom() - FOOT_GAP - FOOT_R);
    let hit = Rect::from_center_size(rest, Vec2::splat(FOOT_R * 2.0 + 8.0)).intersect(clip);
    if !hit.is_positive() {
        return None;
    }
    let response = ui.interact(hit, id.with("foot"), Sense::click());
    let path = colours.path[snap.colour as usize % colours.path.len()];
    let sink = if response.is_pointer_button_down_on() {
        1.5
    } else {
        0.0
    };
    let centre = rest + Vec2::new(0.0, sink);
    let glow = ui
        .ctx()
        .animate_bool_with_time(id.with("foot_glow"), response.hovered(), 0.09);
    let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
    let shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 10,
        spread: 0,
        color: with_alpha(colours.shadow, 150),
    };
    painter.add(shadow.as_shape(
        Rect::from_center_size(rest, Vec2::splat(FOOT_R * 2.0)),
        CornerRadius::same(FOOT_R as u8),
    ));
    if glow > 0.01 {
        painter.circle_stroke(
            centre,
            FOOT_R + 2.5,
            Stroke::new(2.0, with_alpha(path, (150.0 * glow) as u8)),
        );
        painter.circle_stroke(
            centre,
            FOOT_R + 5.0,
            Stroke::new(1.0, with_alpha(path, (70.0 * glow) as u8)),
        );
    }
    // The gradient runs to the ring's outer edge; the ring covers its flat
    // tail, so the visible face stays a dome instead of a dark rim.
    let face = FOOT_R - 2.0;
    let (face_hi, face_lo) = colours.face();
    radial_face(
        &painter,
        centre,
        face,
        Vec2::new(-0.2 * face, -0.3 * face),
        face_hi,
        face_lo,
    );
    painter.circle_stroke(centre, FOOT_R - 4.0, Stroke::new(4.0, colours.slot));
    painter.circle_stroke(centre, FOOT_R - 1.0, Stroke::new(2.0, colours.line2));
    if response.has_focus() {
        painter.circle_stroke(centre, FOOT_R + 4.0, Stroke::new(1.5, colours.accent));
    }
    let name = match snap.stage {
        ChainStage::Effect(_) => t!("common.bypass_name", name = &snap.name),
        _ if snap.on => t!("console.board.label.turn_off", name = &snap.name),
        _ => t!("console.board.label.turn_on", name = &snap.name),
    };
    row_info(
        &response,
        egui::Role::Button,
        true,
        name.clone(),
        Some(!snap.on),
        None,
    );
    let response = response.on_hover_text(name);
    response.clicked().then_some(PedalEvent::Bypass)
}

/// The lit face of the stomp button: the mock's radial highlight.
fn radial_face(
    painter: &egui::Painter,
    centre: Pos2,
    radius: f32,
    focus: Vec2,
    inner: Color32,
    outer: Color32,
) {
    painter.circle_filled(centre, radius, outer);
    // The mock's gradient reaches `strip` at 70 %, then stays flat.
    const SEGMENTS: usize = 40;
    const STOP: f32 = 0.7;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(centre + focus, inner);
    for index in 0..=SEGMENTS {
        let angle = index as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(centre + Vec2::angled(angle) * radius * STOP, outer);
    }
    for index in 0..SEGMENTS {
        mesh.add_triangle(0, index as u32 + 1, index as u32 + 2);
    }
    painter.add(egui::Shape::mesh(mesh));
}

pub(super) fn paint_add(
    ui: &mut egui::Ui,
    rect: Rect,
    enabled: bool,
    clip: Rect,
    id: egui::Id,
) -> bool {
    let hit = rect.intersect(clip);
    if !hit.is_positive() {
        return false;
    }
    let response = ui.interact(
        hit,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let colours = palette(ui.ctx());
    let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
    if enabled && response.hovered() {
        painter.rect_filled(rect.shrink(2.0), CornerRadius::same(4), colours.line);
    }
    dashed_rect(
        &painter,
        rect.shrink(2.0),
        dash_colour(colours, enabled, response.hovered()),
    );
    let ink = match (enabled, response.hovered()) {
        (false, _) => colours.text3,
        (true, false) => colours.text2,
        (true, true) => colours.text,
    };
    let label = t!("console.board.pedal.add");
    painter.text(
        pos2(rect.center().x, rect.center().y - 12.0),
        egui::Align2::CENTER_CENTER,
        "+",
        font(Face::Sans, TypeRole::Title),
        ink,
    );
    painter.text(
        pos2(rect.center().x, rect.center().y + 12.0),
        egui::Align2::CENTER_CENTER,
        label.as_ref(),
        font(Face::Sans, TypeRole::Secondary),
        ink,
    );
    row_info(&response, egui::Role::Button, enabled, label, None, None);
    let response = if enabled {
        response.on_hover_text(t!("console.board.pedal.add_hover"))
    } else {
        response.on_hover_text(t!("common.count_effects_is_the_most", count = MAX_EFFECTS))
    };
    enabled && response.clicked()
}

//! A pedal paints from `StageSnap` and reports through `PedalEvent`; it
//! never touches the app.

use eframe::egui;
use egui::epaint::{tessellator::path::rounded_rectangle, RoundedRect};
use egui::{pos2, Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Vec2};

use super::paint;
use crate::app::chain::ChainStage;
use crate::ui::fonts::Face;
use crate::ui::theme::{
    dash_colour, font, led_colour, palette, pedal_material as material, with_alpha, Palette,
    TypeRole, DARK,
};
use crate::ui::widgets::{
    arrows, dashed_rect, fit_text, row_info, row_menu, ChainEvent, EffectDrag, NamDrag, RowMenu,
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
    pub(super) enamel: Color32,
    /// What screen readers call it: the stage or the effect's name.
    pub(super) name: String,
    /// The nameplate: a NAM capture's name, or the stage's.
    pub(super) title: String,
    pub(super) readout: String,
    pub(super) eq_curve: Option<[f32; 24]>,
    pub(super) on: bool,
    /// Out of the chain, so it has a dashed outline.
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

    fn engaged(&self) -> bool {
        self.on && !self.paused && !self.failed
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
    let radius = CornerRadius::same(8);
    let path = colours.path[snap.colour as usize % colours.path.len()];
    let sense = if snap.drag_index().is_some() {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let mut body = ui.interact(visible, id, sense);
    paint::pedal_shadow(&painter, rect, colours, radius);
    let engaged = snap.engaged();
    let (mut enamel, ink) = if engaged {
        (snap.enamel, material::INK)
    } else {
        (snap.enamel.lerp_to_gamma(colours.bg, 0.82), colours.text2)
    };
    if body.hovered() && !snap.selected {
        enamel = enamel.lerp_to_gamma(Color32::WHITE, 0.12);
    }
    painter.rect_filled(rect, radius, enamel);
    if snap.off {
        let mut outline = Vec::new();
        rounded_rectangle(&mut outline, RoundedRect::new(rect, radius).shrink(2.0));
        outline.push(outline[0]);
        let stroke = Stroke::new(1.0, with_alpha(ink, if body.hovered() { 175 } else { 85 }));
        painter.extend(egui::Shape::dashed_line(&outline, stroke, 4.0, 3.0));
    } else {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, with_alpha(ink, if engaged { 165 } else { 65 })),
            egui::StrokeKind::Inside,
        );
        painter.hline(
            rect.shrink(5.0).x_range(),
            rect.top() + 1.5,
            Stroke::new(1.0, Color32::from_white_alpha(85)),
        );
        painter.hline(
            rect.shrink(5.0).x_range(),
            rect.bottom() - 1.5,
            Stroke::new(1.0, Color32::from_black_alpha(80)),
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
        if engaged { path } else { with_alpha(path, 60) },
    );

    if snap.selected {
        painter.rect_stroke(
            rect,
            radius,
            Stroke::new(3.0, material::INK),
            egui::StrokeKind::Inside,
        );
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
    painter.circle_filled(led_centre, LED_R + 1.5, material::INK);
    if snap.failed {
        painter.circle_stroke(led_centre, LED_R - 1.0, Stroke::new(1.5, DARK.error));
    } else if snap.paused || snap.bypass {
        painter.circle_stroke(led_centre, LED_R - 1.0, Stroke::new(1.5, DARK.warn));
    } else if snap.on {
        let light = led_colour(&DARK, true, led_hovered);
        painter.circle_filled(led_centre, LED_R + 2.5, with_alpha(light, 44));
        painter.circle_filled(led_centre, LED_R - 0.5, light);
    } else {
        let ring = led_colour(&DARK, false, led_hovered);
        painter.circle_stroke(led_centre, LED_R - 1.0, Stroke::new(1.0, ring));
    }
    painter.text(
        pos2(rect.right() - 9.0, rect.top() + 16.0),
        egui::Align2::RIGHT_CENTER,
        snap.state_word(),
        font(Face::Sans, TypeRole::GridHeader),
        ink,
    );

    paint_faceplate(ui, &painter, colours, rect, snap, ink);

    let open_editor = matches!(snap.stage, ChainStage::Effect(_))
        && ui.input(|input| input.focused)
        && ui.memory(|memory| memory.has_focus(id))
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
    paint_focus(&painter, &body, rect, ink);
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
        paint_focus(&painter, led, led_hit, ink);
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

fn paint_focus(painter: &egui::Painter, response: &egui::Response, rect: Rect, ink: Color32) {
    if response.has_focus() {
        painter.rect_stroke(
            rect.shrink(3.0),
            CornerRadius::same(3),
            Stroke::new(1.5, ink),
            egui::StrokeKind::Inside,
        );
    }
}

fn paint_faceplate(
    ui: &egui::Ui,
    painter: &egui::Painter,
    colours: &Palette,
    rect: Rect,
    snap: &StageSnap,
    ink: Color32,
) {
    let panel = |top, height| {
        Rect::from_min_size(
            pos2(rect.left() + 5.0, rect.top() + top),
            Vec2::new(rect.width() - 10.0, height),
        )
    };
    let mut display = painter.clone();
    if !snap.engaged() {
        display.multiply_opacity(0.65);
    }
    match (snap.stage, &snap.eq_curve) {
        (ChainStage::Nam(_), _) => {
            painter.text(
                panel(26.0, 16.0).center(),
                egui::Align2::CENTER_CENTER,
                &snap.name,
                font(Face::MonoMedium, TypeRole::Micro),
                ink,
            );
            let well = panel(44.0, 50.0);
            paint_recess(&display, well, material::AMP_DISPLAY);
            let readout = if snap.title == snap.name {
                well.center()
            } else {
                paint_name(
                    &display,
                    panel(46.0, 32.0).shrink2(Vec2::new(2.0, 0.0)),
                    &snap.title,
                    material::CREAM_INK,
                    font(Face::SansSemibold, TypeRole::Control),
                );
                panel(78.0, 15.0).center()
            };
            display.text(
                readout,
                egui::Align2::CENTER_CENTER,
                &snap.readout,
                font(Face::Mono, TypeRole::Micro),
                material::CREAM_INK,
            );
        }
        (_, Some(curve)) => {
            paint_eq_display(&display, panel(26.0, 68.0), &snap.title, curve);
        }
        (ChainStage::Cab, _) => {
            let painter = &display;
            let grille = panel(26.0, 68.0);
            paint_recess(painter, grille, material::CAB_CLOTH);
            let weave = grille.shrink(3.0);
            let speaker = pos2(grille.center().x, grille.top() + 24.0);
            painter.circle_stroke(speaker, 17.0, Stroke::new(2.0, material::CAB_THREAD));
            painter.circle_filled(speaker, 6.0, material::CAB_THREAD);
            let thread = Stroke::new(1.0, with_alpha(material::CAB_THREAD, 105));
            for i in 1..(weave.height() / 4.0) as u32 {
                painter.hline(weave.x_range(), weave.top() + 4.0 * i as f32, thread);
            }
            for i in 1..(weave.width() / 4.0) as u32 {
                painter.vline(weave.left() + 4.0 * i as f32, weave.y_range(), thread);
            }
            let badge = Rect::from_min_size(weave.min, Vec2::new(23.0, 15.0));
            painter.rect_filled(badge, CornerRadius::same(1), material::CAB_CLOTH);
            painter.text(
                badge.center(),
                egui::Align2::CENTER_CENTER,
                &snap.title,
                font(Face::SansSemibold, TypeRole::Micro),
                material::CREAM_INK,
            );
            let label = panel(66.0, 26.0).shrink2(Vec2::new(4.0, 0.0));
            painter.rect_filled(label, CornerRadius::same(2), material::CAB_CLOTH);
            paint_name(
                painter,
                label.shrink2(Vec2::new(3.0, 0.0)),
                &snap.readout,
                material::CREAM_INK,
                font(Face::SansMedium, TypeRole::Secondary),
            );
        }
        (ChainStage::Effect(_), _) => {
            paint_name(
                painter,
                panel(32.0, 37.0).shrink2(Vec2::new(4.0, 0.0)),
                &snap.title,
                ink,
                font(Face::SansSemibold, TypeRole::Control),
            );
            painter.text(
                panel(68.0, 24.0).center(),
                egui::Align2::CENTER_CENTER,
                &snap.readout,
                font(Face::Mono, TypeRole::Secondary),
                ink,
            );
        }
        _ => {
            let title = font(Face::SansMedium, TypeRole::Control);
            painter.text(
                panel(26.0, 20.0).left_center() + Vec2::new(3.0, 0.0),
                egui::Align2::LEFT_CENTER,
                fit_text(ui, &snap.title, &title, rect.width() - 16.0),
                title,
                ink,
            );
            paint_readout(
                ui,
                painter,
                colours,
                panel(48.0, READOUT_H).shrink2(Vec2::new(3.0, 0.0)),
                &snap.readout,
            );
        }
    }
}

fn paint_recess(painter: &egui::Painter, rect: Rect, fill: Color32) {
    painter.rect_filled(rect, CornerRadius::same(3), fill);
    painter.hline(
        rect.shrink(3.0).x_range(),
        rect.top() + 1.5,
        Stroke::new(2.0, Color32::from_black_alpha(105)),
    );
}

fn paint_eq_display(painter: &egui::Painter, display: Rect, name: &str, curve: &[f32; 24]) {
    paint_recess(painter, display, material::EQ_GLASS);
    painter.text(
        display.left_top() + Vec2::new(6.0, 4.0),
        egui::Align2::LEFT_TOP,
        name,
        font(Face::SansSemibold, TypeRole::Secondary),
        material::EQ_TRACE,
    );
    let plot = Rect::from_min_max(
        display.min + Vec2::new(6.0, 22.0),
        display.max - Vec2::splat(6.0),
    );
    let grid = Stroke::new(1.0, material::EQ_GRID);
    for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
        painter.hline(plot.x_range(), plot.top() + plot.height() * t, grid);
    }
    for t in [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0] {
        painter.vline(plot.left() + plot.width() * t, plot.y_range(), grid);
    }
    let points = curve
        .iter()
        .enumerate()
        .map(|(index, db)| {
            pos2(
                plot.left() + plot.width() * index as f32 / (curve.len() - 1) as f32,
                plot.center().y - db.clamp(-12.0, 12.0) / 12.0 * plot.height() * 0.5,
            )
        })
        .collect();
    painter.add(egui::Shape::line(
        points,
        Stroke::new(1.5, material::EQ_TRACE),
    ));
}

fn paint_name(painter: &egui::Painter, rect: Rect, text: &str, ink: Color32, font: egui::FontId) {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, ink, rect.width());
    job.wrap.max_rows = 2;
    job.halign = egui::Align::Center;
    let galley = painter.layout_job(job);
    painter.galley(
        pos2(rect.center().x, rect.center().y - galley.size().y * 0.5),
        galley,
        ink,
    );
}

fn paint_readout(
    ui: &egui::Ui,
    painter: &egui::Painter,
    colours: &Palette,
    rect: Rect,
    text: &str,
) {
    painter.rect_filled(rect, CornerRadius::same(3), colours.well);
    painter.rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, colours.line),
        egui::StrokeKind::Inside,
    );
    let readout_font = font(Face::Mono, TypeRole::Secondary);
    let shown = fit_text(ui, text, &readout_font, rect.width() - 8.0);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        shown,
        readout_font,
        colours.text2,
    );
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
    let mut painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
    if !snap.engaged() && !response.hovered() && !response.has_focus() {
        painter.multiply_opacity(0.6);
    }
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

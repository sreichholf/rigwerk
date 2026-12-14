//! Colours and the egui style.  Every control reads [`palette`], never a
//! literal.

use std::borrow::Cow;

use eframe::egui;
use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, Theme, Vec2};

pub(crate) use crate::ui::fonts::Face;

/// A step of the type scale (`docs/ui-spec.md` §7.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypeRole {
    /// In-graphic labels: the tuner gauges, the calibration window.
    Micro,
    GridHeader,
    Secondary,
    Body,
    Control,
    Title,
    Heading,
    TunerString,
    /// The calibration window's measured number.
    Display,
    TunerCents,
    /// The largest text in the window.
    TunerNote,
}

/// Points at 100 %.  The interface size zooms the result.
pub(crate) fn type_size(role: TypeRole) -> f32 {
    match role {
        TypeRole::Micro => 10.0,
        TypeRole::GridHeader => 11.0,
        TypeRole::Secondary => 12.0,
        TypeRole::Body => 13.0,
        TypeRole::Control => 14.0,
        TypeRole::Title => 15.0,
        TypeRole::Heading => 18.0,
        TypeRole::TunerString => 22.0,
        TypeRole::Display => 32.0,
        TypeRole::TunerCents => 44.0,
        TypeRole::TunerNote => 104.0,
    }
}

pub(crate) fn font(face: Face, role: TypeRole) -> FontId {
    FontId::new(type_size(role), face.family())
}

/// Both themes define every token.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Palette {
    /// Which theme this palette is, for styles that flip with it.
    pub(crate) theme: egui::Theme,
    pub(crate) bg: Color32,
    pub(crate) bar: Color32,
    pub(crate) strip: Color32,
    pub(crate) slot: Color32,
    /// Never under text.
    pub(crate) well: Color32,
    /// The board's lower tier, one step below `well`.
    pub(crate) floor_low: Color32,
    pub(crate) sheet: Color32,
    pub(crate) line: Color32,
    /// Below 3:1 on purpose: a button is known by its label and fill, not
    /// its border.
    pub(crate) line2: Color32,
    /// The hard edge and soft drop under a raised control.
    pub(crate) shadow: Color32,
    pub(crate) text: Color32,
    pub(crate) text2: Color32,
    pub(crate) text3: Color32,
    pub(crate) led_off: Color32,
    pub(crate) accent: Color32,
    pub(crate) accent_text: Color32,
    pub(crate) accent_bg: Color32,
    /// Always with an icon or a word.
    pub(crate) warn: Color32,
    pub(crate) error: Color32,
    pub(crate) error_text: Color32,
    /// The palette's green is a path's identity, so it is not dark enough
    /// for text in every theme.
    pub(crate) ok_text: Color32,
    pub(crate) meter: Color32,
    /// Always `warn`.
    pub(crate) meter_hot: Color32,
    /// Same order as [`path_colour_names`].
    pub(crate) path: [Color32; rigwerk_audio::MAX_PATHS],
}

/// The path colours' words, in [`Palette::path`] order.
pub(crate) fn path_colour_names() -> [Cow<'static, str>; rigwerk_audio::MAX_PATHS] {
    [
        t!("widgets.path_colour.blue"),
        t!("widgets.path_colour.violet"),
        t!("widgets.path_colour.green"),
        t!("widgets.path_colour.rose"),
    ]
}

/// `0xRRGGBB`, so the tokens read like the table in the spec.
const fn hex(rgb: u32) -> Color32 {
    Color32::from_rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub(crate) mod pedal_material {
    use super::{hex, Color32};

    pub(crate) const CREAM: Color32 = hex(0xe4cda0);
    pub(crate) const SILVER: Color32 = hex(0xc1c7c7);
    pub(crate) const PITCH_RED: Color32 = hex(0xde6861);
    pub(crate) const COMP_BLUE: Color32 = hex(0x75b4e1);
    pub(crate) const BONE: Color32 = hex(0xe2dfd3);
    pub(crate) const CAB_FRAME: Color32 = hex(0xb19475);
    pub(crate) const INK: Color32 = hex(0x211c18);
    pub(crate) const EQ_GLASS: Color32 = hex(0x172b32);
    pub(crate) const EQ_GRID: Color32 = hex(0x385459);
    pub(crate) const EQ_TRACE: Color32 = hex(0xc9e6d9);
    pub(crate) const AMP_DISPLAY: Color32 = hex(0x30251e);
    pub(crate) const CAB_CLOTH: Color32 = hex(0x392e24);
    pub(crate) const CAB_THREAD: Color32 = hex(0x9b8064);
    pub(crate) const CREAM_INK: Color32 = hex(0xffebd8);
    pub(crate) const SWITCH_SOCKET: Color32 = hex(0x282c2d);
    pub(crate) const SWITCH_RIM: Color32 = hex(0x717777);
    pub(crate) const SWITCH_WALL: Color32 = hex(0x515656);
    pub(crate) const SWITCH_CAP: Color32 = hex(0xb8bcb9);
    pub(crate) const FADER_GRIP: Color32 = hex(0x5c625e);

    const PHASER_ORANGE: Color32 = hex(0xed9257);

    pub(crate) fn effect_enamel(category: &str) -> Color32 {
        for tag in category.split(|c: char| !c.is_ascii_alphanumeric()) {
            if tag.eq_ignore_ascii_case("phaser") {
                return PHASER_ORANGE;
            }
            if tag.eq_ignore_ascii_case("delay") {
                return BONE;
            }
            if tag.eq_ignore_ascii_case("compressor") {
                return COMP_BLUE;
            }
            if tag.eq_ignore_ascii_case("pitchshifter") || tag.eq_ignore_ascii_case("pitch") {
                return PITCH_RED;
            }
        }
        SILVER
    }
}

pub(crate) const DARK: Palette = Palette {
    theme: egui::Theme::Dark,
    bg: hex(0x171819),
    bar: hex(0x101112),
    strip: hex(0x202224),
    slot: hex(0x292c2e),
    well: hex(0x121415),
    floor_low: hex(0x0d0f10),
    sheet: hex(0x242729),
    line: hex(0x35393b),
    line2: hex(0x474d50),
    shadow: hex(0x090b0c),
    text: hex(0xf0e9dc),
    text2: hex(0xb9b8b2),
    text3: hex(0xa19f97),
    led_off: hex(0x858780),
    accent: hex(0xd79459),
    accent_text: hex(0xefb77d),
    accent_bg: hex(0x392d23),
    warn: hex(0xffd45e),
    error: hex(0xff6350),
    error_text: hex(0xff8871),
    ok_text: hex(0xb2cc8e),
    meter: hex(0xded4c2),
    meter_hot: hex(0xffd45e),
    path: [hex(0x7fb2d6), hex(0xc49bd8), hex(0x9cc48a), hex(0xe39aa6)],
};

pub(crate) const LIGHT: Palette = Palette {
    theme: egui::Theme::Light,
    bg: hex(0xecebe7),
    bar: hex(0xf6f5f0),
    strip: hex(0xfcfbf7),
    slot: hex(0xefeee9),
    well: hex(0xe3e3de),
    floor_low: hex(0xd9dad5),
    sheet: hex(0xfdfcf8),
    line: hex(0xd7d8d2),
    line2: hex(0xc1c4bd),
    shadow: hex(0xbfc2bb),
    text: hex(0x242625),
    text2: hex(0x535953),
    text3: hex(0x646c64),
    led_off: hex(0x7c847b),
    accent: hex(0xa35c28),
    accent_text: hex(0x8c4a0b),
    accent_bg: hex(0xf3e5d4),
    warn: hex(0x7d5400),
    error: hex(0xd23f2c),
    error_text: hex(0xb52f1e),
    ok_text: hex(0x526f36),
    meter: hex(0x4a4b46),
    meter_hot: hex(0x7d5400),
    path: [hex(0x3f7fae), hex(0x8d5bb0), hex(0x5f8f4a), hex(0xb5566a)],
};

impl Palette {
    pub(crate) fn of(theme: Theme) -> &'static Self {
        match theme {
            Theme::Dark => &DARK,
            Theme::Light => &LIGHT,
        }
    }
}

pub(crate) fn palette(ctx: &egui::Context) -> &'static Palette {
    Palette::of(ctx.theme())
}

/// Fill, border and letter for a hand-painted bordered control.
///
/// Hover lights the border and leaves the fill. An on control keeps its
/// fill and brightens the border and the letter. Pressed is the fill
/// change, so it stays distinct from hover. `rest_fill` is `slot`, or
/// transparent where the control sits on a bar.
pub(crate) fn control_face(
    colours: &Palette,
    on: bool,
    hovered: bool,
    pressed: bool,
    rest_fill: Color32,
    rest_ink: Color32,
) -> (Color32, Color32, Color32) {
    if pressed {
        let ink = if on { colours.accent_text } else { rest_ink };
        (colours.accent_bg, colours.accent, ink)
    } else if on {
        let stroke = if hovered {
            colours.accent_text
        } else {
            colours.accent
        };
        (colours.accent_bg, stroke, colours.accent_text)
    } else {
        let stroke = if hovered {
            colours.accent
        } else {
            colours.line2
        };
        (rest_fill, stroke, rest_ink)
    }
}

/// §4.5: keyboard focus is a 1.5 pt accent ring inside the control's edge.
pub(crate) const FOCUS_RING_WIDTH: f32 = 1.5;
pub(crate) const FOCUS_RING_RADIUS: u8 = 4;

pub(crate) fn focus_ring(colours: &Palette) -> Stroke {
    Stroke::new(FOCUS_RING_WIDTH, colours.accent)
}

/// A list row. Selection keeps the teal wash. Hover only lifts the fill,
/// so a hovered row does not read as the selected one.
pub(crate) fn row_fill(colours: &Palette, selected: bool, hovered: bool) -> Color32 {
    if selected {
        colours.accent_bg
    } else if hovered {
        colours.line
    } else {
        colours.slot
    }
}

/// Dashes of an add target. Disabled stays quiet while the pointer is there.
pub(crate) fn dash_colour(colours: &Palette, enabled: bool, hovered: bool) -> Color32 {
    if enabled && hovered {
        colours.accent
    } else {
        colours.line2
    }
}

/// A bypass LED. A failed LED stays `error`; the caller keeps that case.
pub(crate) fn led_colour(colours: &Palette, lit: bool, hovered: bool) -> Color32 {
    if lit {
        if hovered {
            colours.accent_text
        } else {
            colours.accent
        }
    } else if hovered {
        colours.text2
    } else {
        colours.led_off
    }
}

fn paint_visual(
    widget: &mut egui::style::WidgetVisuals,
    fill: Color32,
    stroke: Color32,
    ink: Color32,
) {
    widget.bg_fill = fill;
    widget.weak_bg_fill = fill;
    widget.bg_stroke = Stroke::new(1.0, stroke);
    widget.fg_stroke = Stroke::new(1.0, ink);
}

/// Point an egui button at [`control_face`]. The button must not call
/// `fill` or `stroke`: either one replaces the hover frame.
pub(crate) fn tune_button_visuals(
    ui: &mut egui::Ui,
    on: bool,
    rest_fill: Color32,
    rest_ink: Color32,
) {
    let colours = palette(ui.ctx());
    let widgets = &mut ui.visuals_mut().widgets;
    let (fill, stroke, ink) = control_face(colours, on, false, false, rest_fill, rest_ink);
    paint_visual(&mut widgets.inactive, fill, stroke, ink);
    paint_visual(&mut widgets.noninteractive, fill, stroke, colours.text3);
    // Active is also keyboard focus, so it keeps the hover face. A press
    // fill would stay on screen after the click, until focus moved.
    let (fill, stroke, ink) = control_face(colours, on, true, false, rest_fill, rest_ink);
    paint_visual(&mut widgets.hovered, fill, stroke, ink);
    paint_visual(&mut widgets.active, fill, stroke, ink);
    paint_visual(&mut widgets.open, fill, stroke, ink);
}

pub(crate) fn tune_bridge_button_visuals(ui: &mut egui::Ui, active: bool) -> Color32 {
    let colours = palette(ui.ctx());
    let (fill, ink) = if active {
        let fill = match colours.theme {
            Theme::Dark => colours.accent_bg.lerp_to_gamma(colours.accent, 0.21),
            Theme::Light => colours.accent_bg,
        };
        (fill, colours.accent_text)
    } else {
        (colours.accent, colours.bar)
    };
    let widgets = &mut ui.visuals_mut().widgets;
    paint_visual(&mut widgets.inactive, fill, colours.accent, ink);
    paint_visual(
        &mut widgets.noninteractive,
        colours.accent_bg,
        colours.line2,
        colours.text3,
    );
    let hover_fill = fill.lerp_to_gamma(colours.text, 0.08);
    for widget in [&mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
        paint_visual(widget, hover_fill, colours.accent_text, ink);
    }
    if ui.is_enabled() {
        ink
    } else {
        colours.text3
    }
}

/// A control with no border. Hover fills `slot`. Pair with
/// `Button::frame_when_inactive(false)`, not `frame(false)`, so the
/// highlight has the button's padding and the rest state stays clear.
pub(crate) fn tune_ghost_visuals(ui: &mut egui::Ui) {
    let colours = palette(ui.ctx());
    let widgets = &mut ui.visuals_mut().widgets;
    widgets.hovered.bg_fill = colours.slot;
    widgets.hovered.weak_bg_fill = colours.slot;
    widgets.hovered.bg_stroke = Stroke::NONE;
    widgets.active.bg_fill = colours.line;
    widgets.active.weak_bg_fill = colours.line;
    widgets.active.bg_stroke = Stroke::NONE;
    widgets.open.bg_fill = colours.slot;
    widgets.open.weak_bg_fill = colours.slot;
    widgets.open.bg_stroke = Stroke::NONE;
}

/// The title bar's ghost toggle.  Off is clear.  On keeps `fill`, and its
/// hover and press add `edge` so the engaged control still answers.
pub(crate) fn tune_ghost_toggle(ui: &mut egui::Ui, on: bool, fill: Color32, edge: Color32) {
    tune_ghost_visuals(ui);
    let widgets = &mut ui.visuals_mut().widgets;
    for widget in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.bg_stroke = Stroke::NONE;
    }
    widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
    widgets.noninteractive.weak_bg_fill = Color32::TRANSPARENT;
    if on {
        for widget in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
        }
        let stroke = Stroke::new(1.0, edge);
        widgets.hovered.bg_stroke = stroke;
        widgets.active.bg_stroke = stroke;
        widgets.open.bg_stroke = stroke;
    }
}

/// Installs both themes.  `app` picks which one is drawn.
pub(crate) fn configure_style(ctx: &egui::Context) {
    crate::ui::fonts::install(ctx);
    for theme in [Theme::Dark, Theme::Light] {
        ctx.set_style_of(theme, style(theme));
    }
    install_hover_cursor(ctx);
}

/// A control that can be clicked is a hand.  A click target that cannot take
/// focus is not a control: the sheet blocker and the drawer scrim keep the
/// default cursor.  A fader, a slider, a curve handle and the sheet edge set
/// their own cursor, and that choice wins.
pub(crate) fn hover_cursor(sense: egui::Sense, enabled: bool) -> Option<egui::CursorIcon> {
    if enabled && sense.senses_click() && sense.is_focusable() {
        Some(egui::CursorIcon::PointingHand)
    } else {
        None
    }
}

fn install_hover_cursor(ctx: &egui::Context) {
    let key = egui::Id::unique("rigwerk-hover-cursor");
    if ctx.data(|data| data.get_temp::<bool>(key).unwrap_or(false)) {
        return;
    }
    ctx.data_mut(|data| data.insert_temp(key, true));
    ctx.on_end_pass(
        "hover cursor",
        std::sync::Arc::new(|ui| {
            let ctx = ui.ctx().clone();
            if ctx.output(|output| output.cursor_icon) != egui::CursorIcon::Default {
                return;
            }
            let ids: Vec<egui::Id> =
                ctx.interaction_snapshot(|snap| snap.hovered.iter().copied().collect());
            let hand = ids.iter().any(|id| {
                ctx.read_response(*id)
                    .and_then(|response| hover_cursor(response.sense, response.enabled()))
                    .is_some()
            });
            if hand {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }),
    );
}

fn style(theme: Theme) -> egui::Style {
    let p = Palette::of(theme);
    let mut style = theme.default_style();
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 7.0);
    let visuals = &mut style.visuals;
    visuals.override_text_color = Some(p.text);
    visuals.hyperlink_color = p.accent_text;
    visuals.warn_fg_color = p.warn;
    visuals.error_fg_color = p.error_text;
    visuals.panel_fill = p.bg;
    visuals.window_fill = p.sheet;
    visuals.window_stroke = Stroke::new(1.0, p.line);
    visuals.extreme_bg_color = p.well;
    visuals.faint_bg_color = p.strip;
    visuals.code_bg_color = p.well;
    visuals.selection.bg_fill = p.accent_bg;
    visuals.selection.stroke = Stroke::new(1.0, p.accent);
    visuals.text_cursor.stroke.color = p.accent;
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_fill = p.strip;
    widgets.noninteractive.weak_bg_fill = p.strip;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
    widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    widgets.inactive.bg_fill = p.slot;
    widgets.inactive.weak_bg_fill = p.slot;
    widgets.inactive.bg_stroke = Stroke::new(1.0, p.line2);
    widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);
    // Hover and the active state share this face. egui reports keyboard
    // focus as active, so a fill here would look chosen for as long as
    // the control has focus. A hand-painted control can still fill on
    // a pointer press, because it reads the button itself.
    widgets.hovered.bg_fill = p.slot;
    widgets.hovered.weak_bg_fill = p.slot;
    widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);
    widgets.active.bg_fill = p.slot;
    widgets.active.weak_bg_fill = p.slot;
    widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    widgets.active.fg_stroke = Stroke::new(1.0, p.text);
    widgets.open.bg_fill = p.slot;
    widgets.open.weak_bg_fill = p.slot;
    widgets.open.bg_stroke = Stroke::new(1.0, p.line2);
    widgets.open.fg_stroke = Stroke::new(1.0, p.text);
    for widget in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        widget.corner_radius = CornerRadius::same(8);
    }
    visuals.window_corner_radius = CornerRadius::same(14);
    visuals.menu_corner_radius = CornerRadius::same(10);
    // Bare egui buttons, combos, checkboxes and sliders read these.  Match
    // the type scale so they do not sit above the painted controls
    // (segmented, Driver panel) that already use `font()`.
    style.text_styles = [
        (
            egui::TextStyle::Heading,
            FontId::new(type_size(TypeRole::Heading), FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Body,
            FontId::new(type_size(TypeRole::Body), FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Button,
            FontId::new(type_size(TypeRole::Control), FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Small,
            FontId::new(type_size(TypeRole::Secondary), FontFamily::Proportional),
        ),
        (
            egui::TextStyle::Monospace,
            FontId::new(type_size(TypeRole::Secondary), FontFamily::Monospace),
        ),
    ]
    .into();
    style
}

pub(crate) fn with_alpha(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

#[cfg(test)]
mod tests;

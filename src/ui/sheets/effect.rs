//! The effect sheet.  Every change goes through a `RigWerkApp` method.
//! A plugin that draws its own controls, reports none, or did not load
//! says so here instead of an empty list.

use eframe::egui;
use egui::{Align, CornerRadius, Layout, RichText, Sense, Stroke, Vec2};
use std::borrow::Cow;

use crate::app::paths::EffectKey;
use crate::app::screen::{format_ms, ConfirmAction};
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::theme::{control_face, font, palette, Palette, TypeRole};
use crate::ui::widgets::{
    disabled_reason, row_info, styled_slider, SliderStyle, TextField, CONTROL_H,
};
use rigwerk_audio::{PluginParamView, PluginView};

use crate::ui::widgets::OutlineButton;

const LABEL_W: f32 = 220.0;
const VALUE_W: f32 = 92.0;
const ROW_H: f32 = 28.0;
/// The control filter and its field start at this many controls.
const FILTER_MIN_CONTROLS: usize = 8;
/// The wet/dry default: the effect's own output.
const WET_DEFAULT: f32 = 100.0;

/// The state word: a failed effect first, then one that was never opened.
pub(crate) fn state_word(bypass: bool, failed: bool, loaded: bool) -> Cow<'static, str> {
    if failed {
        t!("common.didn_t_load")
    } else if !loaded {
        t!("sheets.effect.state_not_loaded")
    } else if bypass {
        t!("common.bypassed")
    } else {
        t!("sheets.effect.state_active")
    }
}

/// Only a loaded plugin knows whether it has an editor, so an
/// editor-capable format loads on the way.  LV2 has no editor here, so
/// its unopened slot loads for the controls instead.
pub(crate) fn editor_button(view: &PluginView) -> (Cow<'static, str>, bool) {
    let failed = view.error.is_some();
    if view.has_editor {
        (t!("common.editor"), !failed)
    } else if view.loaded() || failed {
        (t!("common.controls"), false)
    } else if view.format.has_editor_support() {
        (t!("common.editor"), true)
    } else {
        (t!("common.controls"), true)
    }
}

/// The body's note when the effect reports no controls to list.
pub(crate) fn body_note(view: &PluginView) -> Cow<'static, str> {
    if view.error.is_some() {
        t!("sheets.effect.failed_controls")
    } else if !view.loaded() {
        t!("sheets.effect.not_loaded")
    } else if view.has_editor {
        t!("sheets.effect.own_controls")
    } else {
        t!("sheets.effect.no_controls")
    }
}

/// The value a control shows, the plugin's own display first.
pub(crate) fn control_value(parameter: &PluginParamView) -> String {
    if !parameter.display.trim().is_empty() {
        parameter.display.clone()
    } else if parameter.unit.trim().is_empty() {
        format!("{:.0} %", parameter.value * 100.0)
    } else {
        format!("{:.2} {}", parameter.value, parameter.unit)
    }
}

impl RigWerkApp {
    pub(crate) fn effect_sheet(&mut self, ui: &mut egui::Ui, path: usize, index: usize) {
        let views = self.engine_plugin_views(path);
        let Some(view) = views.get(index) else {
            return;
        };
        let name = view.name.clone();
        let format = view.format.label().to_owned();
        let vendor = view.vendor.clone();
        let category = view.category.clone();
        let error = view.error.clone();
        let bypass = view.bypass;
        let has_editor = view.has_editor;
        let loaded = view.loaded();
        let format_can_have_editor = view.format.has_editor_support();
        let parameters = view.parameters.clone();
        let latency = view.latency;
        let rate = if self.snapshot.output_rate > 0 {
            self.snapshot.output_rate
        } else {
            self.sample_rate.max(1)
        };
        let colours = palette(ui.ctx());
        let key = EffectKey {
            path,
            effect: index,
        };
        // The filter belongs to one plugin: a sheet that shows another one
        // drops it, even when the new one takes the same chain position.
        clear_filter_for_other_effect(
            ui,
            (&view.path, view.class_id.as_deref()),
            &mut self.plugin_param_filter,
        );

        let state = state_word(bypass, error.is_some(), loaded);
        let mut mix = view.mix * 100.0;
        let mut reset = false;
        let mut remove = false;
        let mut editor = false;
        let mut changes: Vec<(u32, f64)> = Vec::new();
        let remove_armed = self.confirm_armed(ConfirmAction::RemoveEffect(path, index));

        ui.horizontal(|ui| {
            ui.set_min_height(CONTROL_H);
            ui.spacing_mut().item_spacing.x = 8.0;
            // The plugin's format, maker and category are its own words.
            ui.label(
                RichText::new(format!("{format} · {vendor} · {category}"))
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.text3),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self
                    .remove_button(ui, remove_armed, None)
                    .on_hover_text(&*t!("sheets.effect.remove_hint"))
                    .clicked()
                {
                    remove = true;
                }
                if OutlineButton::new(&t!("sheets.effect.reset"))
                    .enabled(!parameters.is_empty())
                    .disabled_hint(t!("sheets.effect.reset_disabled").to_string())
                    .show(ui)
                    .on_hover_text(&*t!("sheets.effect.reset_hint"))
                    .clicked()
                {
                    reset = true;
                }
                let (label, editor_enabled) = editor_button(view);
                let editor_hint = if error.is_some() {
                    t!("sheets.effect.editor_failed")
                } else if !loaded && format_can_have_editor {
                    t!("sheets.effect.editor_load_first")
                } else if !loaded {
                    t!("sheets.effect.controls_load")
                } else if has_editor {
                    t!("sheets.effect.editor_open")
                } else {
                    t!("sheets.effect.no_editor")
                };
                if OutlineButton::new(&label)
                    .enabled(editor_enabled)
                    .disabled_hint(editor_hint.to_string())
                    .show(ui)
                    .on_hover_text(&*editor_hint)
                    .clicked()
                {
                    editor = true;
                }
            });
        });
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            let ink = if error.is_some() {
                colours.error_text
            } else if !loaded || bypass {
                colours.text3
            } else {
                colours.accent_text
            };
            ui.label(
                RichText::new(&*state)
                    .font(font(Face::SansMedium, TypeRole::Body))
                    .color(ink),
            );
            let latency = if latency == 0 {
                t!("sheets.effect.no_latency").into_owned()
            } else {
                t!(
                    "sheets.effect.latency",
                    time = format_ms(latency as f32 * 1000.0 / rate as f32)
                )
                .into_owned()
            };
            ui.label(
                RichText::new(latency)
                    .font(font(Face::Mono, TypeRole::Secondary))
                    .color(colours.text2),
            )
            .on_hover_text(&*t!("sheets.effect.latency_hover"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{mix:.0} %"))
                        .font(font(Face::Mono, TypeRole::Secondary))
                        .color(if (mix - WET_DEFAULT).abs() < 0.5 {
                            colours.text2
                        } else {
                            colours.accent_text
                        }),
                );
            });
        });
        ui.add_space(2.0);
        let mut wet = mix;
        let slider_w = (ui.available_width() - 120.0).max(80.0);
        let wet_text = format!("{wet:.0} %");
        styled_slider(
            ui,
            &mut wet,
            0.0,
            100.0,
            1.0,
            SliderStyle::named(colours.accent, t!("common.wet"))
                .value(wet_text)
                .width(slider_w)
                .reset(WET_DEFAULT),
        )
        .on_hover_text(&*t!("sheets.effect.wet_hint"));
        mix = wet;

        if let Some(error) = &error {
            ui.add_space(8.0);
            ui.label(
                RichText::new(error)
                    .font(font(Face::Sans, TypeRole::Body))
                    .color(colours.error_text),
            )
            .on_hover_text(&*t!("sheets.effect.plugin_error_hover"));
        }

        ui.add_space(10.0);
        if parameters.is_empty() {
            ui.add_space(6.0);
            ui.label(
                RichText::new(&*body_note(view))
                    .font(font(Face::SansMedium, TypeRole::Body))
                    .color(if error.is_some() {
                        colours.error_text
                    } else {
                        colours.text2
                    }),
            );
        } else {
            controls_header(ui, parameters.len(), &mut self.plugin_param_filter, colours);
            // Below eight controls the field is not drawn, so the filter
            // does not apply either.
            let needle = if parameters.len() >= FILTER_MIN_CONTROLS {
                self.plugin_param_filter.to_lowercase()
            } else {
                String::new()
            };
            let shown: Vec<&PluginParamView> = parameters
                .iter()
                .filter(|parameter| {
                    needle.is_empty() || parameter.name.to_lowercase().contains(&needle)
                })
                .collect();
            ui.add_space(4.0);
            if shown.is_empty() {
                ui.label(
                    RichText::new(
                        t!(
                            "sheets.effect.no_match",
                            name = self.plugin_param_filter.trim()
                        )
                        .into_owned(),
                    )
                    .font(font(Face::Sans, TypeRole::Body))
                    .color(colours.text3),
                );
            } else {
                for parameter in shown {
                    ui.push_id(parameter.id, |ui| {
                        if let Some(value) = control_row(ui, parameter, colours) {
                            changes.push((parameter.id, value));
                        }
                    });
                }
            }
        }

        if remove {
            let _ = self.request_remove_effect(path, index);
            return;
        }
        if reset {
            self.reset_plugin_parameters(key);
        }
        if editor {
            self.open_plugin_editor(index);
        }
        if (mix - view.mix * 100.0).abs() > 0.25 {
            self.set_plugin_mix(index, mix / 100.0);
        }
        for (id, value) in changes {
            self.set_plugin_parameter(key, id, value);
        }
        let _ = name;
    }
}

/// Drops the control filter when the sheet shows another plugin.  The
/// plugin file and class are the identity: the chain position is not, so a
/// removed effect's filter cannot land on whatever takes its place.
fn clear_filter_for_other_effect(ui: &egui::Ui, plugin: (&str, Option<&str>), filter: &mut String) {
    let owner_id = egui::Id::unique("effect-sheet-filter-owner");
    let owner: Option<(String, Option<String>)> = ui.data(|data| data.get_temp(owner_id));
    let same = owner
        .as_ref()
        .is_some_and(|(path, class)| path == plugin.0 && class.as_deref() == plugin.1);
    if same {
        return;
    }
    if owner.is_some() {
        filter.clear();
    }
    ui.data_mut(|data| {
        data.insert_temp(owner_id, (plugin.0.to_owned(), plugin.1.map(str::to_owned)))
    });
}

/// *Controls n* and the filter field from [`FILTER_MIN_CONTROLS`] on.
fn controls_header(ui: &mut egui::Ui, count: usize, filter: &mut String, colours: &Palette) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(t!("sheets.effect.controls_count", count = count).into_owned())
                .font(font(Face::SansMedium, TypeRole::Secondary))
                .color(colours.text3),
        );
        if count >= FILTER_MIN_CONTROLS {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                TextField::new(filter, &t!("sheets.effect.find"))
                    .hint(&t!("sheets.effect.find_hint"))
                    .width(220.0)
                    .show(ui);
            });
        }
    });
}

/// One control: name, its switch or slider, and the value the plugin
/// shows.  `None` while it is unchanged.
fn control_row(ui: &mut egui::Ui, parameter: &PluginParamView, colours: &Palette) -> Option<f64> {
    let mut changed = None;
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), ROW_H),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_height(ROW_H);
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.allocate_ui_with_layout(
                Vec2::new(LABEL_W, ROW_H),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_width(LABEL_W);
                    let name_font = font(Face::Sans, TypeRole::Body);
                    let shown = crate::ui::widgets::fit_text(
                        ui,
                        &parameter.name,
                        &name_font,
                        (LABEL_W - 4.0).max(8.0),
                    );
                    ui.add(
                        egui::Label::new(RichText::new(shown).font(name_font).color(
                            if parameter.read_only {
                                colours.text3
                            } else {
                                colours.text2
                            },
                        ))
                        .truncate(),
                    )
                    .on_hover_text(&parameter.name);
                },
            );
            if parameter.step_count == 1 {
                let on = parameter.value >= 0.5;
                let width = (ui.available_width() - VALUE_W - 8.0).max(40.0);
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(width, ROW_H), Sense::click());
                let enabled = !parameter.read_only;
                let (fill, stroke, ink) = control_face(
                    colours,
                    on,
                    enabled && response.hovered(),
                    enabled && response.is_pointer_button_down_on(),
                    colours.slot,
                    if enabled {
                        colours.text2
                    } else {
                        colours.text3
                    },
                );
                ui.painter().rect_filled(rect, CornerRadius::same(4), fill);
                ui.painter().rect_stroke(
                    rect,
                    CornerRadius::same(4),
                    Stroke::new(1.0, stroke),
                    egui::StrokeKind::Inside,
                );
                let switch = if on {
                    t!("common.on")
                } else {
                    t!("common.off")
                };
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    switch.as_ref(),
                    font(Face::SansMedium, TypeRole::Body),
                    ink,
                );
                row_info(
                    &response,
                    egui::Role::CheckBox,
                    enabled,
                    &parameter.name,
                    Some(on),
                    None,
                );
                let response = if enabled {
                    response
                } else {
                    disabled_reason(response, &t!("sheets.effect.read_only"))
                };
                if response.clicked() && enabled {
                    changed = Some(if on { 0.0 } else { 1.0 });
                }
            } else {
                let step = if parameter.step_count > 1 {
                    1.0 / f64::from(parameter.step_count)
                } else {
                    0.002
                };
                let mut value = parameter.value as f32;
                let slider_w = (ui.available_width() - VALUE_W - 8.0).max(80.0);
                let response = ui
                    .add_enabled_ui(!parameter.read_only, |ui| {
                        styled_slider(
                            ui,
                            &mut value,
                            0.0,
                            1.0,
                            step as f32,
                            SliderStyle::named(colours.accent, parameter.name.as_str())
                                .value(control_value(parameter))
                                .width(slider_w)
                                .reset(parameter.default as f32),
                        )
                    })
                    .inner;
                let response = if parameter.read_only {
                    disabled_reason(response, &t!("sheets.effect.read_only"))
                } else {
                    response
                };
                if response.changed() {
                    changed = Some(f64::from(value));
                }
            }
            ui.allocate_ui_with_layout(
                Vec2::new(VALUE_W, ROW_H),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.set_width(VALUE_W);
                    let shown = control_value(parameter);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&shown)
                                .font(font(Face::Mono, TypeRole::Secondary))
                                .color(if (parameter.value - parameter.default).abs() > 0.0005 {
                                    colours.accent_text
                                } else {
                                    colours.text2
                                }),
                        )
                        .truncate(),
                    )
                    .on_hover_text(
                        t!(
                            "sheets.effect.default_value",
                            shown = shown,
                            default = format!("{:.0}", parameter.default * 100.0)
                        )
                        .into_owned(),
                    );
                },
            );
        },
    );
    changed
}

#[cfg(test)]
mod tests;

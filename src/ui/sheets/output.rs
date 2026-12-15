//! The output sheet.  It changes routing and levels, never the device.
//! The clock output's rate and buffer stay in Setup.  Click channels and
//! the align switch are device settings, not path maps.

use eframe::egui;
use egui::{Align, CornerRadius, Layout, RichText, Sense, Stroke, Vec2};

use crate::app::output_devices::MapEdit;
use crate::app::output_devices::{OutputBadge, OutputDeviceRow};
use crate::app::screen::{format_ms, ConfirmAction};
use crate::app::settings::{
    bridge_buffer_from_pref, BRIDGE_BUFFER_MS_MAX, BRIDGE_BUFFER_MS_MIN, DEFAULT_BRIDGE_BUFFER_MS,
};
use crate::app::{LogTone, RigWerkApp};
use crate::ui::fonts::Face;
use crate::ui::theme::{control_face, font, palette, Palette, TypeRole};
use crate::ui::widgets::{
    asio_panel_chip, chip, finish_clickable_surface, format_db, heading, horizontal_meter,
    level_row, row_info, segmented, styled_slider, SliderStyle, ROW_H, VALUE_W,
};
use rigwerk_audio::{
    BufferMode, MapPreset, MixSide, OutputDeviceSettings, UnusedChannels, DEVICE_LEVEL_MAX_DB,
    DEVICE_LEVEL_MIN_DB, MAX_OUTPUT_CHANNELS, PATH_TRIM_MAX_MS,
};

use crate::ui::widgets::OutlineButton;

const CELL: f32 = 22.0;
const CHANNEL_W: f32 = 34.0;
/// Below this the two columns stack.
const MIN_TWO_COLUMNS_W: f32 = 760.0;
/// Gain reduction the bar spans.
const LIMITER_RANGE_DB: f32 = 12.0;

fn map_preset_label(preset: MapPreset) -> std::borrow::Cow<'static, str> {
    match preset {
        MapPreset::Stereo12 => t!("sheets.output.preset_stereo12"),
        MapPreset::Stereo34 => t!("sheets.output.preset_stereo34"),
        MapPreset::BothPairs => t!("sheets.output.preset_both_pairs"),
        MapPreset::MonoToAll => t!("sheets.output.preset_mono_to_all"),
        MapPreset::Swap => t!("sheets.output.preset_swap"),
        MapPreset::Clear => t!("common.clear"),
    }
}

impl RigWerkApp {
    /// `0` is the clock output.
    pub(crate) fn output_sheet(&mut self, ui: &mut egui::Ui, device: usize) {
        let rows = self.output_device_rows();
        let Some(row) = rows.get(device).cloned() else {
            return;
        };
        let Some(settings) = self.device_settings().get(device).copied().copied() else {
            return;
        };
        let colours = palette(ui.ctx());
        let badge = self.output_badge(device);
        let buffer = self.output_buffer_line(device);
        let levels: Vec<f32> = match row.extra_output_index {
            None => self
                .meters
                .out_channels
                .iter()
                .take(row.channels)
                .copied()
                .collect(),
            Some(index) => self
                .meters
                .extra_output_channels
                .get(index)
                .map(|levels| levels.iter().take(row.channels).copied().collect())
                .unwrap_or_default(),
        };
        let mut level = settings.level_db;
        let mut mute = settings.mute;
        let mut remove = false;
        let mut edits: Vec<MapEdit> = Vec::new();
        let mut enable_virtual = None;
        let remove_action = row.extra_output_index.map(ConfirmAction::RemoveExtraOutput);
        let remove_armed = remove_action.is_some_and(|action| self.confirm_armed(action));

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            badge_word(ui, badge, colours);
            ui.label(
                RichText::new(t!(
                    "sheets.output.channels",
                    channels = row.channels,
                    backend = row.backend
                ))
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if remove_action.is_some()
                    && self
                        .remove_button(ui, remove_armed, None)
                        .on_hover_text(t!("sheets.output.remove_hint"))
                        .clicked()
                {
                    remove = true;
                }
                if row.clock {
                    let side = rigwerk_audio::AsioPanelSide::Output;
                    if let Some(ready) = self.driver_panel(side) {
                        if asio_panel_chip(
                            ui,
                            ready,
                            &t!("common.driver_panel"),
                            false,
                            &t!("sheets.output.driver_panel_off"),
                            &t!("sheets.output.driver_panel_hover"),
                        ) {
                            self.request_asio_panel(side);
                        }
                    }
                }
            });
        });
        ui.label(
            RichText::new(buffer)
                .font(font(Face::Mono, TypeRole::Secondary))
                .color(colours.text2),
        );
        if row.missing {
            ui.label(
                RichText::new(t!("sheets.output.missing"))
                    .font(font(Face::SansMedium, TypeRole::Body))
                    .color(colours.warn),
            );
        }
        ui.add_space(8.0);

        let width = ui.available_width();
        if width >= MIN_TWO_COLUMNS_W {
            let column = (width - 24.0) / 2.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                ui.allocate_ui_with_layout(
                    Vec2::new(column, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(column);
                        meters(ui, &levels, row.channels, &row.name, colours);
                        ui.add_space(8.0);
                        level_row(
                            ui,
                            &mut level,
                            DEVICE_LEVEL_MIN_DB,
                            DEVICE_LEVEL_MAX_DB,
                            colours.accent,
                            &t!("sheets.output.level_hint"),
                            colours,
                        );
                        ui.add_space(4.0);
                        if chip(ui, &mut mute, &t!("common.mute"))
                            .on_hover_text(t!("sheets.output.mute_hint"))
                            .changed()
                        {
                            self.set_output_mute(device, mute);
                        }
                        ui.add_space(8.0);
                        limiter(ui, row.reduction_db, colours);
                        ui.add_space(12.0);
                        self.loudness_section(ui, device, &row);
                        ui.add_space(12.0);
                        self.clock_and_paths(ui, device, &row, &settings, &mut edits);
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(column, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(column);
                        self.channel_map(ui, device, &row, &settings, &mut edits);
                        ui.add_space(12.0);
                        self.output_kind(ui, &row, &mut enable_virtual);
                    },
                );
            });
        } else {
            meters(ui, &levels, row.channels, &row.name, colours);
            ui.add_space(8.0);
            level_row(
                ui,
                &mut level,
                DEVICE_LEVEL_MIN_DB,
                DEVICE_LEVEL_MAX_DB,
                colours.accent,
                &t!("sheets.output.level_hint"),
                colours,
            );
            ui.add_space(4.0);
            if chip(ui, &mut mute, &t!("common.mute"))
                .on_hover_text(t!("sheets.output.mute_hint"))
                .changed()
            {
                self.set_output_mute(device, mute);
            }
            ui.add_space(8.0);
            limiter(ui, row.reduction_db, colours);
            ui.add_space(12.0);
            self.loudness_section(ui, device, &row);
            ui.add_space(12.0);
            self.channel_map(ui, device, &row, &settings, &mut edits);
            ui.add_space(12.0);
            self.clock_and_paths(ui, device, &row, &settings, &mut edits);
            ui.add_space(12.0);
            self.output_kind(ui, &row, &mut enable_virtual);
        }

        for edit in edits {
            self.apply_map_edit(device, edit);
        }
        if (level - settings.level_db).abs() > 0.05 {
            self.set_output_level(device, level);
        }
        if let Some(on) = enable_virtual {
            if let Some(index) = row.extra_output_index {
                self.set_extra_output_virtual(index, on);
            }
        }
        if remove {
            if let Some(index) = row.extra_output_index {
                if self.request_remove_extra_output(index) {
                    self.push_log(format!("{} removed.", row.name), LogTone::Amber);
                    self.close_sheet();
                }
            }
        }
    }

    fn loudness_section(&mut self, ui: &mut egui::Ui, device: usize, row: &OutputDeviceRow) {
        let colours = palette(ui.ctx());
        heading(ui, &t!("sheets.output.loudness"), colours);
        let reading = row.loudness;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (name, value) in [
                (t!("sheets.output.short_term"), reading.short_term_lufs),
                (t!("sheets.output.momentary"), reading.momentary_lufs),
                (t!("sheets.output.integrated"), reading.integrated_lufs),
            ] {
                ui.label(
                    RichText::new(name)
                        .font(font(Face::Mono, TypeRole::GridHeader))
                        .color(colours.text3),
                );
                ui.label(
                    RichText::new(if value > rigwerk_audio::SILENCE_LUFS {
                        format!("{value:.1}")
                    } else {
                        "—".to_owned()
                    })
                    .font(font(Face::Mono, TypeRole::Secondary))
                    .color(colours.text),
                );
            }
            ui.label(
                RichText::new("LUFS")
                    .font(font(Face::Mono, TypeRole::GridHeader))
                    .color(colours.text3),
            );
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let slider_w = (ui.available_width() - VALUE_W - 8.0).max(80.0);
            let mut target = row.settings.loudness.target_lufs;
            let target_text = format!("{target:.1} LUFS");
            let response = styled_slider(
                ui,
                &mut target,
                rigwerk_audio::LOUDNESS_TARGET_MIN_LUFS,
                rigwerk_audio::LOUDNESS_TARGET_MAX_LUFS,
                0.5,
                SliderStyle::named(colours.accent, t!("sheets.output.loudness_target"))
                    .value(target_text)
                    .width(slider_w)
                    .reset(rigwerk_audio::LOUDNESS_TARGET_DEFAULT_LUFS),
            )
            .on_hover_text(t!("sheets.output.loudness_target_hint"));
            if response.changed() {
                self.set_output_loudness_target(device, target);
            }
            ui.allocate_ui_with_layout(
                Vec2::new(VALUE_W, ROW_H),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.set_width(VALUE_W);
                    ui.label(
                        RichText::new(format!("{target:.1} LUFS"))
                            .font(font(Face::Mono, TypeRole::Secondary))
                            .color(colours.text),
                    );
                },
            );
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                RichText::new(t!("sheets.output.output_trim"))
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.text2),
            );
            let mut trim = row.settings.loudness.trim_db;
            let response = ui.add(
                egui::DragValue::new(&mut trim)
                    .speed(0.1)
                    .range(
                        -rigwerk_audio::LOUDNESS_TRIM_MAX_DB..=rigwerk_audio::LOUDNESS_TRIM_MAX_DB,
                    )
                    .custom_formatter(|value, _| format_db(value as f32, 1)),
            );
            row_info(
                &response,
                egui::Role::Slider,
                true,
                t!("sheets.output.output_trim"),
                None,
                Some(format_db(trim, 1)),
            );
            let mut commit = (trim - row.settings.loudness.trim_db).abs() > 0.001;
            if response.double_clicked() {
                trim = 0.0;
                commit = true;
            }
            if commit {
                self.set_output_trim(device, trim);
            }
            if self.is_learning_loudness(device) {
                ui.label(
                    RichText::new(t!("sheets.output.learning"))
                        .font(font(Face::Sans, TypeRole::Secondary))
                        .color(colours.warn),
                );
            } else if OutlineButton::new(&t!("sheets.output.learn"))
                .show(ui)
                .on_hover_text(t!("sheets.output.learn_hint"))
                .clicked()
            {
                self.start_output_learn(device);
            }
            if row.settings.loudness.trim_db.abs() >= 0.05
                && OutlineButton::new(&t!("common.clear"))
                    .show(ui)
                    .on_hover_text(t!("sheets.output.clear_hint"))
                    .clicked()
            {
                self.clear_output_learn(device);
            }
            if OutlineButton::new(&t!("common.reset"))
                .show(ui)
                .on_hover_text(t!("sheets.output.reset_hint"))
                .clicked()
            {
                self.reset_output_loudness(device);
            }
        });
        let trim = row.settings.loudness.trim_db;
        let note = if trim.abs() < 0.05 {
            t!("sheets.output.no_trim")
        } else {
            match self.output_trim_origin(device) {
                crate::app::output_devices::OutputTrimOrigin::Learned { lufs } => {
                    t!("sheets.output.learned_at", lufs = format!("{lufs:.1}"))
                }
                crate::app::output_devices::OutputTrimOrigin::None
                | crate::app::output_devices::OutputTrimOrigin::Hand => {
                    t!("sheets.output.set_by_hand")
                }
            }
        };
        ui.label(
            RichText::new(note)
                .font(font(Face::Sans, TypeRole::GridHeader))
                .color(colours.text3),
        );
    }

    fn clock_and_paths(
        &mut self,
        ui: &mut egui::Ui,
        device: usize,
        row: &OutputDeviceRow,
        settings: &OutputDeviceSettings,
        edits: &mut Vec<MapEdit>,
    ) {
        let colours = palette(ui.ctx());
        let infos = self.path_infos();
        let reaching: Vec<usize> = infos
            .iter()
            .filter(|info| self.path_reaches_device(info.slot, device))
            .map(|info| info.slot)
            .collect();
        let alignment = self.device_alignment(device);
        heading(ui, &t!("sheets.output.paths_here"), colours);
        if reaching.is_empty() {
            ui.label(
                RichText::new(t!("sheets.output.nothing_plays"))
                    .font(font(Face::SansMedium, TypeRole::Body))
                    .color(colours.warn),
            );
            return;
        }
        for slot in &reaching {
            let Some(info) = infos.iter().find(|info| info.slot == *slot) else {
                continue;
            };
            let entry = settings.path_map[*slot];
            let arriving = alignment
                .as_ref()
                .and_then(|alignment| alignment.arrival_ms[*slot]);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(
                    dot.center(),
                    4.0,
                    colours.path[info.colour_index as usize % colours.path.len()],
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(&info.name)
                            .font(font(Face::Sans, TypeRole::Body))
                            .color(colours.text2),
                    )
                    .truncate(),
                )
                .on_hover_text(&info.name);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(match arriving {
                            Some(ms) => t!("sheets.output.arrives", time = format_ms(ms)),
                            None => t!("sheets.output.not_aligned"),
                        })
                        .font(font(Face::Mono, TypeRole::GridHeader))
                        .color(match arriving {
                            Some(_) => colours.text3,
                            None => colours.warn,
                        }),
                    )
                    .on_hover_text(t!("sheets.output.arrival_hint"));
                });
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let mut level_db = entry.level_db;
                let response = ui.add(
                    egui::DragValue::new(&mut level_db)
                        .speed(0.1)
                        .range(rigwerk_audio::PATH_LEVEL_MIN_DB..=rigwerk_audio::PATH_LEVEL_MAX_DB)
                        .custom_formatter(|value, _| format_db(value as f32, 1)),
                );
                row_info(
                    &response,
                    egui::Role::Slider,
                    true,
                    t!(
                        "sheets.output.path_level",
                        path = info.name,
                        output = row.name
                    ),
                    None,
                    Some(format_db(level_db, 1)),
                );
                if (level_db - entry.level_db).abs() > 0.001 {
                    edits.push(MapEdit::Level {
                        slot: *slot,
                        level_db,
                        commit: true,
                    });
                }
                let mut invert = entry.invert;
                if chip(ui, &mut invert, &t!("sheets.output.polarity"))
                    .on_hover_text(t!("sheets.output.polarity_hint"))
                    .changed()
                {
                    edits.push(MapEdit::Invert {
                        slot: *slot,
                        invert,
                    });
                }
                let mut trim_ms = entry.trim_ms;
                let response = ui.add(
                    egui::DragValue::new(&mut trim_ms)
                        .speed(0.05)
                        .range(-PATH_TRIM_MAX_MS..=PATH_TRIM_MAX_MS)
                        .suffix(" ms"),
                );
                row_info(
                    &response,
                    egui::Role::Slider,
                    true,
                    t!(
                        "sheets.output.path_trim",
                        path = info.name,
                        output = row.name
                    ),
                    None,
                    Some(format!("{trim_ms:+.1} ms")),
                );
                if (trim_ms - entry.trim_ms).abs() > 0.0005 {
                    edits.push(MapEdit::Trim {
                        slot: *slot,
                        trim_ms,
                        commit: true,
                    });
                }
            });
        }
        ui.add_space(8.0);
        let align = settings.align;
        let mut choice = usize::from(!align);
        let align_on = t!("sheets.output.align_on");
        let align_off = t!("sheets.output.align_off");
        let response = segmented(ui, &mut choice, &[&align_on, &align_off]);
        if response.changed() {
            edits.push(MapEdit::Align(choice == 0));
        }
        let summary = match (alignment.as_ref(), align) {
            (Some(alignment), true) => match alignment.waits_for {
                Some(slot) => infos
                    .iter()
                    .find(|info| info.slot == slot)
                    .map(|info| t!("sheets.output.waits_for", path = info.name).to_string()),
                None => Some(t!("sheets.output.arrives_together").to_string()),
            },
            (Some(alignment), false) if reaching.len() >= 2 => {
                alignment.spread_ms(&reaching).map(|ms| {
                    t!("sheets.output.align_off_summary", ms = format!("{ms:.1}")).to_string()
                })
            }
            _ => None,
        };
        if let Some(summary) = summary {
            ui.label(
                RichText::new(summary)
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.text3),
            );
        }
    }

    fn channel_map(
        &mut self,
        ui: &mut egui::Ui,
        device: usize,
        row: &OutputDeviceRow,
        settings: &OutputDeviceSettings,
        edits: &mut Vec<MapEdit>,
    ) {
        let colours = palette(ui.ctx());
        let channels = row.channels.clamp(1, MAX_OUTPUT_CHANNELS);
        let slots: Vec<(usize, String, u8)> = self
            .path_slots()
            .into_iter()
            .filter_map(|slot| {
                let path = self.paths.get(slot).and_then(Option::as_ref)?;
                Some((slot, path.name.clone(), path.colour))
            })
            .collect();
        heading(ui, &t!("sheets.output.channel_map"), colours);
        let mut click_edit: Option<(usize, bool)> = None;
        egui::Grid::new(("output_sheet_map", device))
            .spacing(Vec2::new(4.0, 4.0))
            .show(ui, |ui| {
                ui.label("");
                for channel in 0..channels {
                    ui.allocate_ui_with_layout(
                        Vec2::new(CHANNEL_W, CELL),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new(format!("{}", channel + 1))
                                    .font(font(Face::Mono, TypeRole::GridHeader))
                                    .color(colours.text3),
                            );
                        },
                    );
                }
                ui.end_row();
                for (slot, name, _) in &slots {
                    let entry = settings.path_map[*slot];
                    for (side, letter) in [(MixSide::L, "L"), (MixSide::R, "R")] {
                        ui.label(
                            RichText::new(format!("{name} {letter}"))
                                .font(font(Face::Sans, TypeRole::GridHeader))
                                .color(colours.text2),
                        );
                        for channel in 0..channels {
                            let on = entry.map.routes(side, channel);
                            let cell_name = t!(
                                "sheets.output.map_cell",
                                path = name,
                                side = letter,
                                channel = channel + 1
                            )
                            .to_string();
                            let response = map_cell(ui, on, &cell_name, colours);
                            if response.on_hover_text(cell_name).clicked() {
                                edits.push(MapEdit::Cell {
                                    slot: *slot,
                                    side,
                                    channel,
                                    on: !on,
                                });
                            }
                        }
                        ui.end_row();
                    }
                }
                ui.label(
                    RichText::new(t!("sheets.output.click_row"))
                        .font(font(Face::Sans, TypeRole::GridHeader))
                        .color(colours.warn),
                );
                for channel in 0..channels {
                    let on = settings.click_mask & (1 << channel) != 0;
                    let cell_name =
                        t!("sheets.output.metronome_cell", channel = channel + 1).to_string();
                    let response = map_cell(ui, on, &cell_name, colours);
                    if response.on_hover_text(cell_name).clicked() {
                        click_edit = Some((channel, !on));
                    }
                }
                ui.end_row();
            });
        ui.label(
            RichText::new(t!("sheets.output.map_caption"))
                .font(font(Face::Sans, TypeRole::GridHeader))
                .color(colours.text3),
        );

        ui.add_space(8.0);
        heading(ui, &t!("sheets.output.map_presets"), colours);
        let mut preset_path = self
            .routing_preset_path
            .filter(|slot| slots.iter().any(|(have, _, _)| have == slot))
            .or_else(|| slots.first().map(|(slot, _, _)| *slot))
            .unwrap_or(0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (slot, name, _) in &slots {
                let mut on = *slot == preset_path;
                if chip(ui, &mut on, name)
                    .on_hover_text(t!("sheets.output.preset_path_hint"))
                    .changed()
                {
                    preset_path = *slot;
                }
            }
        });
        self.routing_preset_path = Some(preset_path);
        let mut preset: Option<MapPreset> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for option in MapPreset::available(channels) {
                if chip(ui, &mut false, &map_preset_label(*option)).clicked() {
                    preset = Some(*option);
                }
            }
        });
        if let Some(preset) = preset {
            let entry = settings.path_map[preset_path];
            edits.push(MapEdit::Map {
                slot: preset_path,
                map: entry.map.with_preset(preset, channels),
            });
        }
        if channels >= 4
            && OutlineButton::new(&t!("sheets.output.metronome_on_34"))
                .show(ui)
                .on_hover_text(t!("sheets.output.metronome_on_34_hint"))
                .clicked()
        {
            self.apply_click_pair(device);
        }

        ui.add_space(8.0);
        heading(ui, &t!("sheets.output.channels_nothing_plays"), colours);
        let mut unused = settings.unused == UnusedChannels::MonoCopy;
        if chip(ui, &mut unused, &t!("sheets.output.mono_copy"))
            .on_hover_text(t!("sheets.output.mono_copy_hint"))
            .changed()
        {
            edits.push(MapEdit::Unused(if unused {
                UnusedChannels::MonoCopy
            } else {
                UnusedChannels::Silent
            }));
        }
        if let Some((channel, on)) = click_edit {
            self.set_click_channel(device, channel, on);
        }
    }

    fn output_kind(
        &mut self,
        ui: &mut egui::Ui,
        row: &OutputDeviceRow,
        enable_virtual: &mut Option<bool>,
    ) {
        let colours = palette(ui.ctx());
        heading(ui, &t!("common.output"), colours);
        if row.clock {
            ui.label(
                RichText::new(t!("sheets.output.clock_in_setup"))
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.text3),
            );
            return;
        }
        let Some(index) = row.extra_output_index else {
            return;
        };
        if row.virtual_output {
            let on = self
                .extra_outputs
                .get(index)
                .is_some_and(|pref| pref.virtual_output_on);
            let mut choice = usize::from(!on);
            let on_label = t!("common.on");
            let off_label = t!("common.off");
            if segmented(ui, &mut choice, &[&on_label, &off_label]).changed() {
                *enable_virtual = Some(choice == 0);
            }
            ui.label(
                RichText::new(if self.pipewire_extra_outputs_enabled() {
                    t!("sheets.output.virtual_pipewire")
                } else {
                    t!("sheets.output.virtual_vb")
                })
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
            );
            return;
        }
        if self.pipewire_extra_outputs_enabled() {
            ui.label(
                RichText::new(t!("sheets.output.in_graph"))
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.text3),
            );
            return;
        }
        let Some(pref) = self.extra_outputs.get(index) else {
            return;
        };
        let mut mode = bridge_buffer_from_pref(pref.bridge_buffer_mode);
        let mut ms = pref.bridge_buffer_ms;
        let mut choice = match mode {
            BufferMode::Auto => 0,
            BufferMode::Minimum => 1,
            BufferMode::Fixed => 2,
        };
        let mut chosen_mode = None;
        let auto = t!("common.auto");
        let minimum = t!("common.minimum");
        let fixed = t!("common.fixed");
        if segmented(ui, &mut choice, &[&auto, &minimum, &fixed]).changed() {
            mode = match choice {
                0 => BufferMode::Auto,
                1 => BufferMode::Minimum,
                _ => BufferMode::Fixed,
            };
            chosen_mode = Some(mode);
        }
        let mut chosen_ms = None;
        if mode == BufferMode::Fixed {
            let response = styled_slider(
                ui,
                &mut ms,
                BRIDGE_BUFFER_MS_MIN,
                BRIDGE_BUFFER_MS_MAX,
                0.0,
                SliderStyle::named(colours.accent, t!("common.bridge_buffer"))
                    .format(|value| format!("{value:.1} ms"))
                    .unit(" ms")
                    .editable()
                    .reset(DEFAULT_BRIDGE_BUFFER_MS),
            );
            if response.changed() {
                chosen_ms = Some(ms);
            }
        }
        if let Some(mode) = chosen_mode {
            self.set_extra_output_bridge_buffer_mode(index, mode);
        }
        if let Some(ms) = chosen_ms {
            self.set_extra_output_bridge_buffer_ms(index, ms);
        }
        ui.label(
            RichText::new(t!("sheets.output.bridge_buffer_note"))
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text3),
        );
    }
}

fn badge_word(ui: &mut egui::Ui, badge: OutputBadge, colours: &Palette) {
    let ink = if badge.warns() {
        colours.warn
    } else {
        colours.text2
    };
    let label = badge.label();
    let text_font = font(Face::SansMedium, TypeRole::GridHeader);
    let width = crate::ui::widgets::text_width(ui, &label, &text_font).max(52.0) + 12.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(3), colours.slot);
    if badge.warns() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.0, colours.warn),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        &label,
        text_font,
        ink,
    );
    row_info(
        &response,
        egui::Role::Label,
        true,
        badge.label(),
        None,
        None,
    );
}

fn meters(ui: &mut egui::Ui, levels: &[f32], channels: usize, device: &str, colours: &Palette) {
    heading(ui, &t!("sheets.output.meters"), colours);
    for channel in 0..channels.min(MAX_OUTPUT_CHANNELS) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(
                RichText::new(format!("Out {}", channel + 1))
                    .font(font(Face::Mono, TypeRole::GridHeader))
                    .color(colours.text3),
            );
            let level = levels.get(channel).copied().unwrap_or(0.0);
            horizontal_meter(
                ui,
                level,
                &t!(
                    "sheets.output.meter",
                    device = device,
                    channel = channel + 1
                ),
            );
        });
    }
}

fn limiter(ui: &mut egui::Ui, reduction_db: f32, colours: &Palette) {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 4.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(1), colours.well);
    let reduction = reduction_db.abs().min(LIMITER_RANGE_DB);
    if reduction > 0.05 {
        let filled = egui::Rect::from_min_size(
            rect.min,
            Vec2::new(rect.width() * reduction / LIMITER_RANGE_DB, rect.height()),
        );
        ui.painter()
            .rect_filled(filled, CornerRadius::same(1), colours.meter_hot);
    }
    row_info(
        &response,
        egui::Role::Meter,
        true,
        t!("common.limiter_reduction"),
        None,
        Some(format!("{reduction:.1} dB")),
    );
    let _ = response.on_hover_text(t!(
        "sheets.output.limiter_hover",
        value = format!("{reduction:.1}")
    ));
}

fn map_cell(ui: &mut egui::Ui, on: bool, name: &str, colours: &Palette) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(CELL), Sense::click());
    let (fill, stroke, _) = control_face(
        colours,
        on,
        response.hovered(),
        response.is_pointer_button_down_on(),
        colours.slot,
        colours.text,
    );
    ui.painter().rect_filled(rect, CornerRadius::same(3), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(3),
        Stroke::new(1.0, stroke),
        egui::StrokeKind::Inside,
    );
    if on {
        ui.painter()
            .circle_filled(rect.center(), 3.5, colours.accent);
    }
    finish_clickable_surface(
        ui,
        &response,
        rect,
        egui::Role::CheckBox,
        true,
        name,
        Some(on),
        None,
    );
    response
}

#[cfg(test)]
mod tests;

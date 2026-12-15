//! The window shell: title bar, status bar, banner, and the sheet and
//! drawer hosts.

use std::time::Instant;

use eframe::egui;
use egui::{Align, CornerRadius, Layout, Margin, RichText, Stroke, Vec2};

use crate::app::budget::HeardEstimate;
use crate::app::issues::StopReason;
use crate::app::screen::{format_ms, Drawer, SetupSection, Sheet, SHEET_MIN};
use crate::app::settings::rate_label;
use crate::app::{Page, RigWerkApp};
use crate::ui::theme::{
    font, palette, tune_bridge_button_visuals, tune_ghost_toggle, tune_ghost_visuals, Face,
    TypeRole,
};
use crate::ui::widgets::{
    engine_state_label, navigation_tabs, navigation_width, palette_focus, row_info, text_width,
};
use rigwerk_audio::EngineState;

const DRAWER_W: f32 = 460.0;
/// How far the sheet's resize handle reaches, above the edge and inside.
const GRAB: f32 = 10.0;
/// The sheet's click blocker and the drawer's scrim take a click so the page
/// below does not, but they are not controls: no Tab stop and no hand.
const OVERLAY_BLOCKER: egui::Sense = egui::Sense::CLICK;

/// The gap the title bar puts between its items.
const BAR_GAP: f32 = 6.0;
/// The bridge's state dot and the bar's control height.
const STATE_DOT: f32 = 8.0;
const BAR_CONTROL_H: f32 = 32.0;
/// The smallest control and the arrow beside it, in points.
const BAR_BUTTON_MIN: f32 = 32.0;
const BAR_ARROW_MIN: f32 = 22.0;
const BAR_DIVIDER_W: f32 = 9.0;

/// The measured widths the bar chooses from.  `core` is every item that
/// never drops, its own gaps included; the session label, the latency
/// readout and the beat number are measured apart so the choice is pure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TitleBarWidths {
    pub(crate) available: f32,
    pub(crate) core: f32,
    pub(crate) session: f32,
    pub(crate) latency: f32,
    /// The width the beat number adds to the metronome label.
    pub(crate) beat: f32,
    /// The narrowest the session button may draw: its ellipsis plus padding,
    /// or the bar's minimum button width.
    pub(crate) session_floor: f32,
}

/// What the bar shows of its three droppable items.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TitleBarFit {
    /// The widest the session label may be.
    pub(crate) session: f32,
    pub(crate) show_beat: bool,
    pub(crate) show_latency: bool,
}

/// The session name goes first, then the beat, then the latency.  A name
/// that still has room keeps it, so only a name longer than the room is
/// shortened.
pub(crate) fn title_bar_fit(widths: TitleBarWidths) -> TitleBarFit {
    let room = |beat: bool, latency: bool| {
        widths.available
            - widths.core
            - if latency { widths.latency } else { 0.0 }
            - if beat { widths.beat } else { 0.0 }
    };
    let show_beat = room(true, true) >= widths.session_floor;
    let show_latency = room(false, true) >= widths.session_floor;
    let room = room(show_beat, show_latency);
    let session = if room >= widths.session_floor {
        widths.session.min(room)
    } else {
        0.0
    };
    TitleBarFit {
        session,
        show_beat,
        show_latency,
    }
}

impl RigWerkApp {
    pub(crate) fn title_bar(&mut self, ui: &mut egui::Ui, heard: &HeardEstimate) {
        let colours = palette(ui.ctx());
        let labels = [
            t!("shell.title.mixer"),
            t!("shell.title.board"),
            t!("shell.title.tuner"),
            t!("common.setup"),
        ];
        let labels = labels.each_ref().map(AsRef::as_ref);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = BAR_GAP;
            ui.set_height(BAR_CONTROL_H);
            let fit = title_bar_fit(self.title_bar_widths(ui, heard, &labels));
            let about = t!("common.about_rigwerk").into_owned();
            if ghost_button(
                ui,
                RichText::new("RigWerk")
                    .font(font(Face::SansSemibold, TypeRole::Title))
                    .color(colours.text),
            )
            .on_hover_text(&about)
            .clicked()
            {
                self.open_about();
            }
            if fit.session > 0.0 {
                self.session_button(ui, fit.session);
            } else {
                self.chrome.open_session_menu = false;
                self.chrome.session_draft = None;
            }
            title_bar_divider(ui);
            self.bridge_control(ui);
            if fit.show_latency {
                self.latency_readout(ui, heard);
            }
            self.record_control(ui);
            self.metronome_control(ui, fit.show_beat);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.mute_button(ui);
                title_bar_divider(ui);
                self.title_navigation(ui, &labels);
            });
        });
    }

    fn title_navigation(&mut self, ui: &mut egui::Ui, labels: &[&str; 4]) {
        let mut selected = match self.page {
            Page::Console => usize::from(self.chrome.board),
            Page::Tuner => 2,
            Page::Setup => 3,
        };
        let response = navigation_tabs(ui, &mut selected, labels);
        if response.clicked() || response.changed() {
            match selected {
                0 | 1 => {
                    self.chrome.board = selected == 1;
                    self.set_page(Page::Console);
                }
                2 if self.page == Page::Tuner => self.set_page(Page::Console),
                2 => self.set_page(Page::Tuner),
                _ if self.page == Page::Setup => self.close_setup(),
                _ => self.open_setup(SetupSection::Devices),
            }
        }
    }

    /// Every label the bar shows now, in the fonts it draws them with.  The
    /// gaps count the separators once each; the latency carries its own, so
    /// hiding it drops both.
    fn title_bar_widths(
        &self,
        ui: &egui::Ui,
        heard: &HeardEstimate,
        labels: &[&str; 4],
    ) -> TitleBarWidths {
        let control_font = font(Face::Sans, TypeRole::Control);
        let title_font = font(Face::SansSemibold, TypeRole::Title);
        let secondary_font = font(Face::Mono, TypeRole::Secondary);
        let pad = ui.spacing().button_padding.x * 2.0;
        let button = |label: &str, font: &egui::FontId| {
            (text_width(ui, label, font) + pad).max(BAR_BUTTON_MIN)
        };
        let arrow = |label: &str| (text_width(ui, label, &control_font) + pad).max(BAR_ARROW_MIN);

        let beat = self.metronome_label(true);
        let plain = self.metronome_label(false);
        let mute = if self.mute {
            t!("shell.title.muted").into_owned()
        } else {
            t!("common.mute").into_owned()
        };
        let items = [
            text_width(ui, "RigWerk", &title_font) + pad,
            BAR_DIVIDER_W,
            STATE_DOT,
            bridge_state_width(ui),
            bridge_button_width(ui),
            button(&self.record_label(), &control_font),
            arrow("▾"),
            button(&plain, &control_font),
            arrow("▾"),
            navigation_width(ui, labels),
            BAR_DIVIDER_W,
            button(&mute, &control_font),
        ];
        let gap = ui.spacing().item_spacing.x;
        TitleBarWidths {
            available: ui.available_width(),
            core: items.iter().sum::<f32>() + items.len() as f32 * gap,
            session: button(&self.session_label(), &control_font),
            latency: text_width(ui, &Self::latency_label(heard), &secondary_font) + gap,
            beat: (button(&beat, &control_font) - button(&plain, &control_font)).max(0.0),
            session_floor: (text_width(ui, "…", &control_font) + pad).max(BAR_BUTTON_MIN),
        }
    }

    fn bridge_control(&mut self, ui: &mut egui::Ui) {
        let colours = palette(ui.ctx());
        let label = engine_state_label(self.engine_state());
        let colour = match self.engine_state() {
            EngineState::Running => colours.accent,
            EngineState::Error => colours.error,
            EngineState::Preview => colours.warn,
            _ => colours.text3,
        };
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(STATE_DOT), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 4.0, colour);
        ui.add_sized(
            [bridge_state_width(ui), BAR_CONTROL_H],
            egui::Label::new(
                RichText::new(label)
                    .font(font(Face::Sans, TypeRole::Control))
                    .color(if self.engine_state() == EngineState::Running {
                        colours.accent_text
                    } else {
                        colours.text
                    }),
            ),
        );
        let stopping = self.engine_state() == EngineState::Stopping;
        let active = self.is_active();
        if ui
            .add_enabled_ui(!stopping, |ui| bridge_button(ui, active))
            .inner
            .clicked()
        {
            if active {
                self.stop_bridge();
            } else {
                self.start_bridge();
            }
        }
    }

    fn latency_readout(&mut self, ui: &mut egui::Ui, heard: &HeardEstimate) {
        let colours = palette(ui.ctx());
        ui.label(
            RichText::new(Self::latency_label(heard))
                .font(font(Face::Mono, TypeRole::Secondary))
                .color(colours.text2),
        )
        .on_hover_ui(|ui| {
            ui.label(self.heard_summary());
        });
    }

    /// The clock output's estimate, as the bar shows it.
    fn latency_label(heard: &HeardEstimate) -> String {
        format!("≈ {}", format_ms(heard.total_ms))
    }

    fn mute_button(&mut self, ui: &mut egui::Ui) {
        let (label, on) = if self.mute {
            (t!("shell.title.muted").into_owned(), true)
        } else {
            (t!("common.mute").into_owned(), false)
        };
        if bar_button(ui, &label, on)
            .on_hover_text(t!("shell.title.mute_hover").into_owned())
            .clicked()
        {
            self.toggle_mute();
        }
    }

    pub(crate) fn error_banner(&mut self, ui: &mut egui::Ui) {
        let colours = palette(ui.ctx());
        // A stopped bridge has the alert window instead.
        let device = self
            .device_alert
            .clone()
            .filter(|(_, reason)| reason.is_none());
        let error = self
            .chrome
            .error_title
            .clone()
            .filter(|_| !self.chrome.error_dismissed);
        let Some(text) = device.as_ref().map(|(body, _)| body.text()).or(error) else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(text)
                    .font(font(Face::Sans, TypeRole::Body))
                    .color(colours.error_text),
            );
            if device.is_some() {
                if banner_button(ui, &t!("common.rescan")).clicked() {
                    self.rescan();
                }
                if banner_button(ui, &t!("common.open_setup")).clicked() {
                    self.open_setup(SetupSection::Devices);
                }
                if banner_button(ui, &t!("common.dismiss")).clicked() {
                    self.device_alert = None;
                }
            } else if banner_button(ui, &t!("common.dismiss")).clicked() {
                self.dismiss_error_banner();
            }
        });
    }

    /// A bridge that did not start or stopped: the reason stays on screen until
    /// the person acts on it or dismisses it.
    pub(crate) fn bridge_alert_window(&mut self, ctx: &egui::Context) {
        let alert = if let Some(reason) = self.start_alert.clone() {
            Some((
                t!("common.the_bridge_did_not_start").into_owned(),
                reason.text(),
                None,
            ))
        } else if let Some((reason, Some(stop))) = self.device_alert.clone() {
            Some((
                t!("shell.alert.stopped").into_owned(),
                reason.text(),
                Some(stop),
            ))
        } else {
            None
        };
        let Some((title, reason, stop)) = alert else {
            return;
        };
        let colours = palette(ctx);
        let mut action = None;
        egui::Window::new(&title)
            .id(egui::Id::unique("bridge_alert"))
            // Above the drawer, which is `Foreground` too.
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .default_width(480.0)
            .frame(
                egui::Frame::new()
                    .fill(colours.strip)
                    .stroke(egui::Stroke::new(1.0, colours.error))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(16)),
            )
            .show(ctx, |ui| {
                ui.set_max_width(448.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(reason)
                            .font(font(Face::Sans, TypeRole::Body))
                            .color(colours.error_text),
                    )
                    .wrap(),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        match stop {
                            None => {
                                if banner_button(ui, &t!("common.open_setup")).clicked() {
                                    action = Some(BridgeAlertAction::Setup);
                                }
                                if banner_button(ui, &t!("common.open_diagnostics")).clicked() {
                                    action = Some(BridgeAlertAction::Diagnostics);
                                }
                            }
                            Some(StopReason::DeviceLost) => {
                                if banner_button(ui, &t!("common.rescan")).clicked() {
                                    action = Some(BridgeAlertAction::Rescan);
                                }
                                if banner_button(ui, &t!("common.open_setup")).clicked() {
                                    action = Some(BridgeAlertAction::Setup);
                                }
                            }
                            Some(StopReason::Callback(_)) => {
                                if banner_button(ui, &t!("common.open_diagnostics")).clicked() {
                                    action = Some(BridgeAlertAction::Diagnostics);
                                }
                            }
                            Some(StopReason::Error) => {
                                if banner_button(ui, &t!("common.open_setup")).clicked() {
                                    action = Some(BridgeAlertAction::Setup);
                                }
                                if banner_button(ui, &t!("common.open_diagnostics")).clicked() {
                                    action = Some(BridgeAlertAction::Diagnostics);
                                }
                            }
                        }
                        if banner_button(ui, &t!("common.dismiss")).clicked() {
                            action = Some(BridgeAlertAction::Dismiss);
                        }
                    });
                });
            });
        let Some(action) = action else {
            return;
        };
        self.dismiss_bridge_alert();
        match action {
            BridgeAlertAction::Dismiss => {}
            BridgeAlertAction::Rescan => self.rescan(),
            BridgeAlertAction::Setup => self.open_setup(SetupSection::Devices),
            BridgeAlertAction::Diagnostics => self.open_diagnostics(),
        }
    }

    /// It never bypasses anything by itself.
    pub(crate) fn nam_banner(&mut self, ui: &mut egui::Ui) {
        let colours = palette(ui.ctx());
        let Some(warning) = self.nam_warning.as_ref() else {
            return;
        };
        let heaviest = warning
            .blocks
            .iter()
            .take(warning.suggested.clamp(1, 3))
            .map(|block| {
                t!(
                    "shell.banner.nam_block",
                    path = block.path,
                    name = block.name,
                    load = block.share * 100.0 : {:.0}
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let text = t!(
            "shell.banner.nam_load",
            load = warning.load * 100.0 : {:.0},
            heaviest = heaviest
        )
        .into_owned();
        let label = t!("shell.banner.bypass_suggested", count = warning.suggested);
        let mut bypass = false;
        let mut dismiss = false;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(text)
                    .font(font(Face::Sans, TypeRole::Body))
                    .color(colours.warn),
            );
            if banner_button(ui, &label).clicked() {
                bypass = true;
            }
            if banner_button(ui, &t!("common.dismiss")).clicked() {
                dismiss = true;
            }
        });
        if bypass {
            // The banner stays while the paths still do not fit.
            self.bypass_suggested_nam();
        } else if dismiss {
            self.nam_warning = None;
        }
    }

    pub(crate) fn banner_open(&self) -> bool {
        (self.start_alert.is_none()
            && self
                .device_alert
                .as_ref()
                .is_some_and(|(_, reason)| reason.is_none()))
            || self.nam_warning.is_some()
            || (self.chrome.error_title.is_some() && !self.chrome.error_dismissed)
    }

    /// The right side is laid out first, so a long line is cut instead of
    /// running under it.
    pub(crate) fn status_bar(&mut self, ui: &mut egui::Ui, heard: &HeardEstimate) {
        let colours = palette(ui.ctx());
        let now = Instant::now();
        ui.spacing_mut().item_spacing.x = 14.0;
        ui.spacing_mut().button_padding = egui::vec2(4.0, 0.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if status_label(ui, &format!("{} ▴", t!("common.log"))).clicked() {
                if self.chrome.sheet == Some(Sheet::Diagnostics) {
                    self.close_sheet();
                } else {
                    self.open_diagnostics();
                }
            }
            let view = self.issue_view();
            let count = issue_count_label(&view.visible);
            self.note_issue_count(view.visible.len(), now);
            let pulse = self.issue_count_pulsing(now);
            let response = ghost_button(
                ui,
                RichText::new(count)
                    .font(font(Face::Mono, TypeRole::Secondary))
                    .color(if pulse {
                        colours.accent_text
                    } else {
                        colours.text
                    }),
            );
            if response.clicked() {
                if self.chrome.drawer == Some(Drawer::Issues) {
                    self.close_drawer();
                } else {
                    self.open_issues();
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let drivers = self.drivers_line();
                if status_label(ui, &drivers)
                    .on_hover_text(t!("shell.status.drivers_hover").into_owned())
                    .clicked()
                {
                    self.open_setup(SetupSection::Devices);
                }
                let buffers = self.buffers_line();
                if status_label(ui, &buffers)
                    .on_hover_text(t!("shell.status.buffers_hover").into_owned())
                    .clicked()
                {
                    self.open_setup(SetupSection::Devices);
                }
                let latency = self.status_latency(heard);
                let latency_response = status_label(ui, &latency);
                let stale = self
                    .measured_latency
                    .as_ref()
                    .and_then(|measured| measured.stale_reason(&self.latency_conditions()));
                if let Some(reason) = &stale {
                    latency_response.clone().on_hover_text(reason.text());
                }
                if latency_response.clicked() {
                    self.open_setup(SetupSection::Latency);
                }
                let drift = format!("{:+.1} ppm", self.snapshot.drift_ppm);
                if status_label(ui, &drift).clicked() {
                    self.open_setup(SetupSection::Clock);
                }
                let dropouts = dropout_line(self.snapshot.dropouts);
                let dropout_text = status_text(ui.ctx(), &dropouts);
                ui.label(dropout_text).on_hover_text(self.dropout_hover());
                if let Some(load) = self.engine_total_dsp_time() {
                    let load_text =
                        status_text(ui.ctx(), &format!("{:.0} %", load.avg_share() * 100.0));
                    ui.label(load_text).on_hover_text(
                        "The mixer's share of the buffer time: staging, paths, mix and output map",
                    );
                }
                if let Some(line) = self.recent_log_line(now) {
                    ui.add(
                        egui::Label::new(
                            RichText::new(line)
                                .font(font(Face::Mono, TypeRole::Secondary))
                                .color(colours.text2),
                        )
                        .truncate(),
                    );
                }
            });
        });
    }

    fn drivers_line(&self) -> String {
        let input = self.active_input();
        let output = self.selected_output();
        let in_rate = if self.snapshot.input_rate > 0 {
            self.snapshot.input_rate
        } else {
            self.sample_rate
        };
        let out_rate = if self.snapshot.output_rate > 0 {
            self.snapshot.output_rate
        } else if self.output_rate > 0 {
            self.output_rate
        } else {
            self.sample_rate
        };
        // While the bridge starts or runs, a request is not a reading
        // (AGENTS.md, Audio thread).  The reported half stays visible and the
        // other reads `…`, so the item does not vanish and come back.
        let live = matches!(
            self.engine_state(),
            EngineState::Starting | EngineState::Running
        );
        let rates = if live {
            let input = (self.snapshot.input_rate_reported && in_rate > 0).then_some(in_rate);
            let output = (self.snapshot.output_rate_reported && out_rate > 0).then_some(out_rate);
            rates_label(input, output)
        } else {
            rates_label(Some(in_rate), Some(out_rate))
        };
        if self.file_input.is_file() {
            format!("{} → {} · {rates}", t!("common.file"), output.backend)
        } else if input.backend == output.backend {
            format!("{} · {rates}", input.backend)
        } else {
            format!("{} → {} · {rates}", input.backend, output.backend)
        }
    }

    fn buffers_line(&self) -> String {
        let live = matches!(
            self.engine_state(),
            EngineState::Starting | EngineState::Running
        );
        let (input, output) = if live {
            let input = (self.snapshot.input_block_frames > 0)
                .then_some(self.snapshot.input_block_frames as usize);
            let output = (self.snapshot.output_step_reported
                && self.snapshot.output_step_frames > 0)
                .then_some(self.snapshot.output_step_frames as usize);
            (input, output)
        } else {
            (Some(self.buffer_size), Some(self.output_buffer))
        };
        buffers_label(input, output)
    }

    fn status_latency(&self, heard: &HeardEstimate) -> String {
        let estimated = format_ms(heard.total_ms);
        match self.measured_latency.as_ref() {
            Some(measured) => match measured.stale_reason(&self.latency_conditions()) {
                None => t!(
                    "shell.status.estimated_measured",
                    estimated = estimated,
                    measured = format_ms(measured.latency_ms)
                )
                .into_owned(),
                Some(_) => t!("shell.status.estimated_stale", estimated = estimated).into_owned(),
            },
            None => t!("shell.status.estimated_not_measured", estimated = estimated).into_owned(),
        }
    }

    fn dropout_hover(&self) -> String {
        let mut lines = vec![t!(
            "shell.status.dropout_clock",
            count = dropout_line(self.snapshot.dropouts)
        )
        .into_owned()];
        for (index, extra) in self.extra_outputs.iter().enumerate() {
            let count = self
                .snapshot
                .extra_output_dropouts
                .get(index)
                .copied()
                .unwrap_or(0);
            let name = if extra.name.is_empty() {
                extra.id.as_str()
            } else {
                extra.name.as_str()
            };
            lines.push(format!("{name}: {}", dropout_line(count)));
        }
        lines.join("\n")
    }

    pub(crate) fn sheet_host(&mut self, ctx: &egui::Context, screen: egui::Rect) {
        if self.page != Page::Console {
            return;
        }
        self.tidy_sheet();
        if self.chrome.sheet.is_none() {
            return;
        }
        let colours = palette(ctx);
        let path_colour = self
            .chrome
            .sheet
            .and_then(Sheet::path)
            .and_then(|slot| self.paths.get(slot).and_then(Option::as_ref))
            .map(|path| colours.path[path.colour as usize % colours.path.len()]);
        let top_stroke = crate::ui::sheets::sheet_top_stroke(path_colour, colours.line);
        // The console area, under the title bar and above the status bar.
        // The sheet grows up into that area.
        let available = screen.height().max(1.0);
        let mut height = self.sheet_draw_height(available);
        let top = screen.bottom() - height;
        // Half the grab sits in the gap above the sheet, so the edge is the
        // handle.  At the top of the console it stays inside.
        let overhang = GRAB.min((top - screen.top()).max(0.0));
        let origin = egui::pos2(screen.left(), top - overhang);
        egui::Area::new(egui::Id::unique("sheet"))
            .order(egui::Order::Middle)
            .fixed_pos(origin)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_width(screen.width());
                let fill =
                    egui::Rect::from_min_max(egui::pos2(screen.left(), top), screen.right_bottom());
                // A click on the empty part of the sheet must not land on a
                // strip behind it.
                let _ = ui.interact(fill, ui.scope_id().with("sheet_fill"), OVERLAY_BLOCKER);
                let (_grab_rect, grab) = ui.allocate_exact_size(
                    Vec2::new(screen.width(), overhang + GRAB),
                    egui::Sense::drag(),
                );
                // Drag only, so the shared hand rule does not cover it.  The
                // vertical resize is this edge's own cursor.
                let grab = grab.on_hover_and_drag_cursor(egui::CursorIcon::ResizeVertical);
                // A splitter, not a slider: the edge has no value to set or
                // step from a screen reader, only a drag.
                grab.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Splitter,
                        true,
                        &*t!("shell.sheet.height"),
                    )
                });
                let grab = grab.on_hover_text(t!("shell.sheet.drag_height").into_owned());
                if grab.dragged() {
                    let low = available.min(SHEET_MIN);
                    height = (height - grab.drag_delta().y).clamp(low, available);
                    self.chrome.sheet_height = height;
                }
                ui.painter()
                    .rect_filled(fill, CornerRadius::ZERO, colours.sheet);
                ui.painter().hline(fill.x_range(), fill.top(), top_stroke);
                let grip = egui::Rect::from_center_size(
                    egui::pos2(fill.center().x, fill.top()),
                    Vec2::new(36.0, 4.0),
                );
                ui.painter().rect_filled(
                    grip,
                    CornerRadius::same(2),
                    if grab.hovered() || grab.dragged() {
                        colours.text3
                    } else {
                        colours.line2
                    },
                );
                egui::Frame::new()
                    .inner_margin(Margin::symmetric(16, 4))
                    .show(ui, |ui| {
                        ui.set_width((screen.width() - 32.0).max(0.0));
                        ui.set_min_height((height - GRAB - 8.0).max(0.0));
                        self.sheet_header(ui);
                        self.sheet_body(ui, (height - 56.0).max(40.0));
                    });
            });
    }

    pub(crate) fn drawer_host(&mut self, ctx: &egui::Context, screen: egui::Rect) {
        if self.page != Page::Console {
            return;
        }
        if self.chrome.drawer.is_none() {
            return;
        }
        let colours = palette(ctx);
        let width = DRAWER_W.min(screen.width() * 0.8);
        let drawer = egui::Rect::from_min_max(
            egui::pos2(screen.right() - width, screen.top()),
            screen.right_bottom(),
        );
        let scrim =
            egui::Rect::from_min_max(screen.min, egui::pos2(drawer.left(), screen.bottom()));
        egui::Area::new(egui::Id::unique("drawer_scrim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.painter().rect_filled(
                    scrim,
                    CornerRadius::ZERO,
                    egui::Color32::BLACK.gamma_multiply(0.38),
                );
                if ui
                    .interact(scrim, ui.scope_id().with("scrim"), OVERLAY_BLOCKER)
                    .clicked()
                {
                    self.close_drawer();
                }
            });
        if self.chrome.drawer.is_none() {
            return;
        }
        egui::Area::new(egui::Id::unique("drawer"))
            .order(egui::Order::Foreground)
            .fixed_pos(drawer.min)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(colours.sheet)
                    .stroke(Stroke::new(1.0, colours.line))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width((width - 24.0).max(0.0));
                        // The frame adds its 12 pt margin on both sides; the
                        // outer drawer is exactly the body height.
                        ui.set_min_height((drawer.height() - 24.0).max(0.0));
                        let drawer = self.chrome.drawer;
                        ui.horizontal(|ui| {
                            // The browser's own header names its path.
                            if drawer == Some(Drawer::Issues) {
                                ui.label(
                                    RichText::new(t!("shell.drawer.issues").into_owned())
                                        .font(font(Face::Sans, TypeRole::Title))
                                        .color(colours.text)
                                        .strong(),
                                );
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let close = banner_button(ui, "×");
                                let name = t!("common.close").into_owned();
                                row_info(
                                    &close,
                                    egui::Role::Button,
                                    true,
                                    name.clone(),
                                    None,
                                    Some("×".to_owned()),
                                );
                                if close.on_hover_text(&name).clicked() {
                                    self.close_drawer();
                                }
                            });
                        });
                        match drawer {
                            Some(Drawer::Issues) => self.issues_strip(ui, width),
                            Some(Drawer::Browser) => self.effect_browser(ui),
                            None => {}
                        }
                    });
            });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BridgeAlertAction {
    Dismiss,
    Rescan,
    Setup,
    Diagnostics,
}

fn banner_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let colours = palette(ui.ctx());
    ui.button(
        RichText::new(label)
            .font(font(Face::Sans, TypeRole::Control))
            .color(colours.text),
    )
}

fn title_bar_divider(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(BAR_DIVIDER_W, 18.0), egui::Sense::hover());
    ui.painter().vline(
        rect.center().x,
        rect.y_range(),
        Stroke::new(1.0, palette(ui.ctx()).line2),
    );
}

fn bridge_state_width(ui: &egui::Ui) -> f32 {
    let style = font(Face::Sans, TypeRole::Control);
    [
        EngineState::Idle,
        EngineState::Starting,
        EngineState::Running,
        EngineState::Preview,
        EngineState::Stopping,
        EngineState::Error,
    ]
    .into_iter()
    .map(|state| text_width(ui, &engine_state_label(state), &style))
    .fold(0.0, f32::max)
    .ceil()
}

fn bridge_button_width(ui: &egui::Ui) -> f32 {
    let style = font(Face::SansSemibold, TypeRole::Control);
    let start = text_width(ui, &t!("shell.title.start_bridge"), &style);
    let stop = text_width(ui, &t!("shell.title.stop_bridge"), &style);
    (start.max(stop) + 24.0).ceil().max(100.0)
}

fn bridge_button(ui: &mut egui::Ui, active: bool) -> egui::Response {
    let label = if active {
        t!("shell.title.stop_bridge")
    } else {
        t!("shell.title.start_bridge")
    };
    let width = bridge_button_width(ui);
    ui.scope(|ui| {
        let ink = tune_bridge_button_visuals(ui, active);
        let response = ui.add_sized(
            [width, BAR_CONTROL_H],
            egui::Button::new(
                RichText::new(label)
                    .font(font(Face::SansSemibold, TypeRole::Control))
                    .color(ink),
            )
            .frame(true)
            .corner_radius(CornerRadius::same(4)),
        );
        palette_focus(ui, &response, response.rect);
        response
    })
    .inner
}

/// Sits on the bar, so the rest fill is clear and no edge is drawn. `on`
/// keeps the accent fill; the ghost face keeps the hover and press.
fn bar_button(ui: &mut egui::Ui, label: &str, on: bool) -> egui::Response {
    let colours = palette(ui.ctx());
    let text = if on {
        colours.accent_text
    } else {
        colours.text
    };
    ui.scope(|ui| {
        tune_ghost_toggle(ui, on, colours.accent_bg, colours.accent);
        ui.add(
            egui::Button::new(
                RichText::new(label)
                    .font(font(Face::Sans, TypeRole::Control))
                    .color(text),
            )
            .corner_radius(CornerRadius::same(4))
            .min_size(Vec2::new(BAR_CONTROL_H, BAR_CONTROL_H))
            .frame_when_inactive(on),
        )
    })
    .inner
}

/// No border.  Hover fills the slot; the rest stays clear on the bar.
fn ghost_button(ui: &mut egui::Ui, text: RichText) -> egui::Response {
    ui.scope(|ui| {
        tune_ghost_visuals(ui);
        ui.add(egui::Button::new(text).frame_when_inactive(false))
    })
    .inner
}

fn status_text(ctx: &egui::Context, text: &str) -> RichText {
    RichText::new(text)
        .font(font(Face::Mono, TypeRole::Secondary))
        .color(palette(ctx).text2)
}

fn status_label(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ghost_button(ui, status_text(ui.ctx(), text))
}

/// The status bar's rate pair: one unit at the end, so a drifting pair reads
/// `48 → 44.1 kHz` (docs/ui-spec.md §3.2).  A rate the driver has not
/// reported is `…`.
fn rates_label(input: Option<u32>, output: Option<u32>) -> String {
    match (input, output) {
        (Some(input), Some(output)) if input == output => rate_label(input),
        _ => format!("{} → {} kHz", rate_half(input), rate_half(output)),
    }
}

fn rate_half(rate: Option<u32>) -> String {
    rate.map_or_else(
        || "…".to_owned(),
        |rate| rate_label(rate).trim_end_matches(" kHz").to_owned(),
    )
}

/// [`rates_label`] for buffer sizes: `64 / 128 smp`, or `…` for a half the
/// driver has not reported.
fn buffers_label(input: Option<usize>, output: Option<usize>) -> String {
    match (input, output) {
        (Some(input), Some(output)) if input == output => format!("{input} smp"),
        _ => format!("{} / {} smp", size_half(input), size_half(output)),
    }
}

fn size_half(size: Option<usize>) -> String {
    size.map_or_else(|| "…".to_owned(), |size| size.to_string())
}

fn dropout_line(count: u64) -> String {
    if count == 1 {
        t!("common.dropout_one").into_owned()
    } else {
        t!("common.dropout_other", count = count).into_owned()
    }
}

fn issue_count_label(issues: &[crate::app::issues::LiveIssue]) -> String {
    let errors = issues
        .iter()
        .filter(|issue| issue.severity == crate::app::issues::IssueSeverity::Error)
        .count();
    let warnings = issues.len() - errors;
    let error_label = |errors: usize| match errors {
        1 => t!("shell.status.error_one").into_owned(),
        _ => t!("shell.status.error_other", count = errors).into_owned(),
    };
    let warning_label = |warnings: usize| match warnings {
        1 => t!("shell.status.warning_one").into_owned(),
        _ => t!("shell.status.warning_other", count = warnings).into_owned(),
    };
    match (errors, warnings) {
        (0, 0) => t!("shell.status.no_issues").into_owned(),
        (errors, 0) => error_label(errors),
        (0, warnings) => warning_label(warnings),
        (errors, warnings) => format!("{} · {}", error_label(errors), warning_label(warnings)),
    }
}

#[cfg(test)]
mod tests;

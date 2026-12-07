//! The eframe shell.  `logic` and `save` only forward into `app`, and style
//! is applied here so `app` does not import `ui`.

use std::sync::Once;

use eframe::egui;
use egui::{Align2, Margin, RichText, Vec2};

use crate::app::appearance::UI_SIZE_DEFAULT;
use crate::app::screenshot;
use crate::app::{Page, RigWerkApp};
use crate::ui::brand;
use crate::ui::fonts::Face;
use crate::ui::theme::{configure_style, font, palette, with_alpha, TypeRole};

/// Command and shift, and nothing else.  `matches_exact` rejects Alt;
/// `consume_key` would treat that extra modifier as optional.
const PANIC_MUTE_MODIFIERS: egui::Modifiers = egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT);

fn ensure_style(ctx: &egui::Context) {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| configure_style(ctx));
}

impl eframe::App for RigWerkApp {
    /// eframe also calls this with no egui pass while the window is hidden,
    /// so the watchdogs keep running.  The repaint request brings the next
    /// hidden pass: 16 ms while live, otherwise 200 ms.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ensure_style(ctx);
        let output_muted = self.publish_engine();
        self.smooth_meters(ctx.input(|input| input.time), output_muted);
        self.run_logic(ctx);
    }

    fn ui(&mut self, root: &mut egui::Ui, frame: &mut eframe::Frame) {
        ensure_style(root.ctx());
        self.remember_native_window(frame);
        // eframe builds this root before `logic`, copying `global_style`
        // into an `Arc`.  Children clone that `Arc`, so point it at the
        // style now on the context before any of them are created.
        root.set_style(root.ctx().global_style());
        // Once per frame, before any page, or a control that only exists on
        // one screen would miss the chord everywhere else.
        self.handle_panic_mute(root.ctx());
        self.handle_size_keys(root.ctx());

        let ctx = root.ctx().clone();
        // Screenshots need a painted frame, so they stay on the drawing side.
        self.handle_screenshot(&ctx);

        // The title bar and the status bar show the same estimate.
        let heard = self.heard_estimate();
        let colours = palette(root.ctx());
        let bar = colours.bar;
        egui::Panel::top("rigwerk_title")
            .exact_size(52.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(bar)
                    .inner_margin(Margin::symmetric(12, 10)),
            )
            .show(root, |ui| self.title_bar(ui, &heard));

        if self.banner_open() {
            egui::Panel::top("rigwerk_banner")
                .resizable(false)
                .show_separator_line(false)
                .frame(
                    egui::Frame::new()
                        .fill(bar)
                        .inner_margin(Margin::symmetric(12, 6)),
                )
                .show(root, |ui| {
                    self.error_banner(ui);
                    self.nam_banner(ui);
                });
        }

        egui::Panel::bottom("rigwerk_status")
            .exact_size(30.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(bar)
                    .inner_margin(Margin::symmetric(12, 6)),
            )
            .show(root, |ui| self.status_bar(ui, &heard));

        let margin = if self.page == Page::Console {
            Margin::same(12)
        } else {
            Margin {
                left: 26,
                right: 26,
                top: 16,
                bottom: 12,
            }
        };
        let body = egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(colours.bg).inner_margin(margin))
            .show(root, |ui| {
                // The console scrolls inside its own panes, and the tuner
                // scrolls above its pinned bar, so neither takes the page
                // ScrollArea below.
                if self.page == Page::Console {
                    return self.console_page(ui);
                }
                if self.page == Page::Tuner {
                    return self.tuner_page(ui);
                }
                let mut page_scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
                if let Some(offset) = self
                    .screenshot
                    .as_ref()
                    .and_then(|_| screenshot::screenshot_scroll())
                {
                    page_scroll = page_scroll.vertical_scroll_offset(offset);
                }
                page_scroll.show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.add_space(4.0);
                    self.setup_page(ui);
                    ui.add_space(18.0);
                });
            })
            .response
            .rect;

        if self.show_about {
            // Fixed outer size so the frame, including its right border, stays
            // on screen.
            egui::Window::new("About RigWerk")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(Vec2::new(460.0, 460.0))
                .frame(
                    egui::Frame::new()
                        .fill(colours.strip)
                        .stroke(egui::Stroke::new(1.0, colours.line2))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(Margin::same(16)),
                )
                .show(&ctx, |ui| {
                    ui.set_max_width(428.0);
                    ui.horizontal(|ui| {
                        let mark = brand::texture(ui.ctx(), brand::Mark::Full);
                        ui.add(egui::Image::new(egui::load::SizedTexture::new(
                            mark.id(),
                            Vec2::splat(84.0),
                        )));
                        ui.add_space(2.0);
                        ui.vertical(|ui| {
                            ui.add_space(16.0);
                            ui.heading("RigWerk");
                            ui.label(
                                RichText::new(format!("Version {}", env!("CARGO_PKG_VERSION")))
                                    .color(colours.text3),
                            );
                        });
                    });
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(
                            "An independent-clock audio bridge. The input and each output keep their own rate; the bridge buffer absorbs the drift. Extra outputs play the master as well.",
                        )
                        .color(colours.text2),
                    );
                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(
                            "Windows: ASIO and WASAPI (DirectSound and MME when the host lists them). Mixer can add WASAPI extra outputs; the virtual output uses an installed virtual cable such as VB-Audio Cable. Linux: PipeWire is the low-latency path (own nodes linked to the input and output you pick), with direct ALSA hw: available and PulseAudio on the system side. PipeWire clocks can add extra outputs and RigWerk Out. The ALSA buffer is compared with the PipeWire graph buffer instead of hiding a mismatch.",
                        )
                        .font(font(Face::Sans, TypeRole::Secondary))
                        .color(colours.ok_text),
                    );
                    ui.label(
                        RichText::new(
                            "Pick any listed input and output. Whether one interface can do both jobs at once depends on its driver; RigWerk reports what that driver allows instead of guessing.",
                        )
                        .font(font(Face::Sans, TypeRole::Secondary))
                        .color(colours.text2),
                    );
                    ui.add_space(8.0);
                    if ui
                        .scope(|ui| {
                            wash_visuals(ui, 14, 45);
                            ui.add(
                                egui::Button::new(
                                    RichText::new("Close")
                                        .font(font(Face::Sans, TypeRole::Control))
                                        .color(colours.accent_text),
                                )
                                .corner_radius(egui::CornerRadius::same(7)),
                            )
                        })
                        .inner
                        .clicked()
                    {
                        self.show_about = false;
                    }
                });
        }

        self.calibration_window(&ctx);
        self.dsp_restart_window(&ctx);
        self.bridge_alert_window(&ctx);

        if self.startup.is_some() {
            egui::Window::new("Starting RigWerk")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .fixed_size(Vec2::new(360.0, 120.0))
                .frame(
                    egui::Frame::new()
                        .fill(colours.strip)
                        .stroke(egui::Stroke::new(1.0, colours.line2))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(Margin::same(18)),
                )
                .show(&ctx, |ui| {
                    ui.label(
                        RichText::new("Finding audio devices…")
                            .font(font(Face::Sans, TypeRole::Control))
                            .color(colours.text),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(
                            "The window is ready. Device lists fill in as soon as the scan finishes.",
                        )
                        .font(font(Face::Sans, TypeRole::Secondary))
                        .color(colours.text2),
                    );
                });
        }

        self.sheet_host(&ctx, body);
        self.drawer_host(&ctx, body);
        self.handle_shell_keys(&ctx);
        self.cancel_confirm_after_press(&ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.save_to(storage);
    }

    /// A screenshot run starts from defaults, so closing it leaves the stored
    /// egui memory alone.
    fn persist_egui_memory(&self) -> bool {
        self.screenshot.is_none()
    }
}

impl RigWerkApp {
    /// A text edit with focus keeps the key.  A held key repeats; only the
    /// first press toggles.
    pub(crate) fn handle_panic_mute(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() {
            return;
        }
        let pressed = ctx.input_mut(|input| {
            let mut pressed = false;
            input.events.retain(|event| {
                let egui::Event::Key {
                    key,
                    pressed: down,
                    repeat,
                    modifiers,
                    ..
                } = event
                else {
                    return true;
                };
                if *key != egui::Key::M || !*down || !modifiers.matches_exact(PANIC_MUTE_MODIFIERS)
                {
                    return true;
                }
                if !*repeat {
                    pressed = true;
                }
                false
            });
            pressed
        });
        if pressed {
            self.toggle_mute();
        }
    }

    /// egui's own zoom keys, which `app` turned off so the size stays the
    /// saved preference.
    pub(crate) fn handle_size_keys(&mut self, ctx: &egui::Context) {
        use egui::gui_zoom::kb_shortcuts::{ZOOM_IN, ZOOM_IN_SECONDARY, ZOOM_OUT, ZOOM_RESET};
        let (reset, bigger, smaller) = ctx.input_mut(|input| {
            let reset = input.consume_shortcut(&ZOOM_RESET);
            let bigger =
                input.consume_shortcut(&ZOOM_IN) | input.consume_shortcut(&ZOOM_IN_SECONDARY);
            let smaller = input.consume_shortcut(&ZOOM_OUT);
            (reset, bigger, smaller)
        });
        if reset {
            self.set_ui_size(ctx, UI_SIZE_DEFAULT);
        } else {
            let steps = i32::from(bigger) - i32::from(smaller);
            if steps != 0 {
                self.step_ui_size(ctx, steps);
            }
        }
    }

    /// A text field keeps the keys.
    pub(crate) fn handle_shell_keys(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() {
            return;
        }
        let (escape, save_as, save, tuner, setup, find) = ctx.input_mut(|input| {
            (
                take_chord(input, egui::Modifiers::NONE, egui::Key::Escape),
                take_chord(
                    input,
                    egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
                    egui::Key::S,
                ),
                take_chord(input, egui::Modifiers::COMMAND, egui::Key::S),
                take_chord(input, egui::Modifiers::COMMAND, egui::Key::T),
                take_chord(input, egui::Modifiers::COMMAND, egui::Key::Comma),
                take_chord(input, egui::Modifiers::COMMAND, egui::Key::F),
            )
        });
        if find {
            let path = self.selected_path;
            let count = self.engine_plugin_views(path).len();
            self.open_effect_browser(path, count);
        }
        if save_as {
            self.chrome.session_draft = Some(crate::app::screen::SessionDraft::SaveAs(
                self.session_name.clone(),
            ));
            self.chrome.open_session_menu = true;
        } else if save {
            self.save_session();
        }
        if tuner {
            let page = if self.page == Page::Tuner {
                Page::Console
            } else {
                Page::Tuner
            };
            self.set_page(page);
        }
        if setup {
            self.open_setup(crate::app::screen::SetupSection::Devices);
        }
        // A popup closes on the same Escape without consuming it, so the key
        // must not also close the overlay below.
        if escape && !ctx.any_popup_open() && !self.cancel_confirm() {
            self.close_innermost();
        }
    }

    /// An armed confirm survives the frame that armed it.  A pointer press
    /// on any later frame cancels it, except the armed control's own: it
    /// refreshed `confirm_frame` while pressed so its release can take it.
    fn cancel_confirm_after_press(&mut self, ctx: &egui::Context) {
        let frame = ctx.cumulative_frame_nr();
        if self.chrome.confirm.is_some() && self.chrome.confirm_frame.is_none() {
            self.chrome.confirm_frame = Some(frame);
        }
        let pressed = ctx.input(|i| i.pointer.any_pressed());
        if confirm_clears(
            self.chrome.confirm.is_some(),
            self.chrome.confirm_frame,
            frame,
            pressed,
        ) {
            self.chrome.confirm = None;
            self.chrome.confirm_frame = None;
        }
    }
}

/// Whether an armed confirm clears this frame: it survives the frame that
/// armed it, and a pointer press on any later frame cancels it.
fn confirm_clears(
    has_confirm: bool,
    confirm_frame: Option<u64>,
    frame: u64,
    pressed: bool,
) -> bool {
    has_confirm && pressed && confirm_frame.is_some_and(|armed| armed < frame)
}

impl RigWerkApp {
    /// The DSP overload is explained before the bridge is torn down: the
    /// graph buffer cannot change under a running node.
    fn dsp_restart_window(&mut self, ctx: &egui::Context) {
        let Some(prompt) = self.dsp_restart.clone() else {
            return;
        };
        // A stopped bridge has no graph to restart, and a cleared alarm is no
        // reason to keep the window.
        if !self.bridge_running() || self.issue_state.dsp.severity().is_none() {
            self.dsp_restart = None;
            return;
        }
        let colours = palette(ctx);
        let current_ms = prompt.current_frames as f32 / prompt.rate.max(1) as f32 * 1000.0;
        let target_ms = prompt.target_frames as f32 / prompt.rate.max(1) as f32 * 1000.0;
        let mut restart = false;
        let mut keep = false;
        egui::Window::new("DSP buffer")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(460.0, 250.0))
            .frame(
                egui::Frame::new()
                    .fill(colours.strip)
                    .stroke(egui::Stroke::new(1.0, colours.line2))
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(Margin::same(16)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("The callback needs a larger buffer")
                        .font(font(Face::Sans, TypeRole::Title))
                        .color(colours.text),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "RigWerk runs the graph at {} frames ({current_ms:.1} ms). The callback uses {:.0}% of that on average and {:.0}% at peak. A buffer that runs past this window cuts the output.",
                        prompt.current_frames,
                        prompt.avg_share * 100.0,
                        prompt.peak_share * 100.0,
                    ))
                    .font(font(Face::Sans, TypeRole::Body))
                    .color(colours.text2),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "PipeWire fixes the graph buffer when the bridge opens, so the new size only applies after a restart. Restarting at {} frames ({target_ms:.1} ms) gives the callback that much time per buffer.",
                        prompt.target_frames,
                    ))
                    .font(font(Face::Sans, TypeRole::Body))
                    .color(colours.text2),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .scope(|ui| {
                                wash_visuals(ui, 18, 55);
                                ui.add(
                                    egui::Button::new(
                                        RichText::new(format!(
                                            "Restart at {} frames",
                                            prompt.target_frames
                                        ))
                                        .font(font(Face::Sans, TypeRole::Control))
                                        .color(colours.accent_text),
                                    )
                                    .corner_radius(egui::CornerRadius::same(7)),
                                )
                            })
                            .inner
                            .clicked()
                        {
                            restart = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(format!(
                                        "Keep {} frames",
                                        prompt.current_frames
                                    ))
                                    .font(font(Face::Sans, TypeRole::Secondary))
                                    .color(colours.text),
                                )
                                .corner_radius(egui::CornerRadius::same(7)),
                            )
                            .clicked()
                        {
                            keep = true;
                        }
                    });
                });
            });
        if restart {
            self.restart_bridge_for_dsp();
        } else if keep {
            self.dsp_restart = None;
            self.issue_state.dsp_restart_declined = true;
        }
    }
}

/// The wash stays on hover.  Only the border goes solid, so the button
/// does not fall back to the outline face.
fn wash_visuals(ui: &mut egui::Ui, fill_alpha: u8, rest_alpha: u8) {
    let colours = palette(ui.ctx());
    let fill = with_alpha(colours.accent, fill_alpha);
    let rest = egui::Stroke::new(1.0, with_alpha(colours.accent, rest_alpha));
    let hover = egui::Stroke::new(1.0, colours.accent);
    let widgets = &mut ui.visuals_mut().widgets;
    for widget in [&mut widgets.inactive, &mut widgets.noninteractive] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = rest;
    }
    for widget in [&mut widgets.hovered, &mut widgets.active, &mut widgets.open] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = hover;
    }
}

fn take_chord(input: &mut egui::InputState, modifiers: egui::Modifiers, key: egui::Key) -> bool {
    let mut pressed = false;
    input.events.retain(|event| {
        let egui::Event::Key {
            key: pressed_key,
            pressed: down,
            repeat,
            modifiers: got,
            ..
        } = event
        else {
            return true;
        };
        if *pressed_key != key || !*down || *repeat || !got.matches_exact(modifiers) {
            return true;
        }
        pressed = true;
        false
    });
    pressed
}

#[cfg(test)]
mod tests;

//! The issues list.  It only draws; a click calls `app::issues` after the
//! frame.  *Show* closes the drawer and selects the row's anchor.

use std::borrow::Cow;

use eframe::egui;
use egui::{Align, Color32, CornerRadius, Layout, RichText, Stroke};

use crate::app::issues::{Anchor, IssueAction, IssueFilter, IssueKey, IssueSeverity, LiveIssue};
use crate::app::RigWerkApp;
use crate::ui::fonts::Face;
use crate::ui::theme::{font, palette, tune_button_visuals, TypeRole};
use crate::ui::widgets::row_info;

enum RowClick {
    Filter(IssueFilter),
    Restore,
    Action(IssueAction),
    Dismiss(IssueKey),
    Show(Anchor),
}

fn severity_color(ui: &egui::Ui, severity: IssueSeverity) -> Color32 {
    let colours = palette(ui.ctx());
    match severity {
        IssueSeverity::Error => colours.error,
        IssueSeverity::Warning => colours.warn,
    }
}

fn severity_word(severity: IssueSeverity) -> Cow<'static, str> {
    match severity {
        IssueSeverity::Error => t!("common.error"),
        IssueSeverity::Warning => t!("drawers.issues.severity_warning"),
    }
}

fn filter_color(ui: &egui::Ui, filter: IssueFilter) -> Color32 {
    let colours = palette(ui.ctx());
    match filter {
        IssueFilter::All => colours.text,
        IssueFilter::Warnings => colours.warn,
        IssueFilter::Errors => colours.error,
    }
}

fn choice_button(ui: &mut egui::Ui, label: &str, on: bool, color: Color32) -> egui::Response {
    let colours = palette(ui.ctx());
    let ink = if on { color } else { colours.text2 };
    ui.scope(|ui| {
        if on {
            // The border is this filter's colour.  Theme hover would turn
            // a warning teal.
            let fill = colours.accent_bg;
            let stroke = Stroke::new(1.0, color);
            let widgets = &mut ui.visuals_mut().widgets;
            for widget in [
                &mut widgets.inactive,
                &mut widgets.hovered,
                &mut widgets.active,
                &mut widgets.open,
                &mut widgets.noninteractive,
            ] {
                widget.bg_fill = fill;
                widget.weak_bg_fill = fill;
                widget.bg_stroke = stroke;
            }
        } else {
            tune_button_visuals(ui, false, Color32::TRANSPARENT, colours.text2);
        }
        ui.add(
            egui::Button::new(
                RichText::new(label)
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(ink),
            )
            .corner_radius(CornerRadius::same(4)),
        )
    })
    .inner
}

fn action_button(ui: &mut egui::Ui, label: &str, color: Color32) -> egui::Response {
    ui.scope(|ui| {
        // Hover solidifies this colour and keeps the tint, so the button
        // does not become the outline face.
        let fill = color.gamma_multiply(0.14);
        let rest = Stroke::new(1.0, color.gamma_multiply(0.55));
        let hover = Stroke::new(1.0, color);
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
        ui.add(
            egui::Button::new(
                RichText::new(label)
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(color),
            )
            .corner_radius(CornerRadius::same(4)),
        )
    })
    .inner
}

fn quiet_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let colours = palette(ui.ctx());
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .font(font(Face::Sans, TypeRole::Secondary))
                .color(colours.text),
        )
        .corner_radius(CornerRadius::same(4)),
    )
}

impl RigWerkApp {
    pub(crate) fn issues_strip(&mut self, ui: &mut egui::Ui, _width: f32) {
        let view = self.issue_view();
        if view.is_empty() {
            let colours = palette(ui.ctx());
            ui.label(
                RichText::new(t!("issues.empty.all"))
                    .font(font(Face::Sans, TypeRole::Body))
                    .color(colours.text2),
            );
            return;
        }
        let colours = palette(ui.ctx());
        let filter = self.issue_state.filter;
        let mut click: Option<RowClick> = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for choice in IssueFilter::ALL {
                let count = view.count(choice);
                let label = if choice == IssueFilter::All || count == 0 {
                    choice.label().into_owned()
                } else {
                    format!("{} {count}", choice.label())
                };
                let button = choice_button(ui, &label, filter == choice, filter_color(ui, choice));
                row_info(
                    &button,
                    egui::Role::Button,
                    true,
                    t!("issues.filter.name", label = choice.label()),
                    Some(filter == choice),
                    Some(count.to_string()),
                );
                if button.clicked() {
                    click = Some(RowClick::Filter(choice));
                }
            }
        });
        ui.add_space(8.0);
        let footer = if view.hidden > 0 { 40.0 } else { 0.0 };
        let height = (ui.available_height() - footer).max(40.0);
        egui::ScrollArea::vertical()
            .id_salt("issues_list")
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut shown = 0;
                for issue in view.filtered(filter) {
                    if shown > 0 {
                        ui.add_space(8.0);
                        let rect = ui.available_rect_before_wrap();
                        ui.painter().hline(
                            rect.x_range(),
                            ui.cursor().top(),
                            Stroke::new(1.0, colours.line),
                        );
                        ui.add_space(8.0);
                    }
                    shown += 1;
                    if let Some(row) = issue_row(ui, issue) {
                        click = Some(row);
                    }
                }
                if shown == 0 {
                    let note = if view.visible.is_empty() {
                        t!("drawers.issues.every_dismissed")
                    } else {
                        filter.empty_note()
                    };
                    ui.label(
                        RichText::new(note)
                            .font(font(Face::Sans, TypeRole::Body))
                            .color(colours.text2),
                    );
                }
            });
        if view.hidden > 0 {
            ui.add_space(8.0);
            let show_dismissed = t!("drawers.issues.show_dismissed");
            let button = quiet_button(ui, &show_dismissed);
            row_info(
                &button,
                egui::Role::Button,
                true,
                show_dismissed.as_ref(),
                None,
                Some(view.hidden.to_string()),
            );
            if button.clicked() {
                click = Some(RowClick::Restore);
            }
        }
        match click {
            Some(RowClick::Filter(choice)) => self.set_issue_filter(choice),
            Some(RowClick::Restore) => self.restore_dismissed_issues(),
            Some(RowClick::Action(action)) => self.apply_issue_action(action),
            Some(RowClick::Dismiss(key)) => self.dismiss_issue(key),
            Some(RowClick::Show(anchor)) => self.show_issue(anchor),
            None => {}
        }
    }
}

fn issue_row(ui: &mut egui::Ui, issue: &LiveIssue) -> Option<RowClick> {
    let colours = palette(ui.ctx());
    let mut click = None;
    let color = severity_color(ui, issue.severity);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(
            RichText::new(severity_word(issue.severity))
                .font(font(Face::SansMedium, TypeRole::Secondary))
                .color(color),
        );
        ui.vertical(|ui| {
            ui.label(
                RichText::new(&issue.title)
                    .font(font(Face::SansMedium, TypeRole::Control))
                    .color(colours.text),
            );
            let mut detail = egui::text::LayoutJob::simple(
                issue.detail.clone(),
                font(Face::Sans, TypeRole::Body),
                colours.text2,
                ui.available_width().max(1.0),
            );
            detail.wrap.max_rows = 2;
            detail.wrap.overflow_character = Some('…');
            ui.add(egui::Label::new(detail));
            ui.label(
                RichText::new(&issue.place)
                    .font(font(Face::Sans, TypeRole::Secondary))
                    .color(colours.text3),
            );
        });
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = action_button(ui, &issue.action.label(), color);
            row_info(
                &button,
                egui::Role::Button,
                true,
                issue.action_name(),
                None,
                None,
            );
            if button.clicked() {
                click = Some(RowClick::Action(issue.action));
            }
            let show = quiet_button(ui, &issue.show_label());
            row_info(
                &show,
                egui::Role::Button,
                true,
                issue.show_name(),
                None,
                None,
            );
            if show.clicked() {
                click = Some(RowClick::Show(issue.anchor));
            }
            if issue.dismissable() {
                let button = quiet_button(ui, &t!("common.dismiss"));
                row_info(
                    &button,
                    egui::Role::Button,
                    true,
                    issue.dismiss_name(),
                    None,
                    None,
                );
                if button.clicked() {
                    click = Some(RowClick::Dismiss(issue.key));
                }
            }
        });
    });
    click
}

#[cfg(test)]
mod tests;

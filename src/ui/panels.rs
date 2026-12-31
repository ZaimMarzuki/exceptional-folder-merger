use egui::{
    Align, Color32, CornerRadius, Frame, Label, Layout, Margin, RichText, ScrollArea, Stroke, Ui,
};

use crate::app::{MergerApp, Phase};
use crate::ui::theme::Palette;
use crate::ui::{done_meta, preview_estimate, preview_summary, shorten_path};

pub fn action_bar(app: &mut MergerApp, ui: &mut Ui, p: &Palette) {
    ui.horizontal(|ui| {
        let preview_enabled = app.preview_enabled();
        let preview_text = if app.phase == Phase::Scanning { "Scanning…" } else { "Preview merge" };
        let preview_fill = if preview_enabled { p.accent } else { p.accent_dim };
        let preview_color = if preview_enabled { Color32::from_rgb(0x02, 0x0d, 0x12) } else { p.text_3 };
        let preview_btn = egui::Button::new(
            RichText::new(preview_text).size(13.0).strong().color(preview_color),
        )
        .fill(preview_fill)
        .corner_radius(CornerRadius::same(4))
        .min_size(egui::vec2(124.0, 34.0));
        if ui.add_enabled(preview_enabled, preview_btn).clicked() {
            app.request_preview();
        }

        let run_enabled = app.run_enabled();
        let danger_border = Color32::from_rgba_unmultiplied(p.danger.r(), p.danger.g(), p.danger.b(), 77);
        let run_fill = if run_enabled { p.danger_dim } else { p.panel2 };
        let run_text = if run_enabled { p.danger } else { p.text_3 };
        let run_btn = egui::Button::new(RichText::new("Run merge").size(13.0).color(run_text))
            .fill(run_fill)
            .stroke(Stroke::new(1.0, danger_border))
            .corner_radius(CornerRadius::same(4))
            .min_size(egui::vec2(110.0, 34.0));
        if ui.add_enabled(run_enabled, run_btn).clicked() {
            app.start_merge();
        }
    });
}

fn panel_frame(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(8))
}

fn header(ui: &mut Ui, title: &str, meta: Option<&str>, p: &Palette) {
    Frame::new()
        .fill(p.panel2)
        .inner_margin(Margin::symmetric(16, 10))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(title).size(11.0).strong().color(p.text_3));
                if let Some(meta) = meta {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(meta).size(12.0).color(p.text_2));
                    });
                }
            });
        });
}

pub fn preview(app: &MergerApp, ui: &mut Ui, p: &Palette) {
    let Some(plan) = app.plan.as_ref() else {
        return;
    };
    let summary = preview_summary(plan);
    let estimate = preview_estimate(app.source_stats.as_ref(), plan);

    panel_frame(p).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        header(ui, "PREVIEW", Some(&summary), p);

        if let Some(estimate) = estimate {
            Frame::new()
                .fill(p.panel2)
                .inner_margin(Margin::symmetric(16, 7))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(RichText::new(estimate).size(11.0).color(p.text_2));
                    let line = ui.max_rect().bottom();
                    ui.painter().hline(
                        ui.max_rect().x_range(),
                        line,
                        Stroke::new(1.0, p.border),
                    );
                });
        }

        let avail = ui.available_width();
        let col_w = ((avail - 32.0 - 24.0 - 12.0) / 2.0).max(80.0);

        Frame::new()
            .inner_margin(Margin::symmetric(16, 6))
            .show(ui, |ui| {
                ui.set_min_width(avail - 32.0);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [col_w, 18.0],
                        Label::new(
                            RichText::new("SOURCE FILE").size(10.0).strong().color(p.text_3),
                        ),
                    );
                    ui.add_sized([24.0, 18.0], Label::new(""));
                    ui.add_sized(
                        [col_w, 18.0],
                        Label::new(
                            RichText::new("DESTINATION")
                                .size(10.0)
                                .strong()
                                .color(p.text_3),
                        ),
                    );
                });
            });

        ScrollArea::vertical()
            .max_height(260.0)
            .auto_shrink([false, false])
            .show_rows(ui, 30.0, plan.actions.len(), |ui, row_range| {
                for action in &plan.actions[row_range] {
                    let bg = if action.renamed {
                        Color32::from_rgba_unmultiplied(255, 179, 71, 20)
                    } else {
                        Color32::TRANSPARENT
                    };
                    Frame::new()
                        .fill(bg)
                        .inner_margin(Margin::symmetric(16, 5))
                        .show(ui, |ui| {
                            ui.set_min_width(avail - 32.0);
                            ui.horizontal(|ui| {
                                let src_text = shorten_path(&action.src);
                                ui.add_sized(
                                    [col_w, 20.0],
                                    Label::new(
                                        RichText::new(src_text).monospace().size(12.0).color(p.text_2),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(action.src.display().to_string());
                                ui.add_sized(
                                    [24.0, 20.0],
                                    Label::new(RichText::new("→").size(12.0).color(p.text_3)),
                                );
                                let dest_color = if action.renamed {
                                    Color32::from_rgb(0xff, 0xb3, 0x47)
                                } else {
                                    p.text
                                };
                                let mut rt = RichText::new(shorten_path(&action.dest))
                                    .monospace()
                                    .size(12.0)
                                    .color(dest_color);
                                if action.renamed {
                                    rt = rt.strong();
                                }
                                ui.add_sized([col_w, 20.0], Label::new(rt).truncate())
                                    .on_hover_text(action.dest.display().to_string());
                            });
                        });
                }
            });
    });
}

pub fn progress(app: &MergerApp, ui: &mut Ui, p: &Palette) {
    let total = app.progress.total;
    let done = app.progress.done;
    let frac = if total > 0 { done as f32 / total as f32 } else { 0.0 };
    let meta = format!("{done} / {total}");
    let current = shorten_path(&app.progress.current);

    panel_frame(p).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        header(ui, "MERGING", Some(&meta), p);
        Frame::new()
            .inner_margin(Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.add(
                    egui::ProgressBar::new(frac)
                        .fill(p.accent)
                        .desired_height(5.0),
                );
                ui.add_space(8.0);
                ui.add(
                    Label::new(RichText::new(current).monospace().size(11.0).color(p.text_3))
                        .truncate(),
                );
            });
    });
}

pub fn done(app: &mut MergerApp, ui: &mut Ui, p: &Palette) {
    let Some(result) = app.result.as_ref() else {
        return;
    };
    let has_errors = !result.errors.is_empty();
    let meta = done_meta(result);
    let errors = result.errors.clone();
    let title = if has_errors { "DONE WITH ERRORS" } else { "DONE" };

    panel_frame(p).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        header(ui, title, Some(&meta), p);

        if has_errors {
            Frame::new()
                .inner_margin(Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ScrollArea::vertical()
                        .max_height(120.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for err in &errors {
                                ui.label(
                                    RichText::new(err).monospace().size(11.0).color(p.danger),
                                );
                            }
                        });
                });
        }

        Frame::new()
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                let btn = egui::Button::new(RichText::new("Merge another").size(13.0).color(p.text))
                    .fill(p.panel)
                    .stroke(Stroke::new(1.0, p.border))
                    .corner_radius(CornerRadius::same(4))
                    .min_size(egui::vec2(120.0, 32.0));
                if ui.add(btn).clicked() {
                    app.reset();
                }
            });
    });
}

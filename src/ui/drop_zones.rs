use std::time::Duration;

use egui::{
    Align, Color32, CornerRadius, Frame, Label, Layout, Margin, Painter, Pos2, Rect, RichText,
    Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};

use crate::app::{MergerApp, Zone};
use crate::core::Stats;
use crate::ui::{format_bytes, plural, shorten_path};
use crate::ui::theme::Palette;

pub fn show(app: &mut MergerApp, ui: &mut Ui, zone: Zone, size: Vec2, p: &Palette) {
    let (rect, zone_response) = ui.allocate_exact_size(size, Sense::click());
    match zone {
        Zone::Source => app.source_rect = Some(rect),
        Zone::Target => app.target_rect = Some(rect),
    }

    let has_paths = match zone {
        Zone::Source => !app.sources.is_empty(),
        Zone::Target => app.target.is_some(),
    };
    let drag_over = app.hover_zone == Some(zone);
    let hovered = zone_response.hovered();
    let radius = CornerRadius::same(12);

    ui.painter().rect_filled(rect, radius, p.zone);

    let border_color = if drag_over || hovered { p.accent } else if has_paths { p.border_hi } else { p.border };
    let border_width = if drag_over { 2.0 } else { 1.5 };
    if has_paths && !drag_over && !hovered {
        ui.painter()
            .rect_stroke(rect, radius, Stroke::new(border_width, border_color), StrokeKind::Inside);
    } else if drag_over {
        ui.painter()
            .rect_stroke(rect, radius, Stroke::new(border_width, border_color), StrokeKind::Inside);
    } else {
        dashed_rounded_rect(ui.painter(), rect, 12.0, Stroke::new(border_width, border_color));
    }
    if drag_over {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(14),
            Stroke::new(1.0, p.accent_glow),
            StrokeKind::Outside,
        );
    }

    let stats = match zone {
        Zone::Source => app.source_stats,
        Zone::Target => app.target_stats,
    };
    let icon_color = if has_paths || drag_over || hovered { p.accent } else { p.text_3 };

    let mut clicked_folder = false;
    let mut clicked_files = false;

    let inner_rect = rect.shrink2(egui::vec2(16.0, 12.0));
    let mut child = ui.new_child(UiBuilder::new().max_rect(inner_rect));
    child.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space(20.0);
        draw_folder_icon(ui, icon_color);
        ui.add_space(2.0);
        let label = match zone {
            Zone::Source => "SOURCE",
            Zone::Target => "TARGET",
        };
        ui.label(RichText::new(label).size(10.0).strong().color(p.text_3));
        ui.add_space(2.0);

        match zone {
            Zone::Source if has_paths => {
                let text = if app.sources.len() == 1 {
                    shorten_path(&app.sources[0])
                } else {
                    format!("{} items", app.sources.len())
                };
                let tip = app
                    .sources
                    .iter()
                    .map(|s| s.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\n");
                let resp = ui.add(
                    Label::new(RichText::new(text).monospace().size(11.0).color(p.accent)).wrap(),
                );
                resp.on_hover_text(tip);
                if let Some(stats) = stats {
                    chips_row(ui, stats, p);
                }
            }
            Zone::Source => {
                ui.label(RichText::new("Drop folder or files here").size(12.0).color(p.text_2));
            }
            Zone::Target if has_paths => {
                let full = app.target.as_ref().map(|t| t.display().to_string()).unwrap_or_default();
                let display = app.target.as_ref().map(|t| shorten_path(t)).unwrap_or_default();
                let resp = ui.add(
                    Label::new(RichText::new(display).monospace().size(11.0).color(p.accent)).wrap(),
                );
                resp.on_hover_text(full);
                if let Some(stats) = stats {
                    chips_row(ui, stats, p);
                }
            }
            Zone::Target => {
                ui.label(RichText::new("Drop folder here").size(12.0).color(p.text_2));
            }
        }

        ui.add_space(6.0);
        let font = egui::FontId::proportional(12.0);
        let gap = 6.0;
        let texts: &[&str] = match zone {
            Zone::Source => &["folder", "·", "files"],
            Zone::Target => &["browse"],
        };
        let mut total = 0.0;
        for (i, text) in texts.iter().enumerate() {
            if i > 0 {
                total += gap;
            }
            total += ui.painter().layout_no_wrap((*text).to_string(), font.clone(), p.accent).size().x;
        }
        ui.allocate_ui_with_layout(
            egui::vec2(total, 20.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = gap;
                match zone {
                    Zone::Source => {
                        if link(ui, "folder", p).clicked() {
                            clicked_folder = true;
                        }
                        ui.label(RichText::new("·").size(12.0).color(p.text_3));
                        if link(ui, "files", p).clicked() {
                            clicked_files = true;
                        }
                    }
                    Zone::Target => {
                        if link(ui, "browse", p).clicked() {
                            clicked_folder = true;
                        }
                    }
                }
            },
        );

        if zone == Zone::Target {
            if let Some(msg) = app.active_target_error() {
                ui.add_space(2.0);
                ui.label(RichText::new(msg).size(11.0).color(p.danger));
                ui.ctx().request_repaint_after(Duration::from_millis(200));
            }
        }
    });

    if clicked_folder {
        app.browse_folder(zone);
    } else if clicked_files {
        app.browse_files();
    } else if zone_response.clicked() {
        app.browse_folder(zone);
    }
}

fn link(ui: &mut Ui, text: &str, p: &Palette) -> egui::Response {
    ui.link(RichText::new(text).size(12.0).color(p.accent))
}

fn chips_row(ui: &mut Ui, stats: Stats, p: &Palette) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        chip(ui, &plural(stats.files, "file"), p);
        chip(ui, &plural(stats.folders, "folder"), p);
        chip(ui, &format_bytes(stats.bytes), p);
    });
}

fn chip(ui: &mut Ui, text: &str, p: &Palette) {
    Frame::new()
        .fill(p.panel2)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(10.0).monospace().color(p.text_3));
        });
}

fn draw_folder_icon(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(40.0, 30.0), Sense::hover());
    let stroke = Stroke::new(1.5, color);
    let x0 = rect.left();
    let y0 = rect.top();
    let pts = [
        Pos2::new(x0, y0 + 7.0),
        Pos2::new(x0 + 13.0, y0 + 7.0),
        Pos2::new(x0 + 16.0, y0 + 2.0),
        Pos2::new(x0 + 38.0, y0 + 2.0),
        Pos2::new(x0 + 38.0, y0 + 29.0),
        Pos2::new(x0, y0 + 29.0),
    ];
    for i in 0..pts.len() {
        ui.painter().line_segment([pts[i], pts[(i + 1) % pts.len()]], stroke);
    }
}

fn dashed_rounded_rect(painter: &Painter, rect: Rect, radius: f32, stroke: Stroke) {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let mut pts: Vec<Pos2> = Vec::new();
    let arc = |cx: f32, cy: f32, a0: f32, a1: f32, pts: &mut Vec<Pos2>| {
        for i in 0..=6 {
            let a = a0 + (a1 - a0) * i as f32 / 6.0;
            pts.push(Pos2::new(cx + r * a.cos(), cy + r * a.sin()));
        }
    };
    use std::f32::consts::{FRAC_PI_2, PI};
    pts.push(Pos2::new(rect.left() + r, rect.top()));
    pts.push(Pos2::new(rect.right() - r, rect.top()));
    arc(rect.right() - r, rect.top() + r, -FRAC_PI_2, 0.0, &mut pts);
    pts.push(Pos2::new(rect.right(), rect.bottom() - r));
    arc(rect.right() - r, rect.bottom() - r, 0.0, FRAC_PI_2, &mut pts);
    pts.push(Pos2::new(rect.left() + r, rect.bottom()));
    arc(rect.left() + r, rect.bottom() - r, FRAC_PI_2, PI, &mut pts);
    pts.push(Pos2::new(rect.left(), rect.top() + r));
    arc(rect.left() + r, rect.top() + r, PI, 1.5 * PI, &mut pts);

    let dash = 5.0f32;
    let gap = 4.0f32;
    let mut on = true;
    let mut remaining = dash;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg = (b - a).length();
        if seg <= 0.0 {
            continue;
        }
        let dir = (b - a) / seg;
        let mut pos = 0.0;
        while pos < seg {
            let step = remaining.min(seg - pos);
            if on {
                painter.line_segment([a + dir * pos, a + dir * (pos + step)], stroke);
            }
            pos += step;
            remaining -= step;
            if remaining <= 0.0001 {
                on = !on;
                remaining = if on { dash } else { gap };
            }
        }
    }
}

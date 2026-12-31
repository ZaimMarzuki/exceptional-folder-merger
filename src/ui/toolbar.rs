use egui::{
    Align, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke, StrokeKind, Ui,
};

use crate::app::{MergerApp, Theme};
use crate::core::Strategy;
use crate::ui::theme::{self, Palette};

pub fn show(app: &mut MergerApp, ui: &mut Ui, p: &Palette) {
    let frame = Frame::new()
        .fill(p.panel)
        .inner_margin(Margin::symmetric(20, 0))
        .corner_radius(CornerRadius::same(0));
    let resp = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), 48.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(
                    RichText::new("EXCEPTIONAL FOLDER MERGER")
                        .size(13.0)
                        .strong()
                        .color(p.text_2),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    theme_toggle(app, ui, p);
                    ui.add_space(6.0);
                    egui::ComboBox::from_id_salt("strategy")
                        .selected_text(app.strategy.label())
                        .show_ui(ui, |ui| {
                            for s in Strategy::ALL {
                                ui.selectable_value(&mut app.strategy, s, s.label());
                            }
                        })
                        .response
                        .widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::ComboBox,
                                ui.is_enabled(),
                                "Conflict rename",
                            )
                        });
                    ui.label(RichText::new("Conflict rename").size(12.0).color(p.text_3));
                });
            },
        );
    });
    let rect = resp.response.rect;
    ui.painter()
        .hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, p.border));
}

fn theme_toggle(app: &mut MergerApp, ui: &mut Ui, p: &Palette) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), Sense::click());
    let hovered = response.hovered();
    let fill = if hovered { p.border } else { p.panel2 };
    let stroke = Stroke::new(1.0, if hovered { p.border_hi } else { p.border });
    ui.painter()
        .rect(rect, CornerRadius::same(4), fill, stroke, StrokeKind::Inside);

    let c = rect.center();
    let icon = if hovered { p.accent } else { p.text_2 };
    match app.theme {
        Theme::Dark => {
            // Crescent moon.
            ui.painter().circle_filled(c, 5.0, icon);
            ui.painter().circle_filled(c + egui::vec2(2.6, -2.0), 4.2, fill);
        }
        Theme::Light => {
            ui.painter().circle_filled(c, 3.2, icon);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = egui::vec2(a.cos(), a.sin());
                ui.painter()
                    .line_segment([c + d * 5.0, c + d * 7.0], Stroke::new(1.2, icon));
            }
        }
    }

    let response = response.on_hover_text("Toggle light/dark mode");
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), "Toggle light/dark mode")
    });
    if response.clicked() {
        app.toggle_theme();
        theme::apply(ui.ctx(), app.theme);
    }
}

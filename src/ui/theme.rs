use std::path::PathBuf;

use egui::{
    Color32, FontData, FontFamily, FontId, Stroke, TextStyle, Visuals,
};

use crate::app::Theme;

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color32,
    pub panel: Color32,
    pub panel2: Color32,
    pub zone: Color32,
    pub border: Color32,
    pub border_hi: Color32,
    pub accent: Color32,
    pub accent_dim: Color32,
    pub accent_glow: Color32,
    pub danger: Color32,
    pub danger_dim: Color32,
    pub ok: Color32,
    pub text: Color32,
    pub text_2: Color32,
    pub text_3: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub fn palette(theme: Theme) -> Palette {
    match theme {
        Theme::Dark => Palette {
            bg: rgb(0x0f1014),
            panel: rgb(0x1a1d24),
            panel2: rgb(0x12141a),
            zone: rgb(0x14171e),
            border: rgb(0x2a2d38),
            border_hi: rgb(0x3a3d4d),
            accent: rgb(0x00d4ff),
            accent_dim: Color32::from_rgba_unmultiplied(0, 212, 255, 31),
            accent_glow: Color32::from_rgba_unmultiplied(0, 212, 255, 64),
            danger: rgb(0xff4d6d),
            danger_dim: Color32::from_rgba_unmultiplied(255, 77, 109, 31),
            ok: rgb(0x3ddc84),
            text: rgb(0xe8eaf0),
            text_2: rgb(0x8a8fa8),
            text_3: rgb(0x555a6e),
        },
        Theme::Light => Palette {
            bg: rgb(0xf2f4f8),
            panel: rgb(0xffffff),
            panel2: rgb(0xeaecf2),
            zone: rgb(0xf8f9fc),
            border: rgb(0xd4d8e4),
            border_hi: rgb(0xb8bdd0),
            accent: rgb(0x0099bb),
            accent_dim: Color32::from_rgba_unmultiplied(0, 153, 187, 26),
            accent_glow: Color32::from_rgba_unmultiplied(0, 153, 187, 51),
            danger: rgb(0xe0223e),
            danger_dim: Color32::from_rgba_unmultiplied(224, 34, 62, 20),
            ok: rgb(0x1a9e54),
            text: rgb(0x1a1d26),
            text_2: rgb(0x5a6070),
            text_3: rgb(0x9298aa),
        },
    }
}

pub fn setup(ctx: &egui::Context, theme: Theme) {
    register_fonts(ctx);
    apply(ctx, theme);
}

fn register_fonts(ctx: &egui::Context) {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    let fonts = root.join("Fonts");

    if let Ok(bytes) = std::fs::read(fonts.join("segoeui.ttf")) {
        ctx.add_font(egui::FontInsert {
            name: "Segoe UI".to_owned(),
            data: FontData::from_owned(bytes),
            families: vec![egui::InsertFontFamily {
                family: FontFamily::Proportional,
                priority: egui::FontPriority::Highest,
            }],
        });
    }
    if let Ok(bytes) = std::fs::read(fonts.join("consola.ttf")) {
        ctx.add_font(egui::FontInsert {
            name: "Consolas".to_owned(),
            data: FontData::from_owned(bytes),
            families: vec![egui::InsertFontFamily {
                family: FontFamily::Monospace,
                priority: egui::FontPriority::Highest,
            }],
        });
    }
}

pub fn apply(ctx: &egui::Context, theme: Theme) {
    ctx.set_visuals_of(egui::Theme::Dark, build_visuals(Theme::Dark));
    ctx.set_visuals_of(egui::Theme::Light, build_visuals(Theme::Light));
    ctx.set_theme(match theme {
        Theme::Dark => egui::ThemePreference::Dark,
        Theme::Light => egui::ThemePreference::Light,
    });
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.text_styles.insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Button, FontId::new(13.0, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Monospace, FontId::new(12.0, FontFamily::Monospace));
        style.text_styles.insert(TextStyle::Small, FontId::new(10.0, FontFamily::Proportional));
        style.text_styles.insert(TextStyle::Heading, FontId::new(16.0, FontFamily::Proportional));
    });
}

fn build_visuals(theme: Theme) -> Visuals {
    let p = palette(theme);
    let mut v = match theme {
        Theme::Dark => Visuals::dark(),
        Theme::Light => Visuals::light(),
    };
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.extreme_bg_color = p.panel2;
    v.faint_bg_color = p.panel2;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.hyperlink_color = p.accent;
    v.selection = egui::style::Selection {
        bg_fill: p.accent_dim,
        stroke: Stroke::new(1.0, p.accent),
    };
    v.override_text_color = None;

    v.widgets.noninteractive.bg_fill = p.panel;
    v.widgets.noninteractive.weak_bg_fill = p.panel;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);

    v.widgets.inactive.bg_fill = p.panel2;
    v.widgets.inactive.weak_bg_fill = p.panel2;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text);

    v.widgets.hovered.bg_fill = p.border;
    v.widgets.hovered.weak_bg_fill = p.border;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.border_hi);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text);

    v.widgets.active.bg_fill = p.accent_dim;
    v.widgets.active.weak_bg_fill = p.accent_dim;
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0, p.accent);

    v
}

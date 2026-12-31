pub mod drop_zones;
pub mod panels;
pub mod theme;
pub mod toolbar;

use std::path::Path;

use egui::{Frame, Margin, Painter, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, Ui};

use crate::app::{MergerApp, Phase, Zone};
use crate::core::{MergeResult, Plan, Stats};

pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_string();
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let i = ((bytes as f64).log(1024.0).floor() as usize).min(units.len() - 1);
    if i == 0 {
        format!("{bytes} B")
    } else {
        let value = bytes as f64 / 1024f64.powi(i as i32);
        format!("{value:.1} {}", units[i])
    }
}

pub fn shorten_path(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let parts: Vec<&str> = s.split('/').collect();
    if parts.len() <= 3 {
        s
    } else {
        format!("…/{}/{}", parts[parts.len() - 2], parts[parts.len() - 1])
    }
}

pub(crate) fn plural(n: u64, word: &str) -> String {
    format!("{n} {word}{}", if n == 1 { "" } else { "s" })
}

pub fn preview_summary(plan: &Plan) -> String {
    let n = plan.actions.len();
    let renames = plan.actions.iter().filter(|a| a.renamed).count();
    let mut s = plural(n as u64, "file");
    if renames > 0 {
        s.push_str(&format!(" · {renames} renamed"));
    }
    s
}

pub fn preview_estimate(stats: Option<&Stats>, plan: &Plan) -> Option<String> {
    let stats = stats?;
    let n = plan.actions.len();
    let renames = plan.actions.iter().filter(|a| a.renamed).count();
    let clean = n - renames;
    let mut parts = vec![format!("{} moving", format_bytes(stats.bytes))];
    if renames > 0 {
        parts.push(format!(
            "{renames} conflict{} → renamed",
            if renames == 1 { "" } else { "s" }
        ));
    }
    parts.push(format!(
        "{clean} clean cop{}",
        if clean == 1 { "y" } else { "ies" }
    ));
    Some(parts.join("  ·  "))
}

pub fn done_meta(result: &MergeResult) -> String {
    let mut s = format!("{} moved", plural(result.moved as u64, "file"));
    if !result.errors.is_empty() {
        s.push_str(&format!(
            " · {}",
            plural(result.errors.len() as u64, "error")
        ));
    }
    s
}

pub fn draw(app: &mut MergerApp, ui: &mut Ui) {
    let p = theme::palette(app.theme);
    ui.painter().rect_filled(ui.max_rect(), 0.0, p.bg);

    Frame::new()
        .fill(p.bg)
        .inner_margin(Margin::same(0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            toolbar::show(app, ui, &p);

            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin::symmetric(24, 24))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            let avail = ui.available_width();
                            let arrow_w = 64.0;
                            let zone_h = 190.0;
                            let zone_w = ((avail - arrow_w) / 2.0).max(180.0);

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                drop_zones::show(app, ui, Zone::Source, egui::vec2(zone_w, zone_h), &p);
                                let (rect, _) =
                                    ui.allocate_exact_size(egui::vec2(arrow_w, zone_h), Sense::hover());
                                draw_arrow(ui.painter(), rect, &p);
                                drop_zones::show(app, ui, Zone::Target, egui::vec2(zone_w, zone_h), &p);
                            });

                            ui.add_space(20.0);
                            panels::action_bar(app, ui, &p);

                            if let Some(err) = app.preview_error.as_ref() {
                                ui.add_space(6.0);
                                ui.label(RichText::new(err).size(12.0).color(p.danger));
                            }

                            ui.add_space(20.0);
                            match app.phase {
                                Phase::Preview => panels::preview(app, ui, &p),
                                Phase::Progress => panels::progress(app, ui, &p),
                                Phase::Done => panels::done(app, ui, &p),
                                Phase::Idle | Phase::Scanning => {}
                            }
                            ui.add_space(8.0);
                        });
                });
        });
}

fn draw_arrow(painter: &Painter, rect: Rect, p: &theme::Palette) {
    let c = rect.center();
    let stroke = Stroke::new(1.5, p.text_3);
    painter.line_segment([Pos2::new(c.x - 20.0, c.y), Pos2::new(c.x + 20.0, c.y)], stroke);
    painter.line_segment(
        [Pos2::new(c.x + 12.0, c.y - 7.0), Pos2::new(c.x + 20.0, c.y)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(c.x + 12.0, c.y + 7.0), Pos2::new(c.x + 20.0, c.y)],
        stroke,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Action, MergeResult, Plan, Stats};
    use std::path::PathBuf;

    fn plan(actions: Vec<Action>) -> Plan {
        Plan { actions, source_dirs: vec![] }
    }
    fn action(name: &str, renamed: bool) -> Action {
        Action { src: PathBuf::from(name), dest: PathBuf::from(name), renamed }
    }

    #[test]
    fn format_bytes_matches_js_rounding() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(10 * 1024 * 1024), "10.0 MB");
    }

    #[test]
    fn shorten_path_keeps_last_two_segments_for_deep_paths() {
        assert_eq!(shorten_path(std::path::Path::new("C:/a/b")), "C:/a/b");
        assert_eq!(shorten_path(std::path::Path::new("C:\\Users\\x\\file.txt")), "…/x/file.txt");
    }

    #[test]
    fn preview_copy_matches_electron() {
        let p = plan(vec![action("a.txt", false), action("b.txt", true)]);
        assert_eq!(preview_summary(&p), "2 files · 1 renamed");
        let stats = Stats { files: 2, folders: 0, bytes: 2048 };
        assert_eq!(
            preview_estimate(Some(&stats), &p).as_deref(),
            Some("2.0 KB moving  ·  1 conflict → renamed  ·  1 clean copy")
        );
        assert_eq!(preview_summary(&plan(vec![action("a.txt", false)])), "1 file");
        assert_eq!(preview_estimate(None, &p), None);
    }

    #[test]
    fn done_meta_matches_electron() {
        assert_eq!(done_meta(&MergeResult { moved: 2, errors: vec![] }), "2 files moved");
        assert_eq!(
            done_meta(&MergeResult { moved: 1, errors: vec!["e".into()] }),
            "1 file moved · 1 error"
        );
        assert_eq!(done_meta(&MergeResult { moved: 0, errors: vec![] }), "0 files moved");
    }
}

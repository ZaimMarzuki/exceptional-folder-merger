use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use egui::{Pos2, Rect};

use crate::core::{
    MergeResult, Plan, Progress, Stats, Strategy, build_plan, execute, inspect_paths, path_key,
    scan_stats,
};

const TARGET_ERROR_TTL: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Source,
    Target,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Scanning,
    Preview,
    Progress,
    Done,
}

#[derive(Debug)]
enum BgMsg {
    SourceStats { generation: u64, stats: Stats },
    TargetStats { generation: u64, stats: Stats },
    PreviewDone { generation: u64, result: Result<Plan, String> },
    MergeProgress(Progress),
    MergeDone(MergeResult),
}

#[derive(Debug, Clone)]
pub enum DropMsg {
    Hover { pos: (f32, f32) },
    Leave,
    Drop { pos: (f32, f32), paths: Vec<PathBuf> },
}

pub struct MergerApp {
    pub sources: Vec<PathBuf>,
    pub target: Option<PathBuf>,
    pub strategy: Strategy,
    pub source_stats: Option<Stats>,
    pub target_stats: Option<Stats>,
    pub plan: Option<Plan>,
    pub phase: Phase,
    pub preview_error: Option<String>,
    pub progress: Progress,
    pub result: Option<MergeResult>,
    pub target_error: Option<(String, Instant)>,
    pub hover_zone: Option<Zone>,
    pub source_rect: Option<Rect>,
    pub target_rect: Option<Rect>,
    pub theme: Theme,
    pub drop_tx: Sender<DropMsg>,
    ctx: egui::Context,
    bg_tx: Sender<BgMsg>,
    bg_rx: Receiver<BgMsg>,
    drop_rx: Receiver<DropMsg>,
    sources_gen: u64,
    target_gen: u64,
    preview_gen: u64,
    _drop_handle: Option<crate::drop_target::DropHandle>,
}

impl MergerApp {
    pub fn new_headless(ctx: egui::Context) -> Self {
        let (bg_tx, bg_rx) = mpsc::channel();
        let (drop_tx, drop_rx) = mpsc::channel();
        Self {
            sources: Vec::new(),
            target: None,
            strategy: Strategy::Counter,
            source_stats: None,
            target_stats: None,
            plan: None,
            phase: Phase::Idle,
            preview_error: None,
            progress: Progress { current: PathBuf::new(), done: 0, total: 0 },
            result: None,
            target_error: None,
            hover_zone: None,
            source_rect: None,
            target_rect: None,
            theme: Theme::Dark,
            drop_tx,
            ctx,
            bg_tx,
            bg_rx,
            drop_rx,
            sources_gen: 0,
            target_gen: 0,
            preview_gen: 0,
            _drop_handle: None,
        }
    }

    fn reset_transient(&mut self) {
        self.plan = None;
        self.preview_error = None;
        self.result = None;
        self.progress = Progress { current: PathBuf::new(), done: 0, total: 0 };
        self.phase = Phase::Idle;
        self.preview_gen += 1;
    }

    pub fn set_sources(&mut self, paths: Vec<PathBuf>) {
        if self.phase == Phase::Progress {
            return;
        }
        let mut seen = HashSet::new();
        self.sources = paths
            .into_iter()
            .filter(|p| seen.insert(path_key(p)))
            .collect();
        self.reset_transient();
        self.sources_gen += 1;
        self.source_stats = None;

        if !self.sources.is_empty() {
            let generation = self.sources_gen;
            let sources = self.sources.clone();
            let tx = self.bg_tx.clone();
            let ctx = self.ctx.clone();
            thread::spawn(move || {
                let stats = scan_stats(&sources);
                let _ = tx.send(BgMsg::SourceStats { generation, stats });
                ctx.request_repaint();
            });
        }
    }

    pub fn set_target(&mut self, path: PathBuf) {
        if self.phase == Phase::Progress {
            return;
        }
        self.target = Some(path);
        self.target_error = None;
        self.reset_transient();
        self.target_gen += 1;
        self.target_stats = None;

        let generation = self.target_gen;
        let target = self.target.clone().expect("just set");
        let tx = self.bg_tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let stats = scan_stats(std::slice::from_ref(&target));
            let _ = tx.send(BgMsg::TargetStats { generation, stats });
            ctx.request_repaint();
        });
    }

    pub fn request_preview(&mut self) {
        if !self.preview_enabled() {
            return;
        }
        self.preview_gen += 1;
        let generation = self.preview_gen;
        self.phase = Phase::Scanning;
        self.preview_error = None;
        self.plan = None;

        let sources = self.sources.clone();
        let target = self.target.clone().expect("preview_enabled checks target");
        let strategy = self.strategy;
        let tx = self.bg_tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let result = build_plan(&sources, &target, strategy).map_err(|e| e.to_string());
            let _ = tx.send(BgMsg::PreviewDone { generation, result });
            ctx.request_repaint();
        });
    }

    pub fn start_merge(&mut self) {
        if !self.run_enabled() {
            return;
        }
        self.phase = Phase::Progress;
        self.result = None;
        self.preview_error = None;
        let total = self.plan.as_ref().map(|p| p.actions.len()).unwrap_or(0);
        self.progress = Progress { current: PathBuf::new(), done: 0, total };

        let sources = self.sources.clone();
        let target = self.target.clone().expect("run_enabled checks target");
        let strategy = self.strategy;
        let tx = self.bg_tx.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            let result = match build_plan(&sources, &target, strategy) {
                Ok(plan) => execute(&plan, |p| {
                    let _ = tx.send(BgMsg::MergeProgress(p));
                    ctx.request_repaint();
                }),
                Err(e) => MergeResult { moved: 0, errors: vec![e.to_string()] },
            };
            let _ = tx.send(BgMsg::MergeDone(result));
            ctx.request_repaint();
        });
    }

    pub fn reset(&mut self) {
        self.sources.clear();
        self.target = None;
        self.source_stats = None;
        self.target_stats = None;
        self.target_error = None;
        self.hover_zone = None;
        self.sources_gen += 1;
        self.target_gen += 1;
        self.reset_transient();
    }

    pub fn poll_worker(&mut self) {
        while let Ok(msg) = self.bg_rx.try_recv() {
            match msg {
                BgMsg::SourceStats { generation, stats } => {
                    if generation == self.sources_gen {
                        self.source_stats = Some(stats);
                    }
                }
                BgMsg::TargetStats { generation, stats } => {
                    if generation == self.target_gen {
                        self.target_stats = Some(stats);
                    }
                }
                BgMsg::PreviewDone { generation, result } => {
                    if generation == self.preview_gen && self.phase == Phase::Scanning {
                        match result {
                            Ok(plan) => {
                                self.plan = Some(plan);
                                self.phase = Phase::Preview;
                            }
                            Err(msg) => {
                                self.phase = Phase::Idle;
                                self.preview_error = Some(format!("Preview failed: {msg}"));
                            }
                        }
                    }
                }
                BgMsg::MergeProgress(p) => {
                    if self.phase == Phase::Progress {
                        self.progress = p;
                    }
                }
                BgMsg::MergeDone(r) => {
                    if self.phase == Phase::Progress {
                        self.result = Some(r);
                        self.phase = Phase::Done;
                    }
                }
            }
        }
    }

    pub fn preview_enabled(&self) -> bool {
        !self.sources.is_empty()
            && self.target.is_some()
            && matches!(self.phase, Phase::Idle | Phase::Preview)
    }

    pub fn run_enabled(&self) -> bool {
        self.phase == Phase::Preview && self.plan.is_some()
    }

    pub fn zone_at(&self, pos: Pos2) -> Option<Zone> {
        if self.source_rect.is_some_and(|r| r.contains(pos)) {
            Some(Zone::Source)
        } else if self.target_rect.is_some_and(|r| r.contains(pos)) {
            Some(Zone::Target)
        } else {
            None
        }
    }

    pub fn handle_drop_hover(&mut self, pos: Option<Pos2>) {
        if self.phase == Phase::Progress {
            self.hover_zone = None;
            return;
        }
        self.hover_zone = pos.and_then(|p| self.zone_at(p));
    }

    pub fn handle_drop(&mut self, pos: Option<Pos2>, paths: Vec<PathBuf>) {
        if self.phase == Phase::Progress || paths.is_empty() {
            return;
        }
        let Some(zone) = pos.and_then(|p| self.zone_at(p)) else {
            return;
        };
        match zone {
            Zone::Source => self.set_sources(paths),
            Zone::Target => {
                let infos = inspect_paths(&paths);
                if infos.len() == 1 && infos[0].kind == crate::core::PathKind::Folder {
                    self.set_target(infos[0].path.clone());
                } else {
                    self.set_target_error("Target must be a folder.");
                }
            }
        }
    }

    pub fn set_target_error(&mut self, msg: &str) {
        self.target_error = Some((msg.to_string(), Instant::now() + TARGET_ERROR_TTL));
    }

    pub fn active_target_error(&self) -> Option<&str> {
        self.target_error
            .as_ref()
            .filter(|(_, until)| Instant::now() < *until)
            .map(|(msg, _)| msg.as_str())
    }

    pub fn client_to_points(&self, pos: (f32, f32)) -> Pos2 {
        let ppp = self.ctx.pixels_per_point();
        Pos2::new(pos.0 / ppp, pos.1 / ppp)
    }

    pub fn poll_drops(&mut self) {
        while let Ok(msg) = self.drop_rx.try_recv() {
            match msg {
                DropMsg::Hover { pos } => {
                    let p = self.client_to_points(pos);
                    self.handle_drop_hover(Some(p));
                }
                DropMsg::Leave => self.handle_drop_hover(None),
                DropMsg::Drop { pos, paths } => {
                    self.handle_drop_hover(None);
                    let p = self.client_to_points(pos);
                    self.handle_drop(Some(p), paths);
                }
            }
        }
    }

    pub fn toggle_theme(&mut self) {
        self.theme = match self.theme {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
        };
    }
}

impl MergerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        let mut app = Self::new_headless(ctx.clone());
        if let Some(storage) = cc.storage {
            if let Some(theme) = eframe::get_value::<String>(storage, "theme") {
                app.theme = if theme == "light" { Theme::Light } else { Theme::Dark };
            }
        }
        crate::ui::theme::setup(&ctx, app.theme);
        app._drop_handle = crate::drop_target::install(cc, app.drop_tx.clone(), ctx.clone());
        app
    }

    pub fn browse_folder(&mut self, zone: Zone) {
        if self.phase == Phase::Progress {
            return;
        }
        if let Some(path) = rfd::FileDialog::new().pick_folder() {
            match zone {
                Zone::Source => self.set_sources(vec![path]),
                Zone::Target => self.set_target(path),
            }
        }
    }

    pub fn browse_files(&mut self) {
        if self.phase == Phase::Progress {
            return;
        }
        if let Some(paths) = rfd::FileDialog::new().pick_files() {
            if !paths.is_empty() {
                self.set_sources(paths);
            }
        }
    }

    pub(crate) fn logic_tick(&mut self, ctx: &egui::Context) {
        self.poll_worker();
        self.poll_drops();
        if let Some((_, until)) = &self.target_error {
            if Instant::now() >= *until {
                self.target_error = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
    }
}

impl eframe::App for MergerApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.logic_tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        crate::ui::draw(self, ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let theme = match self.theme {
            Theme::Dark => "dark",
            Theme::Light => "light",
        };
        eframe::set_value(storage, "theme", &theme.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;
    use std::time::{Duration, Instant};

    fn write_file(path: &Path, content: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn wait_for(app: &mut MergerApp, mut pred: impl FnMut(&MergerApp) -> bool) {
        let start = Instant::now();
        loop {
            app.poll_worker();
            app.poll_drops();
            if pred(app) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "timed out waiting for state");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn app() -> MergerApp {
        MergerApp::new_headless(egui::Context::default())
    }

    #[test]
    fn preview_and_run_are_gated_by_state() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::create_dir(&target).unwrap();
        let file = dir.path().join("a.txt");
        write_file(&file, "x");

        let mut app = app();
        assert!(!app.preview_enabled());
        assert!(!app.run_enabled());

        app.set_sources(vec![file.clone(), file]);
        assert_eq!(app.sources.len(), 1);
        assert!(!app.preview_enabled());
        wait_for(&mut app, |a| a.source_stats.is_some());
        assert_eq!(app.source_stats.unwrap().files, 1);

        app.set_target(target.clone());
        assert!(app.preview_enabled());
        assert!(!app.run_enabled());
        wait_for(&mut app, |a| a.target_stats.is_some());

        app.request_preview();
        assert_eq!(app.phase, Phase::Scanning);
        assert!(!app.preview_enabled());
        wait_for(&mut app, |a| a.phase == Phase::Preview);
        assert!(app.plan.is_some());
        assert!(app.run_enabled());
    }

    #[test]
    fn preview_failure_sets_inline_error_and_returns_to_idle() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        let target = src.join("merged");
        fs::create_dir_all(&target).unwrap();
        write_file(&src.join("a.txt"), "x");

        let mut app = app();
        app.set_sources(vec![src]);
        app.set_target(target);
        app.request_preview();
        wait_for(&mut app, |a| a.phase == Phase::Idle && a.preview_error.is_some());

        assert_eq!(
            app.preview_error.as_deref(),
            Some("Preview failed: Target folder is inside a source folder. Merge cancelled.")
        );
        assert!(app.plan.is_none());
        assert!(app.preview_enabled());
        assert!(!app.run_enabled());
    }

    #[test]
    fn run_merge_moves_files_and_keeps_existing_target_file() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::create_dir(&target).unwrap();
        write_file(&target.join("note.txt"), "existing");
        let src = dir.path().join("note.txt");
        write_file(&src, "new");

        let mut app = app();
        app.set_sources(vec![src.clone()]);
        app.set_target(target.clone());
        app.request_preview();
        wait_for(&mut app, |a| a.phase == Phase::Preview);

        app.start_merge();
        assert_eq!(app.phase, Phase::Progress);
        assert!(!app.preview_enabled());
        wait_for(&mut app, |a| a.phase == Phase::Done);

        let result = app.result.clone().unwrap();
        assert_eq!(result.moved, 1);
        assert!(result.errors.is_empty());
        assert_eq!(app.progress.done, 1);
        assert_eq!(app.progress.total, 1);
        assert_eq!(fs::read_to_string(target.join("note.txt")).unwrap(), "existing");
        assert_eq!(fs::read_to_string(target.join("note_1.txt")).unwrap(), "new");
        assert!(!src.exists());
        assert!(!app.preview_enabled());
        assert!(!app.run_enabled());

        app.reset();
        assert!(app.sources.is_empty());
        assert!(app.target.is_none());
        assert!(app.plan.is_none());
        assert!(app.source_stats.is_none());
        assert!(app.result.is_none());
        assert_eq!(app.phase, Phase::Idle);
    }

    #[test]
    fn stale_stats_are_dropped_when_sources_change() {
        let dir = tempfile::tempdir().unwrap();
        let big = dir.path().join("big");
        write_file(&big.join("a.txt"), "x");
        write_file(&big.join("b.txt"), "x");
        let small = dir.path().join("small");
        write_file(&small.join("c.txt"), "x");

        let mut app = app();
        app.set_sources(vec![big]);
        app.set_sources(vec![small]);
        wait_for(&mut app, |a| a.source_stats.is_some());
        assert_eq!(app.source_stats.unwrap().files, 1);
    }

    #[test]
    fn handle_drop_routes_to_source_and_validates_target() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::create_dir(&target).unwrap();
        let file = dir.path().join("a.txt");
        write_file(&file, "x");
        let folder = dir.path().join("folder");
        fs::create_dir(&folder).unwrap();

        let mut app = app();
        app.source_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 100.0)));
        app.target_rect = Some(egui::Rect::from_min_size(egui::pos2(120.0, 0.0), egui::vec2(100.0, 100.0)));

        app.handle_drop(Some(egui::pos2(50.0, 50.0)), vec![file.clone()]);
        assert_eq!(app.sources, vec![file.clone()]);
        assert!(app.target.is_none());

        app.handle_drop(Some(egui::pos2(170.0, 50.0)), vec![file.clone()]);
        assert!(app.target.is_none());
        assert_eq!(app.active_target_error(), Some("Target must be a folder."));

        app.handle_drop(Some(egui::pos2(170.0, 50.0)), vec![folder.clone(), file.clone()]);
        assert!(app.target.is_none());

        app.handle_drop(Some(egui::pos2(170.0, 50.0)), vec![folder.clone()]);
        assert_eq!(app.target, Some(folder));
        assert_eq!(app.active_target_error(), None);

        app.handle_drop(None, vec![file]);
        assert_eq!(app.sources.len(), 1);
    }

    #[test]
    fn inputs_are_ignored_while_progress_is_active() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        fs::create_dir(&folder).unwrap();
        let file = dir.path().join("a.txt");
        write_file(&file, "x");

        let mut app = app();
        app.set_sources(vec![file]);
        app.phase = Phase::Progress;
        app.handle_drop(Some(egui::pos2(10.0, 10.0)), vec![folder.clone()]);
        app.handle_drop(Some(egui::pos2(10.0, 10.0)), vec![folder]);

        assert_eq!(app.sources.len(), 1);
        assert!(app.sources[0].ends_with("a.txt"));
        assert!(app.target.is_none());
    }

    #[test]
    fn poll_drops_converts_client_pixels_and_routes_hover_and_drop() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        write_file(&file, "x");

        let mut app = app();
        app.source_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 100.0)));
        app.target_rect = Some(egui::Rect::from_min_size(egui::pos2(120.0, 0.0), egui::vec2(100.0, 100.0)));

        app.drop_tx.send(DropMsg::Hover { pos: (50.0, 50.0) }).unwrap();
        app.poll_drops();
        assert_eq!(app.hover_zone, Some(Zone::Source));

        app.drop_tx.send(DropMsg::Leave).unwrap();
        app.poll_drops();
        assert_eq!(app.hover_zone, None);

        app.drop_tx.send(DropMsg::Drop { pos: (150.0, 50.0), paths: vec![file.clone()] }).unwrap();
        app.poll_drops();
        assert_eq!(app.hover_zone, None);
        assert!(app.target.is_none());
        assert_eq!(app.active_target_error(), Some("Target must be a folder."));

        app.drop_tx.send(DropMsg::Drop { pos: (50.0, 50.0), paths: vec![file] }).unwrap();
        app.poll_drops();
        assert_eq!(app.sources.len(), 1);
    }

    #[test]
    fn expired_target_error_is_cleared_and_repaint_stops() {
        fn frame(ctx: &egui::Context, app: &mut MergerApp) -> Duration {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                let c = ui.ctx().clone();
                app.logic_tick(&c);
                crate::ui::draw(app, ui);
            });
            let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            out.drop_without_applying_deltas();
            delay
        }

        let ctx = egui::Context::default();
        let mut app = MergerApp::new_headless(ctx.clone());
        app.target_error =
            Some(("Target must be a folder.".into(), Instant::now() + Duration::from_secs(4)));
        let mut last = Duration::ZERO;
        for _ in 0..3 {
            last = frame(&ctx, &mut app);
        }
        assert!(app.target_error.is_some());
        assert!(
            last <= Duration::from_millis(250),
            "active error should schedule a repaint, got {last:?}"
        );

        let ctx = egui::Context::default();
        let mut app = MergerApp::new_headless(ctx.clone());
        app.target_error =
            Some(("Target must be a folder.".into(), Instant::now() - Duration::from_millis(1)));
        let mut last = Duration::ZERO;
        for _ in 0..5 {
            last = frame(&ctx, &mut app);
        }
        assert!(app.target_error.is_none());
        assert!(app.active_target_error().is_none());
        assert!(
            last > Duration::from_secs(1),
            "expired error must not keep repainting, got {last:?}"
        );
    }
}

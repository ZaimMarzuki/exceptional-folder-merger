use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use exceptional_folder_merger::app::{MergerApp, Phase, Theme};

fn write_file(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

#[test]
fn preview_and_run_flow_through_the_ui() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    write_file(&target.join("note.txt"), "existing");
    let src = dir.path().join("note.txt");
    write_file(&src, "new");

    let mut harness = Harness::new_eframe(|cc| MergerApp::new(cc));
    harness.run();

    assert!(harness.get_by_label("Preview merge").accesskit_node().is_disabled());

    harness.state_mut().set_sources(vec![src.clone()]);
    harness.state_mut().set_target(target.clone());
    harness.run();

    harness.get_by_label("Preview merge").click();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        harness.step();
        if harness.state().phase == Phase::Preview {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "preview timed out: phase={:?} err={:?}",
            harness.state().phase,
            harness.state().preview_error
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    harness.run();
    assert!(harness.query_by_label_contains("note_1.txt").is_some());

    harness.get_by_label("Run merge").click();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        harness.step();
        if harness.state().phase == Phase::Done {
            break;
        }
        assert!(Instant::now() < deadline, "merge timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
    harness.run();
    assert!(target.join("note_1.txt").exists());
    assert!(harness.query_by_label("Merge another").is_some());
    harness.get_by_label("Merge another").click();
    harness.run();
    assert!(harness.state().sources.is_empty());
}

#[test]
fn theme_toggle_switches_theme() {
    let mut harness = Harness::new_eframe(|cc| MergerApp::new(cc));
    harness.run();
    assert_eq!(harness.state().theme, Theme::Dark);
    harness.get_by_label("Toggle light/dark mode").click();
    harness.run();
    assert_eq!(harness.state().theme, Theme::Light);
}

#[test]
fn preview_table_virtualizes_large_plans() {
    use exceptional_folder_merger::app::Phase;
    use exceptional_folder_merger::core::{Action, Plan};
    use std::path::PathBuf;

    let mut harness = Harness::new_eframe(|cc| MergerApp::new(cc));
    harness.run();
    {
        let app = harness.state_mut();
        app.plan = Some(Plan {
            actions: (0..500)
                .map(|i| Action {
                    src: PathBuf::from(format!("s\\file_{i}.txt")),
                    dest: PathBuf::from(format!("d\\file_{i}.txt")),
                    renamed: false,
                })
                .collect(),
            source_dirs: vec![],
        });
        app.phase = Phase::Preview;
    }
    harness.run();
    assert!(harness.query_by_label_contains("s/file_0.txt").is_some());
    let rendered = harness.query_all_by_label_contains("file_").count();
    assert!(
        rendered < 100,
        "expected virtualized rows, got {rendered} rendered labels"
    );
}

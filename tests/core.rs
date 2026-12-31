use std::fs;
use std::path::{Path, PathBuf};

use exceptional_folder_merger::core::*;

fn write_file(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

#[test]
fn inspect_paths_classifies_folders_files_and_missing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let folder = root.join("folder");
    let file = root.join("file.txt");
    fs::create_dir(&folder).unwrap();
    write_file(&file, "x");

    let result = inspect_paths(&[folder.clone(), file.clone(), root.join("missing.txt")]);

    assert_eq!(
        result,
        vec![
            PathInfo { path: folder, kind: PathKind::Folder },
            PathInfo { path: file, kind: PathKind::File },
            PathInfo { path: root.join("missing.txt"), kind: PathKind::Missing },
        ]
    );
}

#[test]
fn is_same_or_inside_handles_equal_nested_and_sibling_paths() {
    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().join("src");
    let child = parent.join("nested").join("x");
    let sibling = dir.path().join("src2").join("x");

    assert!(is_same_or_inside(&parent, &parent));
    assert!(is_same_or_inside(&child, &parent));
    assert!(!is_same_or_inside(&sibling, &parent));
    assert!(!is_same_or_inside(dir.path(), &parent));
}

#[cfg(windows)]
#[test]
fn is_same_or_inside_is_case_insensitive_on_windows() {
    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().join("Src");
    let child = dir.path().join("src").join("Merged");

    assert!(is_same_or_inside(&child, &parent));
    assert_eq!(path_key(&parent), path_key(&dir.path().join("SRC")));
}

#[test]
fn expand_sources_maps_a_loose_file_to_its_file_name() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("notes.txt");
    write_file(&file, "x");

    let result = expand_sources(std::slice::from_ref(&file)).unwrap();

    assert_eq!(result.dirs, Vec::<PathBuf>::new());
    assert_eq!(result.files, vec![ExpandedFile { src: file, rel: PathBuf::from("notes.txt") }]);
}

#[test]
fn expand_sources_keeps_relative_structure_inside_a_dropped_folder() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    write_file(&src.join("a.txt"), "x");
    write_file(&src.join("sub").join("b.txt"), "x");

    let result = expand_sources(&[src.clone()]).unwrap();
    let mut files = result.files.clone();
    files.sort_by(|a, b| a.rel.cmp(&b.rel));

    assert_eq!(result.dirs, vec![src.clone()]);
    assert_eq!(
        files,
        vec![
            ExpandedFile { src: src.join("a.txt"), rel: PathBuf::from("a.txt") },
            ExpandedFile {
                src: src.join("sub").join("b.txt"),
                rel: PathBuf::from("sub").join("b.txt"),
            },
        ]
    );
}

#[test]
fn expand_sources_counts_an_overlapping_file_once() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    let inner = src.join("sub").join("b.txt");
    write_file(&inner, "x");

    let result = expand_sources(&[src.clone(), inner.clone()]).unwrap();

    assert_eq!(result.dirs, vec![src]);
    assert_eq!(result.files.len(), 1);
    assert_eq!(result.files[0].src, inner);
}

#[test]
fn expand_sources_dedups_repeated_paths_and_mixes_folders_with_loose_files() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    let loose = dir.path().join("loose").join("note.txt");
    write_file(&src.join("a.txt"), "x");
    write_file(&loose, "x");

    let result = expand_sources(&[src.clone(), loose.clone()]).unwrap();
    let mut rels: Vec<PathBuf> = result.files.iter().map(|f| f.rel.clone()).collect();
    rels.sort();

    assert_eq!(rels, vec![PathBuf::from("a.txt"), PathBuf::from("note.txt")]);
    assert_eq!(result.dirs, vec![src]);

    let again = expand_sources(&[loose.clone(), loose]).unwrap();
    assert_eq!(again.files.len(), 1);
}

#[test]
fn expand_sources_errors_on_a_missing_source() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nope");
    let result = expand_sources(&[missing]);
    assert!(matches!(result, Err(PlanError::Source(_))));
}

#[test]
fn scan_stats_combines_a_folder_and_loose_files() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    write_file(&src.join("a.txt"), "abc");
    write_file(&src.join("sub").join("b.txt"), "de");
    let loose = dir.path().join("c.txt");
    write_file(&loose, "wxyz");

    assert_eq!(scan_stats(&[src, loose]), Stats { files: 3, folders: 1, bytes: 9 });
}

#[test]
fn scan_stats_ignores_missing_sources() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(scan_stats(&[dir.path().join("missing")]), Stats::default());
}

use exceptional_folder_merger::core::Strategy;

#[test]
fn build_plan_puts_loose_files_in_the_target_root() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    let a = dir.path().join("a.txt");
    let b = dir.path().join("b.txt");
    write_file(&a, "x");
    write_file(&b, "x");

    let plan = build_plan(&[a.clone(), b.clone()], &target, Strategy::Counter).unwrap();

    assert_eq!(
        plan.actions,
        vec![
            Action { src: a, dest: target.join("a.txt"), renamed: false },
            Action { src: b, dest: target.join("b.txt"), renamed: false },
        ]
    );
    assert!(plan.source_dirs.is_empty());
}

#[test]
fn build_plan_preserves_folder_structure_when_merging_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    write_file(&src.join("a.txt"), "x");
    write_file(&src.join("sub").join("b.txt"), "x");

    let plan = build_plan(&[src.clone()], &target, Strategy::Counter).unwrap();
    let mut dests: Vec<PathBuf> = plan.actions.iter().map(|a| a.dest.clone()).collect();
    dests.sort();

    assert_eq!(dests, vec![target.join("a.txt"), target.join("sub").join("b.txt")]);
    assert!(plan.actions.iter().all(|a| !a.renamed));
    assert_eq!(plan.source_dirs, vec![src]);
}

#[test]
fn build_plan_suffixes_loose_files_whose_names_collide() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    write_file(&target.join("note.txt"), "existing");
    let one = dir.path().join("one").join("note.txt");
    let two = dir.path().join("two").join("note.txt");
    write_file(&one, "one");
    write_file(&two, "two");

    let plan = build_plan(&[one.clone(), two.clone()], &target, Strategy::Counter).unwrap();
    let by_src = |p: &Path| plan.actions.iter().find(|a| a.src == p).unwrap();

    assert_eq!(by_src(&one).dest, target.join("note_1.txt"));
    assert!(by_src(&one).renamed);
    assert_eq!(by_src(&two).dest, target.join("note_2.txt"));
    assert!(by_src(&two).renamed);
}

#[test]
fn build_plan_requires_an_existing_target_folder() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    write_file(&file, "x");

    let missing = build_plan(std::slice::from_ref(&file), &dir.path().join("missing"), Strategy::Counter);
    assert_eq!(missing.unwrap_err().to_string(), "Target folder not found.");

    let not_dir = build_plan(std::slice::from_ref(&file), &file, Strategy::Counter);
    assert_eq!(not_dir.unwrap_err().to_string(), "Target is not a folder.");
}

#[test]
fn build_plan_refuses_when_the_target_is_inside_a_source_folder() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    let target = src.join("merged");
    fs::create_dir_all(&target).unwrap();
    write_file(&src.join("a.txt"), "x");

    for t in [&target, &src] {
        let err = build_plan(&[src.clone()], t, Strategy::Counter).unwrap_err();
        assert_eq!(err.to_string(), "Target folder is inside a source folder. Merge cancelled.");
    }

    let sibling = dir.path().join("src2");
    fs::create_dir(&sibling).unwrap();
    assert!(build_plan(&[src], &sibling, Strategy::Counter).is_ok());
}

#[test]
fn build_plan_skips_a_loose_file_that_already_sits_in_the_target_root() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    let keep = target.join("keep.txt");
    write_file(&keep, "x");

    let plan = build_plan(&[keep], &target, Strategy::Counter).unwrap();
    assert!(plan.actions.is_empty());
}

#[test]
fn build_plan_claims_destinations_across_sources() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    let f1 = dir.path().join("f1").join("x.txt");
    let f2 = dir.path().join("f2").join("x.txt");
    write_file(&f1, "1");
    write_file(&f2, "2");

    let plan = build_plan(&[f1.clone(), f2.clone()], &target, Strategy::Counter).unwrap();
    let dest_of = |p: &Path| plan.actions.iter().find(|a| a.src == p).unwrap().dest.clone();
    assert_eq!(dest_of(&f1), target.join("x.txt"));
    assert_eq!(dest_of(&f2), target.join("x_1.txt"));
}

#[test]
fn build_plan_processes_overlapping_sources_first_wins() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    let bundle = dir.path().join("bundle");
    let inner = bundle.join("b.txt");
    write_file(&inner, "x");

    let plan = build_plan(&[inner.clone(), bundle.clone()], &target, Strategy::Counter).unwrap();

    assert_eq!(plan.actions.len(), 1);
    assert_eq!(plan.actions[0].src, inner);
    assert_eq!(plan.actions[0].dest, target.join("b.txt"));
}

#[cfg(windows)]
#[test]
fn build_plan_treats_case_variant_names_as_the_same_destination_on_windows() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    let lower = dir.path().join("one").join("a.txt");
    let upper = dir.path().join("two").join("A.txt");
    write_file(&lower, "1");
    write_file(&upper, "2");

    let plan = build_plan(&[lower, upper.clone()], &target, Strategy::Counter).unwrap();
    let second = plan.actions.iter().find(|a| a.src == upper).unwrap();
    assert!(second.renamed);
    assert_eq!(second.dest.file_name().unwrap(), "A_1.txt");
}

#[test]
fn build_plan_date_strategy_uses_utc_date_and_falls_back_to_counter() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    write_file(&target.join("note.txt"), "existing");
    let src = dir.path().join("note.txt");
    write_file(&src, "new");

    let dated = target.join(format!("note_{}.txt", utc_date_string()));
    let plan = build_plan(std::slice::from_ref(&src), &target, Strategy::Date).unwrap();
    assert_eq!(plan.actions[0].dest, dated);
    assert!(plan.actions[0].renamed);

    write_file(&dated, "already dated");
    let plan = build_plan(std::slice::from_ref(&src), &target, Strategy::Date).unwrap();
    assert_eq!(plan.actions[0].dest, target.join("note_1.txt"));
}

#[test]
fn build_plan_random_strategy_uses_four_hex_chars() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    write_file(&target.join("note.txt"), "existing");
    let src = dir.path().join("note.txt");
    write_file(&src, "new");

    let plan = build_plan(&[src], &target, Strategy::Random).unwrap();
    let name = plan.actions[0].dest.file_name().unwrap().to_string_lossy().to_string();
    assert!(name.starts_with("note_") && name.ends_with(".txt"));
    let suffix = &name["note_".len()..name.len() - ".txt".len()];
    assert_eq!(suffix.len(), 4);
    assert!(suffix.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)));
}

#[test]
fn execute_moves_files_and_removes_emptied_source_folders() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    write_file(&src.join("a.txt"), "alpha");
    write_file(&src.join("sub").join("b.txt"), "bravo");

    let plan = build_plan(&[src.clone()], &target, Strategy::Counter).unwrap();
    let mut progress = Vec::new();
    let result = execute(&plan, |p| progress.push(p));

    assert_eq!(result.moved, 2);
    assert!(result.errors.is_empty());
    assert_eq!(fs::read_to_string(target.join("a.txt")).unwrap(), "alpha");
    assert_eq!(fs::read_to_string(target.join("sub").join("b.txt")).unwrap(), "bravo");
    assert!(!src.exists());
    assert_eq!(progress.len(), 2);
    assert_eq!(progress.iter().map(|p| p.done).collect::<Vec<_>>(), vec![1, 2]);
    assert!(progress.iter().all(|p| p.total == 2));
}

#[test]
fn execute_keeps_the_source_folder_when_a_move_fails() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    write_file(&src.join("stuck.txt"), "safe");
    let gone = src.join("gone.txt");

    let plan = Plan {
        actions: vec![Action { src: gone.clone(), dest: target.join("gone.txt"), renamed: false }],
        source_dirs: vec![src.clone()],
    };
    let result = execute(&plan, |_| {});

    assert_eq!(result.moved, 0);
    assert_eq!(result.errors.len(), 1);
    assert!(result.errors[0].starts_with(&format!("{}: ", gone.display())));
    assert!(src.exists());
    assert_eq!(fs::read_to_string(src.join("stuck.txt")).unwrap(), "safe");
}

#[test]
fn execute_never_deletes_the_folder_loose_files_came_from() {
    let dir = tempfile::tempdir().unwrap();
    let parent = dir.path().join("one");
    let file = parent.join("a.txt");
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    write_file(&file, "x");

    let plan = build_plan(std::slice::from_ref(&file), &target, Strategy::Counter).unwrap();
    execute(&plan, |_| {});

    assert!(!file.exists());
    assert!(parent.exists());
}

#[test]
fn execute_removes_empty_subdirectories_but_keeps_nonempty_parents() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir_all(src.join("empty_sub")).unwrap();
    write_file(&src.join("keep").join("file.txt"), "x");

    let plan = Plan { actions: vec![], source_dirs: vec![src.clone()] };
    execute(&plan, |_| {});

    assert!(!src.join("empty_sub").exists());
    assert!(src.join("keep").join("file.txt").exists());
    assert!(src.exists());
}

#[test]
fn remove_empty_tree_removes_a_fully_empty_tree() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir_all(src.join("a").join("b")).unwrap();
    assert!(remove_empty_tree(&src));
    assert!(!src.exists());
    assert!(!remove_empty_tree(&src));
}

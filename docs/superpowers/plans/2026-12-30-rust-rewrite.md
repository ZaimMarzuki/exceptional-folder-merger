# Rust Rewrite Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the Electron Exceptional Folder Merger with a pure-Rust egui/eframe desktop app: same merge behavior, native dialogs, per-zone OS drag-and-drop, dark/light theme, async preview/merge.

**Architecture:** A pure core library (`src/core/`, std + rand only) implements expand/plan/execute/stats and is covered by real-filesystem tests. `src/app.rs` holds UI state, background worker channels, and drop routing; `src/ui/` draws it with egui; `src/drop_target.rs` installs a custom Windows OLE `IDropTarget` so dropped files route to the right zone by drop point. `src/main.rs` boots eframe.

**Tech Stack:** Rust 1.99 (edition 2024, MSVC), egui/eframe 0.38.1 (glow renderer), rfd 0.18, rand 0.10, raw-window-handle 0.6, windows-sys 0.61, tempfile 3 + egui_kittest 0.38.1 (dev).

**Spec:** `docs/superpowers/specs/2026-12-30-rust-rewrite-design.md`

## Global Constraints

- Platform: Windows 11 x64, Rust `x86_64-pc-windows-msvc`, edition 2024. App must compile cross-platform; the custom drop target is `cfg(windows)`.
- No ES/Node/WebView runtime. No network at runtime.
- Core (`src/core/`) has no egui/windows dependencies and is always testable with `cargo test`.
- Merge semantics, error strings, strategy labels, and UI copy follow the spec's Parity section exactly:
  - `Target folder not found.`, `Target is not a folder.`, `Target folder is inside a source folder. Merge cancelled.`, `Target must be a folder.`, `Preview failed: {message}`.
  - Strategies `Counter` / `Date` / `Random` with labels `Incrementing counter`, `Date suffix (YYYY-MM-DD)`, `Random 4-char suffix`.
- Path identity is case-insensitive on Windows (`path_key`) for dedupe, claimed destinations, target containment, in-place skip.
- Never overwrite; source dirs deleted only when empty; inputs ignored while `Phase::Progress`.
- Version floors: eframe/egui/egui_kittest `0.38.1`, rfd `0.18`, rand `0.10`, tempfile `3`, windows-sys `0.61`, raw-window-handle `0.6.2`.
- Commit after every task. Do not add Co-Authored-By/attribution lines to commits. Do not touch untracked `node_modules/`.
- For exact egui 0.38 APIs (`CentralPanel::show(ui, …)`, `scope_builder`, `UiBuilder`, `Frame::corner_radius`, `ComboBox::from_id_salt`, etc.) consult Context7 `/emilk/egui` or the downloaded crate sources before guessing.

## Review Focus

- Dropping a file or multiple items onto TARGET (OS drag, real drop point) must show inline `Target must be a folder.` (~4 s) and leave the target unchanged. (Unit test Task 5 `handle_drop` + manual check Task 7.)
- Moving across drives (source and target on different volumes) must fall back to copy + delete source and report success; no source file left behind. (Manual check with a second volume in Task 7; code path Task 4.)
- A source path that vanished after selection must not crash: Preview shows `Preview failed: ...` inline and the UI stays usable. (Task 3 error + Task 5 test.)
- A read-only/denied destination must land in the Done panel's error list (`{src}: {message}`) while other files still move. (Task 4 error loop + manual.)
- While a merge is running, drops and browse attempts must not change sources/target. (Task 5 test `inputs_ignored_during_progress` + manual.)

---

### Task 1: Cargo scaffold, path identity, `inspect_paths`

**Files:**
- Create: `Cargo.toml`
- Create: `src/lib.rs`
- Create: `src/core/mod.rs`
- Create: `src/core/paths.rs`
- Create: `tests/core.rs`
- Modify: `.gitignore`

**Interfaces:**
- Produces:
  - `core::PathKind { Folder, File, Missing }`
  - `core::PathInfo { pub path: PathBuf, pub kind: PathKind }`
  - `core::path_key(path: &Path) -> String`
  - `core::is_same_or_inside(child: &Path, parent: &Path) -> bool`
  - `core::inspect_paths(paths: &[PathBuf]) -> Vec<PathInfo>`

- [ ] **Step 1: Create the Cargo project files**

`Cargo.toml`:

```toml
[package]
name = "exceptional-folder-merger"
version = "0.1.0"
edition = "2024"

[dependencies]

[dev-dependencies]
tempfile = "3"
```

(Leave the default lib name `exceptional_folder_merger`; the binary target is auto-discovered from `src/main.rs` once Task 6 creates it.)

`src/lib.rs`:

```rust
pub mod core;
```

`.gitignore`: add `/target/` (keep existing `node_modules/`).

- [ ] **Step 2: Write the failing tests**

Create `tests/core.rs`:

```rust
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
```

- [ ] **Step 3: Run tests to verify they fail**

Run: `cargo test`
Expected: compile error — `core` module/items missing.

- [ ] **Step 4: Implement `src/core/paths.rs` and `src/core/mod.rs`**

`src/core/mod.rs`:

```rust
pub mod paths;

pub use paths::{inspect_paths, is_same_or_inside, path_key, PathInfo, PathKind};
```

`src/core/paths.rs` rules:
- `path_key`: `std::path::absolute(path)` (fallback to the input on error), then stringify with `to_string_lossy`, normalize `\` to `/`, strip trailing `/` except for root (`"/"` or `"x:/"`), and on `cfg!(windows)` lowercase the whole string with `to_lowercase()`. Non-Windows keeps case.
- `is_same_or_inside`: compare keys; `child == parent` or `child.strip_prefix(parent)` starts with `'/'` (so `src2` never matches `src`).
- `inspect_paths`: `fs::metadata(p)` → `is_dir()` → `Folder`, else `File`; error → `Missing`; keep the original `path` in `PathInfo`.

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test`
Expected: 3 tests pass (2 on non-Windows).

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml Cargo.lock .gitignore src/lib.rs src/core/mod.rs src/core/paths.rs tests/core.rs
git commit -m "feat: scaffold Rust core with path identity and inspect_paths"
```

---

### Task 2: `expand_sources` and `scan_stats`

**Files:**
- Create: `src/core/sources.rs`
- Modify: `src/core/mod.rs`
- Test: `tests/core.rs`

**Interfaces:**
- Consumes: `path_key`, `PathKind` (Task 1).
- Produces:
  - `core::PlanError { TargetNotFound, TargetNotFolder, TargetInsideSource, Source(String) }` with `Display` (exact strings below) and `std::error::Error`.
  - `core::ExpandedFile { pub src: PathBuf, pub rel: PathBuf }`
  - `core::ExpandedSources { pub files: Vec<ExpandedFile>, pub dirs: Vec<PathBuf> }`
  - `core::expanded_files`? No — only the two functions below.
  - `core::expand_sources(sources: &[PathBuf]) -> Result<ExpandedSources, PlanError>`
  - `core::Stats { pub files: u64, pub folders: u64, pub bytes: u64 }` (derive `Default`)
  - `core::scan_stats(sources: &[PathBuf]) -> Stats`

- [ ] **Step 1: Write the failing tests**

Append to `tests/core.rs`:

```rust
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
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test`
Expected: compile errors (`expand_sources`, `ExpandedFile`, `Stats`, `PlanError` missing).

- [ ] **Step 3: Implement `PlanError` in `src/core/mod.rs` and `src/core/sources.rs`**

`PlanError::Display` exact strings:
- `TargetNotFound` → `Target folder not found.`
- `TargetNotFolder` → `Target is not a folder.`
- `TargetInsideSource` → `Target folder is inside a source folder. Merge cancelled.`
- `Source(msg)` → write `msg`.

`src/core/sources.rs` rules:
- `expand_sources`:
  - For each input: `abs = std::path::absolute(source)`; `fs::metadata(&abs)` — error becomes `PlanError::Source(format!("{}: {}", abs.display(), err))`.
  - Folder: dedupe by `path_key(abs)` in `seen_dirs` (push to `dirs` on first sight); recurse `fs::read_dir` (errors → `PlanError::Source` with the failing path), entry `file_type()`: dir → recurse; else file → if `seen_files` (Set of `path_key`) absent, push `ExpandedFile { src: full, rel: full.strip_prefix(root_dir) }`.
  - File: if `seen_files` absent, push `ExpandedFile { src: abs, rel: PathBuf::from(abs.file_name()) }`.
  - Order is source order; readdir order inside folders is unspecified (tests sort).
- `scan_stats`:
  - For each source: `abs = absolute`; `fs::metadata`; error → skip.
  - Dir: recurse — counts subdirectories in `folders`, all files in `files`, sums `metadata(full).len()` into `bytes` (skip unreadable); readdir/subdir errors are skipped, not fatal.
  - File: `files += 1`, `bytes += meta.len()`.
- Export `expand_sources, scan_stats, ExpandedFile, ExpandedSources, Stats` from `core/mod.rs`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test`
Expected: 10 tests pass.

- [ ] **Step 5: Commit**

```bash
git add src/core/mod.rs src/core/sources.rs tests/core.rs
git commit -m "feat: expand sources and scan stats across folders and loose files"
```

---

### Task 3: `build_plan` with conflict strategies and UTC date

**Files:**
- Modify: `Cargo.toml` (add `rand = "0.10"`)
- Create: `src/core/plan.rs`
- Modify: `src/core/mod.rs`
- Test: `tests/core.rs` (+ unit tests inside `src/core/plan.rs`)

**Interfaces:**
- Consumes: `expand_sources`, `is_same_or_inside`, `path_key`, `PlanError`.
- Produces:
  - `core::Action { pub src: PathBuf, pub dest: PathBuf, pub renamed: bool }`
  - `core::Plan { pub actions: Vec<Action>, pub source_dirs: Vec<PathBuf> }`
  - `core::Strategy { Counter, Date, Random }` (`Clone, Copy, Debug, PartialEq, Eq, Default`; `Counter` is default); `Strategy::ALL: [Strategy; 3]`; `Strategy::label(self) -> &'static str`.
  - `core::build_plan(sources: &[PathBuf], target: &Path, strategy: Strategy) -> Result<Plan, PlanError>`
  - `core::utc_date_string() -> String` (`YYYY-MM-DD`, UTC)

- [ ] **Step 1: Write the failing integration tests**

Append to `tests/core.rs`:

```rust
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
```

- [ ] **Step 2: Write the failing unit tests in `src/core/plan.rs`**

Create `src/core/plan.rs` with the module skeleton and a `#[cfg(test)] mod tests`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::path::{Path, PathBuf};

    fn taken(names: &[&str]) -> impl FnMut(&Path) -> bool + '_ {
        let set: HashSet<String> = names.iter().map(|s| s.to_string()).collect();
        move |p: &Path| set.contains(&p.file_name().unwrap().to_string_lossy().to_string())
    }

    fn resolve(name: &str, strategy: Strategy, is_taken: &mut dyn FnMut(&Path) -> bool,
               random: &mut dyn FnMut() -> String) -> String {
        let dest = PathBuf::from("t").join(name);
        resolve_destination(&dest, strategy, is_taken, "2026-12-30", random)
            .file_name().unwrap().to_string_lossy().to_string()
    }

    #[test]
    fn civil_from_days_matches_known_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(11016), (2000, 2, 29));
        assert_eq!(civil_from_days(20817), (2026, 12, 30));
    }

    #[test]
    fn counter_strategy_increments_until_free() {
        let mut fixed = || "abcd".to_string();
        assert_eq!(resolve("note.txt", Strategy::Counter, &mut taken(&["note.txt"]), &mut fixed), "note_1.txt");
        assert_eq!(
            resolve("note.txt", Strategy::Counter, &mut taken(&["note.txt", "note_1.txt"]), &mut fixed),
            "note_2.txt"
        );
    }

    #[test]
    fn date_strategy_uses_date_then_counter() {
        let mut fixed = || "abcd".to_string();
        assert_eq!(
            resolve("note.txt", Strategy::Date, &mut taken(&["note.txt"]), &mut fixed),
            "note_2026-12-30.txt"
        );
        assert_eq!(
            resolve("note.txt", Strategy::Date, &mut taken(&["note.txt", "note_2026-12-30.txt"]), &mut fixed),
            "note_1.txt"
        );
    }

    #[test]
    fn random_strategy_uses_suffix_then_counter() {
        let mut fixed = || "abcd".to_string();
        assert_eq!(
            resolve("note.txt", Strategy::Random, &mut taken(&["note.txt"]), &mut fixed),
            "note_abcd.txt"
        );
        assert_eq!(
            resolve("note.txt", Strategy::Random, &mut taken(&["note.txt", "note_abcd.txt"]), &mut fixed),
            "note_1.txt"
        );
    }

    #[test]
    fn suffixes_handle_multiple_dots_no_extension_and_unicode() {
        let mut fixed = || "abcd".to_string();
        assert_eq!(resolve("archive.tar.gz", Strategy::Counter, &mut taken(&["archive.tar.gz"]), &mut fixed), "archive.tar_1.gz");
        assert_eq!(resolve("README", Strategy::Counter, &mut taken(&["README"]), &mut fixed), "README_1");
        assert_eq!(
            resolve("résumé final.txt", Strategy::Counter, &mut taken(&["résumé final.txt"]), &mut fixed),
            "résumé final_1.txt"
        );
    }
}
```

- [ ] **Step 3: Run tests to verify they fail**

Run: `cargo test`
Expected: compile errors (`build_plan`, `Strategy`, `resolve_destination`, `civil_from_days`, etc. missing).

- [ ] **Step 4: Implement `src/core/plan.rs` and update `src/core/mod.rs`**

`core/mod.rs` additions: `pub mod plan;`, export `build_plan, utc_date_string, Strategy`; define and export `Action`, `Plan` structs (derive `Debug, Clone, PartialEq, Eq`).

`Strategy`:
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Strategy {
    #[default]
    Counter,
    Date,
    Random,
}
impl Strategy {
    pub const ALL: [Strategy; 3] = [Strategy::Counter, Strategy::Date, Strategy::Random];
    pub const fn label(self) -> &'static str {
        match self {
            Strategy::Counter => "Incrementing counter",
            Strategy::Date => "Date suffix (YYYY-MM-DD)",
            Strategy::Random => "Random 4-char suffix",
        }
    }
}
```

`build_plan` rules:
- `target_abs = std::path::absolute(target)`; `fs::metadata(&target_abs)` error → `TargetNotFound`; not dir → `TargetNotFolder`.
- `expanded = expand_sources(sources)?`.
- For each dir in `expanded.dirs`: if `is_same_or_inside(&target_abs, dir)` → `TargetInsideSource`.
- `claimed: HashSet<String>` of `path_key(dest)`.
- For each `ExpandedFile { src, rel }`:
  - `dest = target_abs.join(&rel)`; if `path_key(&dest) == path_key(&src)` → `continue` (in-place skip).
  - `is_taken(p) = claimed.contains(&path_key(p)) || p.exists()`.
  - If `is_taken(&dest)`: `dest = resolve_destination(&dest, strategy, &mut is_taken, &today, &mut random)`, `renamed = true`, else false. Define the closure inside the loop body so the borrow of `claimed` ends before `claimed.insert(path_key(&dest))`.
  - `claimed.insert(path_key(&dest))`; push `Action { src, dest, renamed }`.
- `today = utc_date_string()`; random closure `|| format!("{:04x}", rand::random::<u16>())`.
- Return `Plan { actions, source_dirs: expanded.dirs }`.

`resolve_destination(dest: &Path, strategy: Strategy, is_taken: &mut dyn FnMut(&Path) -> bool, date: &str, random_suffix: &mut dyn FnMut() -> String) -> PathBuf`:
- Already-taken destination with extension/stem split as in JS: `Path::extension()` / `Path::file_stem()`; build suffixed file names by appending `_{suffix}` to the stem and re-attaching `.ext` (use `OsString` ops so non-UTF8 stems survive).
- `Date` tries `{stem}_{date}{.ext}` first, then counter; `Random` calls `random_suffix()` once, tries `{stem}_{suffix}{.ext}`, then counter; `Counter` goes straight to counter `n = 1, 2, …` until `is_taken` is false.

`utc_date_string`: days since Unix epoch = `SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() / 86_400`; `civil_from_days(days as i64)`; format `{:04}-{:02}-{:02}`. `civil_from_days(days: i64) -> (i64, u32, u32)` uses Howard Hinnant's algorithm (era = floor-div by 146097). Unit tests pin 0/11016/20817.

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test`
Expected: all tests pass (10 existing + 11 integration + 5 unit).

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml Cargo.lock src/core/mod.rs src/core/plan.rs tests/core.rs
git commit -m "feat: build merge plans with counter, date and random suffixing"
```

---

### Task 4: `execute` and safe source cleanup

**Files:**
- Create: `src/core/execute.rs`
- Modify: `src/core/mod.rs`
- Test: `tests/core.rs`

**Interfaces:**
- Consumes: `Plan`, `Action`, `Progress`.
- Produces:
  - `core::Progress { pub current: PathBuf, pub done: usize, pub total: usize }`
  - `core::MergeResult { pub moved: usize, pub errors: Vec<String> }` (derive `Default`)
  - `core::execute(plan: &Plan, on_progress: impl FnMut(Progress)) -> MergeResult`
  - `core::remove_empty_tree(dir: &Path) -> bool`

- [ ] **Step 1: Write the failing tests**

Append to `tests/core.rs`:

```rust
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
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test`
Expected: compile errors (`execute`, `remove_empty_tree`, `Progress`, `MergeResult` missing).

- [ ] **Step 3: Implement `src/core/execute.rs` and `Progress` in `mod.rs`**

- `Progress` in `core/mod.rs` (derive Debug, Clone, PartialEq, Eq); export `execute, remove_empty_tree, MergeResult`.
- `execute`:
  - For each `(i, action)`: `create_dir_all(parent)` then `fs::rename(src, dest)`; if rename error has `kind() == ErrorKind::CrossesDevices` → `fs::copy(src, dest)` then `fs::remove_file(src)`. Success → `moved += 1`; any error → `errors.push(format!("{}: {}", src.display(), err))`.
  - Always call `on_progress(Progress { current: src.clone(), done: i + 1, total })` after each action.
  - After loop: for each `dir` in `&plan.source_dirs` → `remove_empty_tree(dir)` (ignore result).
  - Return `MergeResult { moved, errors }`.
- `remove_empty_tree(dir) -> bool`: `fs::read_dir(dir)` failing → `false`. Recurse into subdirectories; any file or non-removed child makes `empty = false`; if empty, `fs::remove_dir(dir)` → `true` on success, else `false`. Use `DirEntry::file_type()` (does not follow symlinks).

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test`
Expected: all tests pass (31 total).

- [ ] **Step 5: Commit**

```bash
git add src/core/mod.rs src/core/execute.rs tests/core.rs
git commit -m "feat: execute merges with cross-device fallback and empty-only cleanup"
```

---

### Task 5: App state machine, workers, drop routing (headless)

**Files:**
- Modify: `Cargo.toml` (add `egui = "0.38.1"`)
- Modify: `src/lib.rs` (`pub mod app;`)
- Create: `src/app.rs` (with `#[cfg(test)] mod tests`)

**Interfaces:**
- Consumes: `core::*`.
- Produces (all `pub` from `app`):
  - `Zone { Source, Target }`, `Theme { Dark, Light }`, `Phase { Idle, Scanning, Preview, Progress, Done }`
  - `BgMsg` (private or pub enum), `DropMsg { Hover { pos: (f32, f32) }, Leave, Drop { pos: (f32, f32), paths: Vec<PathBuf> } }`
  - `MergerApp` with pub fields: `sources: Vec<PathBuf>`, `target: Option<PathBuf>`, `strategy: Strategy`, `source_stats: Option<Stats>`, `target_stats: Option<Stats>`, `plan: Option<Plan>`, `phase: Phase`, `preview_error: Option<String>`, `progress: Progress`, `result: Option<MergeResult>`, `target_error: Option<(String, Instant)>`, `hover_zone: Option<Zone>`, `source_rect: Option<Rect>`, `target_rect: Option<Rect>`, `theme: Theme`
  - Methods: `new_headless(ctx: egui::Context) -> Self`, `set_sources(&mut self, paths: Vec<PathBuf>)`, `set_target(&mut self, path: PathBuf)`, `request_preview(&mut self)`, `start_merge(&mut self)`, `reset(&mut self)`, `poll_worker(&mut self)`, `poll_drops(&mut self)`, `handle_drop_hover(&mut self, pos: Option<Pos2>)`, `handle_drop(&mut self, pos: Option<Pos2>, paths: Vec<PathBuf>)`, `zone_at(&self, pos: Pos2) -> Option<Zone>`, `preview_enabled(&self) -> bool`, `run_enabled(&self) -> bool`, `active_target_error(&self) -> Option<&str>`, `toggle_theme(&mut self)`, `client_to_points(&self, pos: (f32, f32)) -> Pos2`, `set_target_error(&mut self, msg: &str)`
  - `drop_tx: std::sync::mpsc::Sender<DropMsg>` (pub(crate) or pub; Task 7 hands a clone to the drop target)

- [ ] **Step 1: Write the failing tests**

Create `src/app.rs` with the type/struct skeleton omitted for now and this test module:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};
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
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test`
Expected: compile errors (app types/methods missing).

- [ ] **Step 3: Implement `src/app.rs`**

Structure (see Interfaces for exact names):
- `MergerApp` fields as listed plus private: `ctx: egui::Context`, `bg_tx: Sender<BgMsg>`, `bg_rx: Receiver<BgMsg>`, `drop_tx/dispatcher`, `drop_rx: Receiver<DropMsg>`, `sources_gen: u64`, `target_gen: u64`, `preview_gen: u64`. Make `drop_tx` pub (Task 7 and tests need it).
- `new_headless(ctx)`: creates channels, `theme: Dark`, `strategy: Counter`, defaults.
- `set_sources(paths)`:
  - If `phase == Progress` return (extra guard; drops already filtered).
  - Dedupe by `path_key` preserving order → `self.sources`.
  - Reset transient state: `plan = None`, `preview_error = None`, `result = None`, `progress = Progress { current: PathBuf::new(), done: 0, total: 0 }`, `phase = Idle`, `preview_gen += 1`, `sources_gen += 1`, `source_stats = None`.
  - If non-empty: spawn thread `scan_stats(&sources)` → `bg_tx.send(BgMsg::SourceStats { gen, stats })` → `ctx.request_repaint()`.
- `set_target(path)`: guard Progress; set target; clear `target_error`; same transient reset + `target_gen += 1`, `target_stats = None`; spawn `scan_stats(&[path])` → `TargetStats`.
- `request_preview()`: `if !self.preview_enabled() { return; }`; `preview_gen += 1`; `phase = Scanning`; `preview_error = None`; `plan = None`; clone sources/target/strategy; thread runs `build_plan(...).map_err(|e| e.to_string())` → `PreviewDone { gen, result }` + repaint.
- `start_merge()`: `if !self.run_enabled() { return; }`; `phase = Progress`; `result = None`; `progress.total = plan.actions.len()`; thread: re-run `build_plan` with current fields; on `Ok(plan)` run `execute(&plan, |p| { send MergeProgress(p); repaint; })`; on `Err(e)` build `MergeResult { moved: 0, errors: vec![e.to_string()] }`; send `MergeDone(result)` + repaint.
- `reset()`: clear sources/target/stats/plan/preview_error/result/progress/target_error/hover_zone; increment all gens and `preview_gen`; `phase = Idle`; keep `strategy` and `theme`.
- `poll_worker()`: drain `bg_rx.try_recv()`; apply with guards:
  - `SourceStats` when `gen == sources_gen`; `TargetStats` when `gen == target_gen`.
  - `PreviewDone { gen, result }` when `gen == preview_gen && phase == Scanning`: `Ok(plan)` → `plan = Some(plan)`, `phase = Preview`; `Err(msg)` → `phase = Idle`, `preview_error = Some(format!("Preview failed: {msg}"))`.
  - `MergeProgress(p)` when `phase == Progress`.
  - `MergeDone(r)` when `phase == Progress` → `result = Some(r)`, `phase = Done`.
- `preview_enabled`: `!sources.is_empty() && target.is_some() && matches!(phase, Idle | Preview)`. `run_enabled`: `phase == Preview && plan.is_some()`.
- `zone_at`: rect containment (source first).
- `handle_drop_hover(pos)`: clear to `None` during Progress; else `hover_zone = pos.and_then(|p| zone_at(p))`.
- `handle_drop(pos, paths)`: if `phase == Progress || paths.is_empty()` return; zone = `pos.and_then(zone_at)`; Source → `set_sources(paths)`; Target → `inspect_paths(&paths)`: exactly one and `Folder` → `set_target(info.path)`, otherwise `set_target_error("Target must be a folder.")`; None → ignore.
- `set_target_error(msg)`: store `(msg.to_string(), Instant::now() + Duration::from_secs(4))`.
- `active_target_error()`: `Some(msg)` while `Instant::now() < until`; otherwise `None`.
- `client_to_points((x, y))`: divide by `self.ctx.pixels_per_point()` → `Pos2`.
- `poll_drops()`: drain `drop_rx`: `Hover { pos }` → `handle_drop_hover(Some(client_to_points(pos)))`; `Leave` → `handle_drop_hover(None)`; `Drop { pos, paths }` → `handle_drop_hover(None)` then `handle_drop(Some(client_to_points(pos)), paths)`.
- `toggle_theme()`: flip Dark↔Light.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cargo test`
Expected: all tests pass (31 core + 7 app).

- [ ] **Step 5: Commit**

```bash
git add Cargo.toml Cargo.lock src/lib.rs src/app.rs
git commit -m "feat: add app state machine with async workers and drop routing"
```

---

### Task 6: GUI — theme, layout, panels, main, kittest

**Files:**
- Modify: `Cargo.toml`
- Create: `src/ui/theme.rs`
- Create: `src/ui/mod.rs`, `src/ui/toolbar.rs`, `src/ui/drop_zones.rs`, `src/ui/panels.rs`
- Create: `src/main.rs`
- Create: `tests/ui.rs`
- Modify: `src/lib.rs` (`pub mod ui;`), `src/app.rs` (eframe impl, `new`, dialogs, save)

**Interfaces:**
- Consumes: `MergerApp` (Task 5), `core::Strategy`.
- Produces:
  - `MergerApp::new(cc: &eframe::CreationContext<'_>) -> Self`
  - `impl eframe::App for MergerApp`
  - `MergerApp::browse_folder(&mut self, zone: Zone)`, `MergerApp::browse_files(&mut self)`
  - `ui::draw(app: &mut MergerApp, ui: &mut egui::Ui)`
  - Helpers in `ui/mod.rs` (pub, unit-tested): `format_bytes(u64) -> String`, `shorten_path(&Path) -> String`, `preview_summary(&Plan) -> String`, `preview_estimate(Option<&Stats>, &Plan) -> Option<String>`, `done_meta(&MergeResult) -> String`

- [ ] **Step 1: Write the failing helper tests**

Add `#[cfg(test)] mod tests` at the bottom of `src/ui/mod.rs`:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use exceptional_folder_merger::core::{Action, MergeResult, Plan, Stats};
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
        assert_eq!(
            preview_estimate(None, &p),
            None
        );
    }

    #[test]
    fn done_meta_matches_electron() {
        assert_eq!(done_meta(&MergeResult { moved: 2, errors: vec![] }), "2 files moved");
        assert_eq!(done_meta(&MergeResult { moved: 1, errors: vec!["e".into()] }), "1 file moved · 1 error");
        assert_eq!(done_meta(&MergeResult { moved: 0, errors: vec![] }), "0 files moved");
    }
}
```

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test`
Expected: compile error — `ui` module missing.

- [ ] **Step 3: Implement theme + helpers + layout**

`src/ui/theme.rs`:
- `pub struct Palette` with fields matching CSS tokens: `bg, panel, panel2, zone, border, border_hi, accent, accent_dim, accent_glow, danger, danger_dim, ok, text, text_2, text_3` (all `Color32`).
- `pub fn palette(theme: Theme) -> Palette` with exact hex values from `renderer/style.css`: dark (`#0f1014, #1a1d24, #12141a, #14171e, #2a2d38, #3a3d4d, #00d4ff`, accent_dim `rgba(0,212,255,0.12)` ≙ Budget `Color32::from_rgba_unmultiplied(0,212,255,31)`, accent_glow alpha 64, danger `#ff4d6d`, danger_dim `from_rgba_unmultiplied(255,77,109,31)`, ok `#3ddc84`, text `#e8eaf0`, text_2 `#8a8fa8`, text_3 `#555a6e`); light (`#f2f4f8, #ffffff, #eaecf2, #f8f9fc, #d4d8e4, #b8bdd0, #0099bb`, accent_dim `(0,153,187,26)`, accent_glow `(0,153,187,51)`, danger `#e0223e`, danger_dim `(224,34,62,20)`, ok `#1a9e54`, text `#1a1d26`, text_2 `#5a6070`, text_3 `#9298aa`).
- `pub fn setup(ctx: &egui::Context, theme: Theme)`: register fonts (see below), apply theme.
- `pub fn apply(ctx: &egui::Context, theme: Theme)`: base `Visuals::dark()`/`Visuals::light()` then set `panel_fill`, `window_fill`, `extreme_bg_color`, `widgets.noninteractive/inactive/hovered/active` bg/border/fg to tokens, `selection`, `hyperlink_color = accent`, `override_text_color` unset (use explicit colors in widgets); set `ctx.style_mut` spacing/rounding/text styles (`TextStyle::Body` 13.0 proportional, `Button` 13.0, `Monospace` 12.0, `Small` 10.0; item spacing 8, button padding 8/12). Keep `ctx.set_visuals`.
- Fonts in `setup`: try `%SystemRoot%/Fonts/segoeui.ttf` → family `"Segoe UI"` inserted first in `FontFamily::Proportional`; `consola.ttf` → `"Consolas"` first in `FontFamily::Monospace`; on read failure keep egui defaults (system_fonts feature still provides fallback for missing glyphs). Construct via `FontDefinitions::default()` + `insert` + `ctx.set_fonts`; use `egui::FontData::from_owned(bytes)` (adapt to 0.38: `Arc<FontData>` if required).

`src/ui/mod.rs`:
- Pure helpers:
  - `format_bytes`: 0 → `"0 B"`; `i = (bytes as f64).log(1024.0).floor()` clamped to units `["B","KB","MB","GB","TB"]`; format `"{:.1} {unit}"` for `i > 0`, `"{bytes} B"` for `i == 0` (matches JS `toFixed(i===0?0:1)`).
  - `shorten_path`: replace `\` with `/`, split; `<= 3` parts → join `/`; else `"…/" + last two`.
  - `plural(n, "file")` → `"1 file"` / `"2 files"`.
  - `preview_summary`: `"{n files}{ · {r} renamed if r>0}"`.
  - `preview_estimate`: `stats?` → parts: `"{bytes} moving"`, if renames `"{r} conflict(s) → renamed"`, `"{clean} clean copy/copies"` where clean = actions - renames; join `"  ·  "`; None when stats None.
  - `done_meta`: `"{moved files} moved"` + if errors `" · {k} error(s)"`.
- `pub fn draw(app: &mut MergerApp, ui: &mut egui::Ui)`:
  - Apply palette for `app.theme`; central frame filled with `p.bg`, no margin.
  - Top toolbar (`toolbar::show(app, ui, &p)`), then vertical `ScrollArea` with 24px margins containing: drop row, action bar, optional preview error line, active panel.
  - Layout: drop row = `ui.horizontal` with source zone (available_width - 64 - spacing)/2, arrow column 64 wide (draw an arrow with painter or `→`), target zone same width; height 190–200.
- `src/ui/toolbar.rs`:
  - Frame fill `p.panel`, bottom stroke `p.border`, height 48, padding 0 20.
  - Left: `"EXCEPTIONAL FOLDER MERGER"` 13px semibold, letter-spaced, `p.text_2`.
  - Right (right-to-left): theme toggle button (30×30, bg `p.panel2`, border `p.border`, drawn sun/moon icon via painter; click → `app.toggle_theme()` + `theme::apply(ui.ctx(), app.theme)`; accessible label/tooltip `Toggle light/dark mode`); `ComboBox::from_id_salt("strategy")` with `selectable_value(&mut app.strategy, s, s.label())` for `Strategy::ALL`; label `"Conflict rename"` (`p.text_3`, 12px).
- `src/ui/drop_zones.rs`:
  - `pub fn show(app: &mut MergerApp, ui: &mut egui::Ui, zone: Zone, size: Vec2, p: &Palette)`.
  - Allocate exact rect (`Sense::click`), store in `app.source_rect` / `app.target_rect`; paint rounded (12px) fill `p.zone`, border: solid `p.border_hi` when set, dashed `p.border` when empty (draw dashed lines manually or approximate with 1.5px dashed strokes around a rounded path); accent border + accent glow when `app.hover_zone == Some(zone)`; hover border accent.
  - Content via `scope_builder(UiBuilder::new().max_rect(rect.shrink2(...)))` centered vertically/horizontally:
    - Folder icon (painter-drawn outline, 36px, `p.accent` when set/hover else `p.text_3`).
    - Label `"SOURCE"` / `"TARGET"` (10px bold, letter-spaced, `p.text_3`).
    - Hint text: source `"Drop folder or files here"` with links `folder` · `files`; target `"Drop folder here"` with link `browse`. Links always visible (styling `p.accent`, underline on hover); clicking them triggers `app.browse_folder(...)` / `app.browse_files()` and must not also trigger the zone-body click; body click (outside links) → `app.browse_folder(zone)` for both zones.
    - When set: path text (single path, or `"{n} items"` for n>1) in monospace 11px `p.accent`, wrap at zone width, centered; tooltip listing every source path (newline-joined) or the target path. Chips row: rounded 3px `p.panel2` fill, `p.border` stroke, monospace 10px `p.text_3`: `"{files} file(s)"`, `"{folders} folder(s)"`, `format_bytes(bytes)`; hidden when stats absent.
    - Target inline error: when `zone == Target` and `app.active_target_error()` is `Some(msg)` show `msg` in 11px `p.danger` (below hint/path).
- `src/ui/panels.rs`:
  - Action bar: primary `"Preview merge"` button (fill `p.accent`, text `#020d12` semibold) — label becomes `"Scanning…"` while `Phase::Scanning`; `add_enabled(app.preview_enabled(), ...)`; on click `app.request_preview()`. Danger `"Run merge"` button (`p.danger_dim` fill, `p.danger` text, danger border) — `add_enabled(app.run_enabled(), ...)`; on click `app.start_merge()`. Below: if `preview_error` show it in `p.danger` 12px.
  - `Phase::Preview`: panel frame (fill `p.panel`, border `p.border`, radius 8): header row `"PREVIEW"` + `preview_summary(plan)`; estimate line (`preview_estimate(app.source_stats.as_ref(), plan)`) in mono 11px `p.text_2` on `p.panel2` strip; scrollable table max height 260: header `"SOURCE FILE"`, blank, `"DESTINATION"`; rows: shortened src → shortened dest (full path in hover tooltip), mono 12px; renamed rows: bg tint `Color32::from_rgba_unmultiplied(255,179,71,20)`, dest text `#ffb347` semibold.
  - `Phase::Progress`: header `"MERGING"` + `"{done} / {total}"`; `ProgressBar::new(done/total)` filling accent on `p.border` (max height ~4–6); current path shortened in mono 11px `p.text_3`.
  - `Phase::Done`: header `"DONE"` or `"DONE WITH ERRORS"` + `done_meta(result)`; if errors: scroll box (max height 120) listing each error in mono 11px `p.danger`; `"Merge another"` secondary button (bg `p.panel`, border `p.border`) → `app.reset()`.
- `src/app.rs` additions:
  - `pub fn new(cc: &eframe::CreationContext<'_>) -> Self`: `let ctx = cc.egui_ctx.clone(); let mut app = Self::new_headless(ctx.clone());` load theme from `cc.storage` via `eframe::get_value::<String>(storage, "theme")` (`"light"` → Light, else Dark); `ui::theme::setup(&ctx, app.theme);` (Task 7 will add drop install). Return app.
  - `browse_folder(&mut self, zone)`: return if `phase == Progress`; `if let Some(path) = rfd::FileDialog::new().pick_folder() { match zone { Source => self.set_sources(vec![path]), Target => self.set_target(path) } }`.
  - `browse_files(&mut self)`: return if Progress; `if let Some(paths) = rfd::FileDialog::new().pick_files() { if !paths.is_empty() { self.set_sources(paths) } }`.
  - `impl eframe::App for MergerApp`: `logic` → `poll_worker()`, `poll_drops()`; `ui` → `crate::ui::draw(self, ui)`; `save` → `eframe::set_value(storage, "theme", &if dark {"dark"} else {"light"}.to_string())`.
- `src/main.rs`:
  - `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`
  - `fn main() -> eframe::Result`: `NativeOptions { viewport: egui::ViewportBuilder::default().with_inner_size([760.0, 680.0]).with_min_inner_size([620.0, 560.0]), ..Default::default() }`; `eframe::run_native("Exceptional Folder Merger", options, Box::new(|cc| Ok(Box::new(MergerApp::new(cc)))))`.
- `Cargo.toml` additions:

```toml
[dependencies]
rand = "0.10"
egui = "0.38.1"
eframe = { version = "0.38.1", default-features = false, features = [
  "glow", "default_fonts", "system_fonts", "persistence", "accesskit", "clipboard", "links",
] }
rfd = "0.18"

[dev-dependencies]
tempfile = "3"
egui_kittest = { version = "0.38.1", features = ["eframe"] }
```

- [ ] **Step 4: Run helper tests to verify they pass**

Run: `cargo test --lib`
Expected: helper tests pass (UI modules otherwise only compile-checked).

- [ ] **Step 5: Write kittest UI tests**

Create `tests/ui.rs`:

```rust
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use exceptional_folder_merger::app::{MergerApp, Phase};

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
        assert!(Instant::now() < deadline, "preview timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
    harness.run();
    assert!(harness.query_by_label("note_1.txt").is_some());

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
    assert_eq!(harness.state().theme, exceptional_folder_merger::app::Theme::Dark);
    harness.get_by_label("Toggle light/dark mode").click();
    harness.run();
    assert_eq!(harness.state().theme, exceptional_folder_merger::app::Theme::Light);
}
```

(If `accesskit_node().is_disabled()` or label queries differ in kittest 0.38, adapt the query API, not the behavior under test.)
Also ensure the preview table renders `note_1.txt` as real label text in a `Label` (or accessible text) so the query can find it; add accessible names to custom-drawn buttons (theme toggle, links) via `WidgetInfo::labeled`.

- [ ] **Step 6: Build and run**

Run (each on its own line):

```
cargo test
cargo run
```

Expected: all tests pass; the window opens with dark theme, toolbar, both drop zones, action bar.

- [ ] **Step 7: Commit**

```bash
git add Cargo.toml Cargo.lock src/lib.rs src/app.rs src/main.rs src/ui tests/ui.rs
git commit -m "feat: egui interface with theme, zones, preview, progress and done panels"
```

---

### Task 7: Windows OLE drop target + live verification

**Files:**
- Modify: `Cargo.toml` (add `raw-window-handle = "0.6.2"`; windows-sys target dep)
- Create: `src/drop_target.rs`
- Modify: `src/lib.rs` (`pub mod drop_target;`), `src/app.rs` (install in `new`)

**Interfaces:**
- Consumes: `DropMsg` from `app`; `egui::Context`.
- Produces: `drop_target::install(cc: &eframe::CreationContext<'_>, tx: Sender<DropMsg>, ctx: egui::Context) -> Option<DropHandle>`; on non-Windows returns `None` (type `DropHandle` still exists as empty struct).

- [ ] **Step 1: Add dependencies**

```toml
[target.'cfg(windows)'.dependencies]
windows-sys = { version = "0.61", features = [
  "Win32_Foundation", "Win32_Graphics_Gdi", "Win32_System_Com",
  "Win32_System_Ole", "Win32_UI_Shell", "Win32_UI_WindowsAndMessaging",
] }
```

and `raw-window-handle = "0.6.2"` under `[dependencies]`.

- [ ] **Step 2: Implement `src/drop_target.rs` (cfg(windows))**

Model on winit 0.30.13 `src/platform_impl/windows/drop_handler.rs` (known-good pattern for CF_HDROP + manual COM vtables with windows-sys):
- Manual COM definitions: `IUnknownVtbl`, minimal `IDataObjectVtbl` (only GetData needed), `IDropTargetVtbl` (DragEnter, DragOver, DragLeave, Drop), `IDropTarget`, opaque `IDataObject`.
- `DropTargetData { interface: IDropTarget, refcount: AtomicUsize, hwnd: HWND, tx: Sender<DropMsg>, ctx: egui::Context, hovered_valid: Cell<bool> }`.
- `install`:
  - Get `RawWindowHandle::Win32(h)` from `cc.window_handle()?.as_raw()`; `hwnd = h.hwnd.get() as HWND`.
  - `OleInitialize(ptr::null_mut())` → require success (`>= 0`); return None otherwise.
  - Box `DropTargetData`, take raw pointer, `RegisterDragDrop(hwnd, ptr as *mut IDropTarget)`; if not S_OK, free box and return None.
  - Return `Some(DropHandle { hwnd, data: ptr })`.
- `DropHandle::drop`: `RevokeDragDrop(hwnd)`, then call `Release` on the interface pointer (frees box at refcount 0).
- Callbacks (all `unsafe extern "system"`; send on `tx` and call `ctx.request_repaint()`):
  - `DragEnter`: `valid = iterate_filenames(pDataObj, |_| {})` yields Some (CF_HDROP present). Store `hovered_valid.set(valid)`. If valid send `DropMsg::Hover { pos: client_pos(hwnd, pt) }`. `*pdwEffect = if valid { DROPEFFECT_COPY } else { DROPEFFECT_NONE }`. S_OK.
  - `DragOver`: if valid send Hover with pos; set effect COPY/NONE. S_OK.
  - `DragLeave`: send `DropMsg::Leave`; `hovered_valid.set(false)`. S_OK.
  - `Drop`: `let hdrop = iterate_filenames(pDataObj, |p| paths.push(p))`; `DragFinish(hdrop)` for Some; send `DropMsg::Drop { pos: client_pos(hwnd, pt), paths }`; `hovered_valid.set(false)`; effect COPY if hdrop Some. S_OK.
- `iterate_filenames(pDataObj, cb) -> Option<HDROP>`: identical to winit (FORMATETC CF_HDROP, DVASPECT_CONTENT, TYMED_HGLOBAL, lindex -1; IDataObject GetData; `DragQueryFileW` count + per-index length + buffer; returns Some(hdrop)).
- `client_pos(hwnd, pt: *const POINTL) -> (f32, f32)`: `POINT { x: pt.x, y: pt.y }`, `ScreenToClient(hwnd, &mut point)` (Win32::Graphics::Gdi), return `(x as f32, y as f32)`.
- Non-Windows: `pub struct DropHandle;` and `pub fn install(...) -> Option<DropHandle> { None }`.
- `QueryInterface`/`AddRef`/`Release`: standard refcount (QueryInterface can return E_NOINTERFACE; compute from `IUNKNOWN_*`/`E_NOINTERFACE` constants available in windows-sys `Win32::Foundation`).
- Handle null `pt` defensively (treat as (0,0)).

- [ ] **Step 3: Wire into `MergerApp::new` and fields**

In `src/app.rs`:
- Add `pub(crate) drop_handle: Option<crate::drop_target::DropHandle>` (or `_drop_handle` to keep alive) to `MergerApp`, initialized `None` in `new_headless`.
- In `MergerApp::new`, after `ui::theme::setup`: `app.drop_handle = crate::drop_target::install(cc, app.drop_tx.clone(), ctx.clone());`.
- Ensure `App::logic` calls `poll_drops()` (already does from Task 6).

- [ ] **Step 4: Verify tests and build**

Run (each on its own line):

```
cargo test
cargo build --release
```

Expected: all tests pass, release build succeeds. Because `MergerApp::new` handles installation failure gracefully, kittest tests still pass.

- [ ] **Step 5: Live verification + screenshots**

1. Launch `cargo run --release`.
2. Capture the window (PowerShell `System.Drawing` `CopyFromScreen` against the window rect, or full screen) and inspect the screenshot: toolbar, zones, action bar, dark theme; toggle theme, capture light theme, toggle back.
3. Manually exercise on the running app (use a scratch dir under `%TEMP%`):
   - Drop two loose files on SOURCE → hover highlight follows pointer, label `2 items`, chips `2 files · 0 folders`.
   - Drop a folder on SOURCE → path + nested folder count.
   - Drop a file and two items on TARGET → inline `Target must be a folder.` for ~4 s, target unchanged.
   - Drop a folder on TARGET → target set.
   - Browse `folder` (pick an empty folder) and `files` (multi-select).
   - Preview: table with `note_1.txt`/`note_2.txt`; change strategy; Preview again.
   - Run merge: progress bar → Done; verify target contents and cleaned source folder.
   - Target inside source → inline `Preview failed: Target folder is inside a source folder. Merge cancelled.`
   - Theme toggle; restart app → theme persisted.
   - If a second drive/volume exists: move a file across volumes and confirm success; otherwise note manual cross-device check pending.
   - Cross-check Review Focus items (tabs: cross-drive, read-only target if practical).
4. Record results; fix anything found before committing (re-run tests).

- [ ] **Step 6: Commit**

```bash
git add Cargo.toml Cargo.lock src/lib.rs src/app.rs src/drop_target.rs
git commit -m "feat: route Windows file drops to source/target zones by drop point"
```

---

### Task 8: Remove Electron sources, refresh launcher and README

**Files:**
- Delete: `main.js`, `preload.js`, `package.json`, `package-lock.json`, `renderer/`, `src/merger.js`, `tests/merger.test.js`
- Modify: `run.bat`
- Create: `README.md`

**Interfaces:**
- Consumes: everything from Tasks 1–7.
- Produces: repo is purely the Rust project (Electron remains on `main` / history).

- [ ] **Step 1: Remove the Electron implementation**

```bash
git rm -r main.js preload.js package.json package-lock.json renderer src/merger.js tests/merger.test.js
```

Do not delete untracked `node_modules/` (ignored, left for the user).

- [ ] **Step 2: Update `run.bat`**

```bat
@echo off
title Exceptional Folder Merger
cd /d "%~dp0"

echo Building and starting Exceptional Folder Merger...
cargo run --release
if %errorlevel% neq 0 (
    echo.
    echo Application exited with an error.
    pause
)
```

- [ ] **Step 3: Write `README.md`**

Content: app name and one-paragraph description (merge folders and loose files into a target folder with preview, conflict suffixing, safe cleanup); requirements (Windows 10/11 x64, Rust toolchain); build/run (`run.bat` or `cargo run --release`, binary at `target\release\exceptional-folder-merger.exe`); tests (`cargo test`); brief feature list (multi-item source, strategies, preview, progress, dark/light, native dialogs, drag-and-drop); note the Electron version lives in git history (`main` before the Rust rewrite).

- [ ] **Step 4: Full verification**

Run (each on its own line):

```
cargo test
cargo build --release
git status --short
```

Expected: all tests pass; release build succeeds; working tree shows only intended changes (no leftover JS files).

- [ ] **Step 5: Commit**

```bash
git add -A
git commit -m "chore: retire Electron sources and document the Rust app"
```

---

## Self-Review Notes

- Spec coverage: core engine (Tasks 1–4), app state/workers/drop routing (Task 5), UI/theme/dialogs/persistence/fonts (Task 6), custom OLE drop target + live verification (Task 7), repo migration/run.bat/README (Task 8).
- Review Focus tests: target drop validation (Task 5 `handle_drop_routes_to_source_and_validates_target`, manual Task 7), vanished source (Task 3 `expand_sources_errors_on_a_missing_source` + Task 5 `preview_failure_sets_inline_error_and_returns_to_idle`), error list (Task 4 failure test + manual), inputs locked (Task 5 `inputs_are_ignored_while_progress_is_active`), cross-device (manual Task 7).
- Types/names consistent across tasks: `Strategy`, `Plan { actions, source_dirs }`, `Action { src, dest, renamed }`, `Stats`, `MergeResult { moved, errors }`, `Progress`, `Phase`, `Zone`, `DropMsg`, `path_key`.
- If eframe 0.38 API details differ from assumptions, adjust call sites only; behavior and test assertions stay.

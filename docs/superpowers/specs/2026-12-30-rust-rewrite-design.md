# Rust Rewrite of Exceptional Folder Merger — Design

Date: 2026-12-30
Status: Draft for approval (approach B chosen by user: pure Rust GUI)

## Intent

Rewrite Exceptional Folder Merger from Electron (JavaScript + HTML/CSS, Node
file moves) into a single native Rust desktop application using egui/eframe.
No webview, no HTML/CSS/JS, no Node runtime. Same tool, same job: drop a
source (folders, loose files, or a mix) and a target folder, preview the
planned moves with conflict suffixing, then move files into the target and
clean up emptied source folders.

Why: the user chose the pure-Rust route over Tauri to leave Electron/WebView
behind and ship a small native exe, while keeping the app's behavior and
visual language.

## Goals

- Native Windows desktop app (one `.exe`), built with `cargo build --release`.
- Feature parity with the current Electron version (the file-drop feature
  delivered on `main` at commit `0b5f4ac`) — merge engine, UI flows, copy,
  conflict strategies, safety rules.
- Merge engine in pure Rust with a real test suite (`cargo test`), no mocks,
  real filesystem temp dirs.
- Responsive UI: stats, preview, and merge run off the UI thread.
- Native folder / multi-file dialogs and OS drag-and-drop with per-zone
  routing (SOURCE vs TARGET) on Windows.
- Same dark precision-tool look (palette from `renderer/style.css`) with a
  light theme toggle, persisted.

## Non-goals

- Pixel-identical reproduction of the Electron UI. Same layout, palette,
  typography spirit and copy; egui renders the widgets.
- Cross-platform drag-drop. The app may compile elsewhere, but Windows
  (10/11 x64) is the target platform; the custom drop target is `cfg(windows)`.
- Installer / MSI / code signing / auto-update.
- New merge capabilities (copy mode, multiple targets, cancel-in-flight,
  new conflict strategies).
- i18n; UI copy stays English.

## Anti-goals (failure even if it technically works)

- Data loss: overwriting an existing target file, deleting a non-empty source
  folder, deleting a target that sits inside a source folder.
- UI freeze while scanning large sources, computing a preview, or moving files.
- Requiring WebView2, Electron, Node, or npm at runtime.
- Dropping a file on TARGET silently accepted, or dropped files routed to the
  wrong zone.
- Losing any Electron behavior listed in "Parity".

## Constraints

- Windows 11 x64 host, Rust 1.99 (`x86_64-pc-windows-msvc`), crates.io
  available for building; no network at runtime.
- Repository: same project folder. New branch `feature/rust-rewrite` off
  `main`; the Electron implementation stays in git history (`main` =
  `0b5f4ac`). The branch replaces the Electron sources with the Rust project.
- Dependencies stay minimal: eframe/egui 0.38, rfd 0.18, rand, raw-window-handle
  0.6, windows-sys 0.61 (Windows only), tempfile + egui_kittest as dev-deps.
- Committed `Cargo.lock`; `target/` ignored.
- UI copy in English, matching the current app (one copy fix noted below).

## Approaches

- **A. Tauri v2 (Rust backend + existing HTML/CSS UI).** Keeps WebView2 and
  the JS renderer. Smallest rewrite effort, least visual change. Rejected by
  the user: wants to leave webview/JS behind.
- **B. Pure Rust GUI with egui/eframe (chosen).** All Rust, single exe, no
  webview. UI redrawn to match the existing design. Trade-off: UI not
  pixel-identical; Windows drag-drop position needs a custom OLE drop target
  (see below).
- **C. Slint or iced.** Same category as B; no requirement they satisfy better,
  less direct fit for the custom-painted dark utility look. Rejected.

## Parity specification

### Merge engine (must match current `src/merger.js`)

- **Sources**: list of absolute paths. Loose file → `rel = file name`; dropped
  folder → every file recursively with `rel` relative to that folder; dropped
  folders are tracked as `sourceDirs` for cleanup. Missing source paths cause
  planning to fail with an error.
- **Dedupe**: first source wins; a file reachable twice (overlapping folders,
  dropped file inside dropped folder, repeated path) is processed once.
- **Path identity**: on Windows all path identity comparisons — dedupe,
  claimed destinations, target-inside-source containment, in-place skip — are
  case-insensitive (case-folded key). `a.txt` and `A.txt` are the same file:
  the second is suffixed, never overwritten. Destination names keep the
  source's original casing.
- **Stats**: `files` (loose files + files inside folders), `folders`
  (subdirectories inside dropped folders, not the dropped folders themselves),
  `bytes`; unreadable entries and missing paths are skipped.
- **Plan** (`build_plan(sources, target, strategy)`):
  - Target must exist and be a directory → error `Target folder not found.` or
    `Target is not a folder.`
  - Target equal to or inside any dropped source folder → error
    `Target folder is inside a source folder. Merge cancelled.`
    (Case-insensitive on Windows.)
  - Destination = `target / rel`. Skip an action when destination equals source
    (loose file already sitting in the target root; case-insensitive on
    Windows).
  - A destination is taken if it exists on disk or was already claimed by an
    earlier action. Then rename with the chosen strategy, inserting the suffix
    before the extension:
    - `counter` (default): `stem_1`, `stem_2`, … first free integer.
    - `date`: `stem_YYYY-MM-DD` (UTC date); if taken, fall back to counter.
    - `random`: `stem_xxxx` (4 lowercase hex chars); if taken, fall back to
      counter.
  - Returns actions `{ src, dest, renamed }` in source order and `sourceDirs`.
- **Execute**:
  - Per action: create parent directories, rename the file; if rename fails
    because source and destination are on different devices, copy then delete
    the source; on any error record `"{src}: {message}"` and continue.
  - Emit progress after every action (`current`, `done`, `total`).
  - After all actions, for each `sourceDir`, delete only empty directories
    (post-order). Non-empty directories and any file that failed to move stay
    untouched.
  - Returns `{ moved, errors }`.

### UI behavior and copy

- Window: title `Exceptional Folder Merger`, initial inner size 760×680, min
  620×560, native decorations.
- Toolbar: app title left; right: `Conflict rename` label + dropdown
  (`Incrementing counter`, `Date suffix (YYYY-MM-DD)`, `Random 4-char suffix`)
  + theme toggle (dark default, light available; choice persisted).
- SOURCE zone: label `SOURCE`, hint `Drop folder or files here`, browse links
  `folder` · `files`; the links stay visible after a selection too. Clicking
  the zone body (outside the links) always opens the folder picker and
  replaces the current sources; dropping replaces them as well. When set:
  path text (or `N items` for several items, with a tooltip listing all
  paths), chips `N files`, `N folders`, size.
- TARGET zone: label `TARGET`, hint `Drop folder here`, browse link `browse`
  (also stays visible after selection); clicking the zone body always opens
  the folder picker and replaces the target. When set: path text + chips.
  Invalid drop (a file, or several items) shows inline error
  `Target must be a folder.` for ~4 seconds and leaves the target unchanged.
  (This unifies the Electron copy, which showed `Drop a single folder.` for
  multiple items; the review-focus wording wins.)
- Action bar: `Preview merge` (enabled when source list non-empty and target
  set) and `Run merge` (enabled only after a successful preview). While a
  preview is computing the button reads `Scanning…` and is disabled.
- Preview panel: summary `N files` plus ` · M renamed` when any; estimate row
  `X moving · Y conflicts → renamed · Z clean copies` (bytes formatted
  B/KB/MB/GB/TB); scrollable table with columns `Source file`, arrow,
  `Destination`; renamed rows highlighted amber. Paths shortened like today
  (last two segments with `…/` prefix when deep); full path in tooltip.
- Progress panel: header `Merging`, `done / total`, progress bar, current path.
- Done panel: title `Done` or `Done with errors`, meta
  `N files moved · K errors`, error list when present, `Merge another` button
  that resets everything.
- Preview failures show an inline error line `Preview failed: {message}` near
  the action bar (instead of `alert()`). Run-time plan failure shows the Done
  panel with the error message, matching the Electron `showDone` behavior.
- While a merge is running, source/target changes and drops are ignored and
  merge controls are disabled.
- Closing the window while a merge runs exits immediately, as in Electron
  (no cancel, no close interception). If a cross-device copy is interrupted
  by the exit, a partial destination may remain while the source stays
  intact; a retry sees the destination as taken and suffixes the file. This
  pre-existing behavior is not changed.
- Strategy is chosen at Preview; Run re-plans with the current sources, target
  and strategy before moving (same as today).
- Theme palette: current CSS tokens (`--bg #0f1014`, `--bg-panel #1a1d24`,
  `--accent #00d4ff`, `--danger #ff4d6d`, text greys, etc.) and their light
  counterparts.

### Inputs

- Folder picker (`rfd::FileDialog::pick_folder`) for SOURCE and TARGET; must
  allow choosing empty folders (the current Electron app uses the native
  dialog too).
- Files picker (`rfd::FileDialog::pick_files`) for SOURCE; multi-select.
- OS drag-and-drop:
  - Dragging files/folders from Explorer over a zone highlights that zone.
  - Drop on SOURCE sets sources to all dropped paths (deduped).
  - Drop on TARGET: exactly one path and it must be a folder → sets target;
    otherwise inline error mentioned above.
  - Drop outside both zones is ignored.

## Architecture

### Module map (root package + lib)

```
Cargo.toml            package `exceptional-folder-merger` (bin + lib), edition 2024
src/lib.rs            `pub mod core;`
src/core/mod.rs       public types + re-exports
src/core/paths.rs     path normalization/containment (case-insensitive on Windows), inspect_paths
src/core/sources.rs   expand_sources, scan_stats
src/core/plan.rs      Strategy, build_plan, conflict resolver, UTC date helper
src/core/execute.rs   execute, remove_empty_tree
src/main.rs           eframe entry, viewport config, fonts, drop-target bootstrap
src/app.rs            MergerApp state, worker channels, actions, eframe::App impl
src/ui/mod.rs         root layout, scrolling, panels
src/ui/theme.rs       dark/light palette tokens + egui style setup
src/ui/toolbar.rs     title, strategy dropdown, theme toggle
src/ui/drop_zones.rs  SOURCE/TARGET zones, chips, browse links, hover/error states
src/ui/panels.rs      action bar, preview table, progress, done panels
src/drop_target.rs    Windows OLE IDropTarget (cfg(windows)); no-op stub elsewhere
tests/core.rs         integration tests against the pure core
```

The core has no egui/windows dependencies: `std` + `rand` only. UI and
platform code depend on the core, never the reverse.

### Core API sketch

```rust
pub enum Strategy { Counter, Date, Random }
pub enum PathKind { Folder, File, Missing }
pub struct PathInfo { pub path: PathBuf, pub kind: PathKind }
pub struct ExpandedFile { pub src: PathBuf, pub rel: PathBuf }
pub struct ExpandedSources { pub files: Vec<ExpandedFile>, pub dirs: Vec<PathBuf> }
pub struct Stats { pub files: u64, pub folders: u64, pub bytes: u64 }
pub struct Action { pub src: PathBuf, pub dest: PathBuf, pub renamed: bool }
pub struct Plan { pub actions: Vec<Action>, pub source_dirs: Vec<PathBuf> }
pub struct Progress { pub current: PathBuf, pub done: usize, pub total: usize }
pub struct MergeResult { pub moved: usize, pub errors: Vec<String> }

pub fn inspect_paths(paths: &[PathBuf]) -> Vec<PathInfo>
pub fn expand_sources(sources: &[PathBuf]) -> io::Result<ExpandedSources>
pub fn scan_stats(sources: &[PathBuf]) -> Stats
pub fn build_plan(sources: &[PathBuf], target: &Path, strategy: Strategy) -> Result<Plan, PlanError>
pub fn execute(plan: &Plan, on_progress: impl FnMut(Progress)) -> MergeResult
```

`PlanError` carries the exact messages above (plus an IO variant for a
missing/unreadable source). `Strategy::parse`/labels live alongside UI copy.

### Threading and state

- `MergerApp` holds: `sources: Vec<PathBuf>`, `target: Option<PathBuf>`,
  `strategy`, source/target stats + generation counters, `plan`, phase
  (`Idle | Scanning | Preview | Progress | Done`), preview error, progress,
  merge result, transient target error deadline, drag-hover zone, last-frame
  zone rectangles, theme, channel receiver/sender, drop-target handle.
- Background work uses `std::thread` + `mpsc`; every sender clones the egui
  `Context` and calls `request_repaint()` after sending.
  - Stats recompute on source/target change; a generation counter drops stale
    results.
  - Preview runs `build_plan` in a worker; result becomes the plan or sets the
    inline preview error.
  - Run spawns one worker that calls `build_plan` then `execute`, forwarding
    `Progress` messages and a final `MergeResult`.
- `eframe::App::logic` drains messages; `App::ui` draws from state. Reset
  ignores late messages (phase/generation guards).

### Windows drag-and-drop

- Verified in winit 0.30.13 (`src/platform_impl/windows/drop_handler.rs`):
  `DragEnter/DragOver/Drop` receive the cursor `POINTL` but winit discards it,
  so egui's `dropped_files` cannot say which zone was targeted.
- Therefore the app leaves winit's `drag_and_drop` off and registers its own
  OLE `IDropTarget` on the eframe window:
  - At creation: get the HWND from `CreationContext` via `raw-window-handle`,
    call `OleInitialize`, build an `IDropTarget` COM object (manual vtable with
    `windows-sys`, modeled on winit's implementation), `RegisterDragDrop`.
    Keep it alive in `MergerApp`; revoke on exit.
  - Only accept `CF_HDROP`. `DragEnter`/`DragOver` convert the screen `POINTL`
    to client coordinates (`ScreenToClient`) and send
    `DropMsg::Hover { pos }`; `DragLeave` sends `Leave`; `Drop` enumerates the
    paths (`DragQueryFileW`), `DragFinish`, sends
    `DropMsg::Drop { pos, paths }`. Always request a repaint.
  - `MergerApp` converts client pixels to egui points (÷ `pixels_per_point`),
    hit-tests against the zone rectangles recorded during the last frame, and
    routes: source → set sources; target → validate; none → ignore. Hover
    drives the same highlight the Electron `drag-over` class gave.
- Fallback if OLE registration proves unreliable: subclass the window procedure
  and handle `WM_DROPFILES` (`DragAcceptFiles`, `DragQueryPoint`,
  `DragQueryFileW`). This still gives the exact drop point and paths but no
  hover highlight. Using the fallback is recorded as a decision.
- Routing/validation logic (`on_drop_at(point, paths)`) is plain app logic,
  testable without COM. A stub no-op drop target is used on non-Windows.

### Dialogs and persistence

- `rfd` native dialogs run on the UI thread (modal, as in Electron); they can
  be cancelled (returns `None` → no state change).
- Theme persists through eframe's `persistence` feature (`Storage`
  save/load); window size persists via eframe. Nothing else persisted.

### Fonts and theme

- Enable eframe `default_fonts` + `system_fonts` (system fallback for arbitrary
  path glyphs). Additionally try to load `segoeui.ttf` and `consola.ttf` from
  `%SystemRoot%\Fonts` as primary proportional/monospace families; fall back
  to egui defaults if absent.
- Theme module maps CSS tokens to a custom palette and egui visuals (dark and
  light), plus custom painting for dashed/solid zone borders, chips, amber
  renamed rows, accent primary button.

### Implementation choices

- `eframe 0.38.1` (which brings egui 0.38; note the 0.38 `App::ui` API), rfd
  0.18, `rand` for the 4-hex suffix, `raw-window-handle 0.6`,
  `windows-sys 0.61` (Win32 COM/OLE/Shell/Gdi features) for the drop target.
- Prefer eframe's `glow` renderer with default features disabled
  (`glow`, `default_fonts`, `system_fonts`, `persistence`, `accesskit`,
  `clipboard`, `links`) for a smaller/faster build; fall back to default
  features (wgpu) if glow misbehaves.
- Release builds hide the console (`windows_subsystem = "windows"`).
- Optional polish, not required: simple generated window icon.

## Repository migration

- Branch `feature/rust-rewrite` off `main`.
- Delete Electron sources: `main.js`, `preload.js`, `package.json`,
  `package-lock.json`, `renderer/`, `src/merger.js`, `tests/merger.test.js`.
  Git history keeps them (`main` at `0b5f4ac`). Untracked `node_modules/` is
  left alone (not deleted; user can remove it).
- Add `Cargo.toml`, `Cargo.lock`, `src/`, `tests/`, `README.md` (build/run/test).
- Rewrite `run.bat` to `cargo run --release` (pause on error, keep title).
- `.gitignore`: keep `node_modules/`, add `/target/`.
- Existing `docs/superpowers/` specs and plans remain.

## Testing and verification

- `cargo test` — core integration tests in `tests/core.rs` using `tempfile`:
  - Port of the 15 existing JS test cases (inspectPaths, expandSources,
    buildPlan loose/folder/suffix/target validation/target-inside-source/
    in-place skip, execute cleanup/failed move/loose parent, scanStats).
  - New: date suffix format and collision fallback; random suffix format and
    collision fallback; mixed folder + loose selection end-to-end; loose file
    listed before its folder (first-source-wins); Windows case-insensitive
    containment, in-place skip, dedupe and claimed-destination collision
    (`a.txt` + `A.txt` → suffixed, never overwritten); empty source folder
    cleanup; missing source stats tolerance; counter collisions across claimed
    destinations.
- `cargo build --release`, then run the exe and visually check dark + light
  layouts (screenshot review).
- Manual smoke checklist: drop two loose files on SOURCE; folder browse (empty
  folder selectable); files browse multi-select; drop file/multiple items on
  TARGET shows inline error; preview shows structure and `_1`/`_2` renames;
  run merge moves files, leaves pre-existing target file untouched, removes
  emptied source folder, keeps loose-file parent folders; target inside source
  preview error; errors panel path; reset; theme toggle persists across
  restart; window min size.
- Optional stretch: egui_kittest (`Harness::new_eframe`) tests for button
  gating and preview/table rendering; include only if cheap and stable.

## Risks

- **Custom OLE drop target** is the most novel integration; mitigated by
  following winit's proven implementation, keeping COM code isolated in
  `drop_target.rs`, and the `WM_DROPFILES` fallback.
- **eframe 0.38 API** is recent (`App::ui`, `logic`); check current docs while
  implementing; keep widgets hand-drawn over a small egui feature surface.
- **Visual fidelity**: egui styling will not be pixel-identical (accepted).
- **Drag-drop cannot be fully automated**: verified manually on Windows; pure
  routing logic is unit-tested.
- **rfd dialogs block the UI thread** while open (native modal; acceptable).

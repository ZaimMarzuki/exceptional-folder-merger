<p align="center">
  <img src="docs/images/icon.png" width="120" height="120" alt="Exceptional Folder Merger icon: a cyan folder with an arrow on a dark rounded tile">
</p>

<h1 align="center">Exceptional Folder Merger</h1>

<p align="center">
  <b>Merge folders and loose files into one target folder — preview every move, rename conflicts, clean up after yourself.</b><br>
  A tiny native Windows desktop app written entirely in Rust. No Electron, no web view, no installer.
</p>

<p align="center">
  <img alt="100% Rust" src="https://img.shields.io/badge/100%25-Rust-b7410e?style=flat-square&logo=rust">
  <img alt="Windows 10/11 x64" src="https://img.shields.io/badge/Windows%2010%2F11-x64-2f7bf5?style=flat-square">
  <img alt="License: MIT OR Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-3a3a3a?style=flat-square">
  <img alt="Built with egui 0.38" src="https://img.shields.io/badge/UI-egui%200.38-00d4ff?style=flat-square">
</p>

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#under-the-hood">Under the hood</a> ·
  <a href="#get-started">Get started</a> ·
  <a href="#license">License</a>
</p>

<br>

<p align="center">
  <img src="docs/images/screenshot-dark.png" alt="Exceptional Folder Merger in the dark theme: SOURCE holds 3 items (4 files, 173 B), TARGET is demo/Archive, and the Preview panel lists 4 planned moves with notes_1.txt highlighted as renamed" width="100%">
  <br>
  <sub>A mixed selection — a folder plus two loose files — previewed against a target that already holds <code>notes.txt</code>.<br>
  The conflict is planned as <code>notes_1.txt</code> before anything touches the disk.</sub>
</p>

<br>

<table>
  <tr>
    <td width="25%" valign="top">
      <h3>📁 Folders and loose files, together</h3>
      Drop any mix on SOURCE: whole folders, individual files, or both at once. Folders merge recursively with their relative structure; loose files land straight in the target root.
    </td>
    <td width="25%" valign="top">
      <h3>🔀 Never overwrite</h3>
      A name that already exists — or is claimed by an earlier file in the same merge — gets a suffix: <code>_1</code>, <code>_2</code>, a UTC date, or a random 4-hex tag. Nothing is ever clobbered.
    </td>
    <td width="25%" valign="top">
      <h3>🧹 Cleanup you can trust</h3>
      Emptied source folders are removed after the move; folders that still hold anything stay. A target sitting inside a source folder is refused before any file moves.
    </td>
    <td width="25%" valign="top">
      <h3>⚡ Native and fast</h3>
      A single small <code>.exe</code> built with Rust + egui. Stats, preview and the merge itself run off the UI thread, and the preview table stays smooth with thousands of files.
    </td>
  </tr>
</table>

<br>

## Features

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/images/screenshot-light.png" alt="Exceptional Folder Merger in the light theme showing the same preview with one renamed row" width="100%">
      <br>
      <sub>The same preview in the light theme — the choice persists across restarts.</sub>
      <h3>See it before it happens</h3>
      Every action is listed as <code>source → destination</code> with the bytes moving, how many conflicts will be renamed, and how many copies are clean. Renamed rows are highlighted; long paths shorten, and a tooltip keeps the full path.
      <br><br>
      <b>Three conflict strategies</b>, picked from the toolbar: incrementing counter (<code>note_1.txt</code>, <code>note_2.txt</code>), date suffix (<code>note_YYYY-MM-DD.txt</code>, UTC), or random 4-char suffix (<code>note_1a2b.txt</code>). If a date or random candidate is already taken, it falls back to the counter.
      <br><br>
      The estimate line sums it up at a glance: <i>173 B moving · 1 conflict → renamed · 3 clean copies</i>.
    </td>
    <td width="50%" valign="top">
      <h3>Drop it, and know where it lands</h3>
      The window registers its own Windows OLE <code>IDropTarget</code>, so an Explorer drag is routed by its real drop point: hovering SOURCE or TARGET lights the zone up, dropping on SOURCE fills the source list, and dropping a file (or several items) on TARGET is refused inline with <i>Target must be a folder.</i>
      <br><br>
      Prefer picking? The native folder dialog handles empty folders too, and the files dialog multi-selects loose files. Browse links stay visible after a selection, so a mis-picked source is one click away.
      <br><br>
      <h3>Safe by construction</h3>
      <ul>
        <li>Existing target files are never overwritten — conflicts always get a suffix.</li>
        <li>Source folders are deleted only when empty after the merge; files that failed to move are never deleted.</li>
        <li>A target equal to or inside a source folder is refused before any move (<i>Merge cancelled.</i>).</li>
        <li>A loose file already sitting in the target root is skipped, not duplicated.</li>
        <li>Overlapping selections (a file also inside a dropped folder) are processed once.</li>
        <li>Path identity is case-insensitive on Windows: <code>a.txt</code> and <code>A.txt</code> collide and get a suffix instead of one overwriting the other.</li>
        <li>Moves are renames on the same drive and copy-then-delete across drives.</li>
        <li>While a merge runs, drops and browse actions are ignored.</li>
      </ul>
    </td>
  </tr>
</table>

<br>

## How it works

1. **Drop a source** — one or more folders, loose files, or a mix. Folder contents keep their relative paths; loose files map to the target root.
2. **Drop a target folder** — it becomes the destination root.
3. **Preview** — the plan is built in the background: conflicts resolved, the renaming strategy applied, impossible targets refused.
4. **Run merge** — files move with a live progress bar, byte-for-byte safe; per-file errors are collected and listed when the run ends.
5. **Merge another** — resets and starts over; new drops replace the current selection at any time.

Every action also reports progress (`done / total` plus the current path), and the Done panel summarizes `N files moved · K errors`.

<br>

## Under the hood

- **Pure-Rust core** (`src/core/`) — path identity, source expansion, stats, planning, conflict resolution and execution with only `std` + `rand`, no GUI coupling. 26 integration tests run against real temporary directories.
- **State machine and workers** (`src/app.rs`) — generation counters drop stale stats and preview results; stats, preview and merge run on worker threads and wake the UI with `request_repaint`.
- **Custom Windows drop target** (`src/drop_target.rs`) — a manual COM `IDropTarget` vtable over `windows-sys`; callbacks take `POINTL` by value and convert through `ScreenToClient`. egui's built-in drop handling is disabled so there is no double registration.
- **egui UI** (`src/ui/`) — hand-drawn drop zones, dashed borders, chips and table on egui/eframe 0.38 (glow renderer). Dark and light palettes carry the original CSS tokens. Preview rows use `ScrollArea::show_rows`, so only visible rows are laid out.
- **Tests** — 46 tests: 17 unit, 26 core integration, and 3 headless egui_kittest UI flows (`cargo test`).
- **History** — the first version of this tool was an Electron app; it was rewritten from scratch in pure Rust.

<br>

## Get started

Requirements: Windows 10/11 x64 and a stable Rust toolchain (edition 2024).

```sh
git clone https://github.com/ZaimMarzuki/exceptional-folder-merger
cd exceptional-folder-merger
cargo run --release
```

Or double-click `run.bat`, which builds and starts the app. The release binary lands at `target\release\exceptional-folder-merger.exe`.

```sh
cargo test
```

runs the unit tests, the core integration tests, and the headless UI tests.

<br>

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

<sub>Exceptional Folder Merger is an independent, open-source project. Electron is a trademark of the OpenJS Foundation; egui and eframe are open-source projects by their respective authors.</sub>

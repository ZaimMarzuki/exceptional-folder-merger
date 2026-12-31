# File-drop Source — Design

Date: 2026-12-04
Status: Approved (short design, chat + user "gas")

## Intent

Today Exceptional Folder Merger only merges one source folder into a target
folder. The source column must also accept loose files (one or many, dropped
or browsed), putting them into the target folder with the same conflict-suffix
behavior as folder merges.

## Goals

- SOURCE accepts multiple dropped items at once: loose files, folders, or a mix.
- Loose files land directly in the TARGET root.
- Folders still merge recursively, preserving their relative structure.
- Name conflicts use the existing strategies (`counter`, `date`, `random`),
  including two loose files with the same name.
- Overlapping items (a file inside a dropped folder) are processed once.
- SOURCE stats show combined file count and size.
- Preview stays per-file, renamed rows highlighted as today.

## Non-goals

- Copy mode. Sources are moved, consistent with current behavior.
- Multiple targets.
- Changing conflict strategies or adding new ones.

## Decisions

- Source state becomes a list of absolute paths (`sources: string[]`), not a
  single folder path. Renderer, preload, IPC handlers, and `merger.js` all
  switch to this shape.
- Main-process `merger` classifies each source path with `fs.stat`
  (file vs directory) and expands folders recursively.
- Browse gets two options: folder (`webkitdirectory` input) and files
  (regular `multiple` input). Drag-drop handles all items in the drop.
- TARGET stays folder-only; dropping a file on it is rejected with a brief
  inline message.
- Loose files are moved (removed from their original location). Explicitly
  dropped source folders are deleted only if empty after the merge, so files
  that failed to move are never destroyed. (Current code deletes the source
  folder unconditionally.)
- Safety: refuse the merge when the target folder sits inside any source
  folder (current code would delete the target along with the source).

## Approached rejected

- Copy into a temp folder then reuse the folder merge: copies twice, risky.
- Separate "merge files" mode: duplicate UI for identical logic.

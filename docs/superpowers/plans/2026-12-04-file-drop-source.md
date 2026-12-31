# File-drop Source Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the SOURCE column accept loose files (one or many, alongside or instead of folders) and move them into TARGET, reusing the existing conflict-suffix strategies.

**Architecture:** The source becomes a list of absolute paths (`sources: string[]`). `src/merger.js` classifies each path, expands folders recursively (preserving relative structure), maps loose files to the target root, and dedupes overlapping selections. The Electron main process and preload forward `sources`; the renderer collects all dropped items, offers folder and file browse, validates TARGET as a folder, and shows combined stats.

**Tech Stack:** Electron 43, CommonJS, Node built-in test runner (`node --test`), no new dependencies.

**Spec:** `docs/superpowers/specs/2026-12-04-file-drop-source-design.md`

## Global Constraints

- Electron `^43.4.1` already installed; CommonJS (`require`), no new runtime dev dependencies.
- Unit tests use Node's built-in runner: `npm test` → `node --test tests/`.
- Windows is the primary platform; use `node:path` APIs, never hard-coded `/` or `\`.
- Source semantics is MOVE. Never overwrite an existing destination file; append a suffix.
- Source folders are deleted only when empty after the merge.
- UI copy stays English, matching the existing renderer.

## Review Focus

- Dropping a file (or several items) onto TARGET must be rejected with an inline "Target must be a folder." message and must not change the target. (Manual check, Task 7.)
- A loose file dropped from inside the target root must be skipped, not duplicated as `name_1`. (Test, Task 3.)
- A target folder located inside a source folder must refuse the merge before any move, otherwise the target is deleted with the source. (Test, Task 3.)
- If one file fails to move, the source folder must survive with the failed file intact; only emptied directories are removed. (Test, Task 4.)
- Two loose files with the same name from different folders must keep one clean name and suffix the other (`note.txt`, `note_1.txt`), never overwrite. (Test, Task 3.)

---

### Task 1: Test harness, git baseline, and `inspectPaths`

**Files:**
- Create: `.gitignore`
- Create: `tests/merger.test.js`
- Modify: `package.json` (scripts)
- Modify: `src/merger.js`

**Interfaces:**
- Produces: `merger.inspectPaths(paths: string[]): Promise<Array<{ path: string, kind: 'folder' | 'file' | 'missing' }>>`

- [ ] **Step 1: Initialize git and ignore dependencies**

Run:

```bash
git init
```

Write `.gitignore`:

```
node_modules/
```

Commit the untouched baseline:

```bash
git add -A
git commit -m "chore: initial import"
```

- [ ] **Step 2: Add the test script**

Modify `package.json` scripts to:

```json
"scripts": {
  "start": "electron .",
  "test": "node --test tests/"
}
```

- [ ] **Step 3: Write the failing test**

Create `tests/merger.test.js` with the shared helpers and the first test:

```js
'use strict'

const { test } = require('node:test')
const assert = require('node:assert/strict')
const fs = require('fs/promises')
const os = require('os')
const path = require('path')
const merger = require('../src/merger')

async function tempDir(t) {
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'efm-test-'))
  t.after(() => fs.rm(dir, { recursive: true, force: true }))
  return dir
}

async function writeFile(filePath, content = 'x') {
  await fs.mkdir(path.dirname(filePath), { recursive: true })
  await fs.writeFile(filePath, content)
}

async function exists(p) {
  try { await fs.access(p); return true } catch { return false }
}

test('inspectPaths classifies folders, files and missing paths', async (t) => {
  const root = await tempDir(t)
  const folder = path.join(root, 'folder')
  const file = path.join(root, 'file.txt')
  await fs.mkdir(folder)
  await writeFile(file)

  const result = await merger.inspectPaths([folder, file, path.join(root, 'missing.txt')])

  assert.deepEqual(result, [
    { path: folder, kind: 'folder' },
    { path: file, kind: 'file' },
    { path: path.join(root, 'missing.txt'), kind: 'missing' },
  ])
})
```

- [ ] **Step 4: Run the test to verify it fails**

Run: `npm test`
Expected: FAIL — `merger.inspectPaths is not a function`.

- [ ] **Step 5: Implement `inspectPaths` in `src/merger.js`**

Add before the exports:

```js
async function inspectPaths(paths) {
  const results = []
  for (const p of paths) {
    try {
      const stat = await fs.stat(p)
      results.push({ path: p, kind: stat.isDirectory() ? 'folder' : 'file' })
    } catch {
      results.push({ path: p, kind: 'missing' })
    }
  }
  return results
}
```

Update the export line:

```js
module.exports = { buildPlan, execute, scanStats, inspectPaths }
```

(`expandSources` is added to this list in Task 2.)

- [ ] **Step 6: Run the test to verify it passes**

Run: `npm test`
Expected: PASS (1 test).

- [ ] **Step 7: Commit**

```bash
git add .gitignore package.json tests/merger.test.js src/merger.js
git commit -m "test: add node:test harness and inspectPaths"
```

---

### Task 2: Source expansion (files, folders, overlap dedupe)

**Files:**
- Modify: `src/merger.js`
- Test: `tests/merger.test.js`

**Interfaces:**
- Consumes: nothing from earlier tasks.
- Produces: `merger.expandSources(sources: string[]): Promise<{ files: Array<{ src: string, rel: string }>, dirs: string[] }>`
  - `files[].src` is an absolute path; `files[].rel` is the destination path relative to the target root.
  - `dirs` are the absolute top-level dropped folders.
  - Overlapping selections are resolved first-source-wins; a file appears once.

- [ ] **Step 1: Write the failing tests**

Append to `tests/merger.test.js`:

```js
test('expandSources maps a loose file to its basename', async (t) => {
  const root = await tempDir(t)
  const file = path.join(root, 'notes.txt')
  await writeFile(file)

  const result = await merger.expandSources([file])

  assert.deepEqual(result, { files: [{ src: file, rel: 'notes.txt' }], dirs: [] })
})

test('expandSources keeps relative structure inside a dropped folder', async (t) => {
  const root = await tempDir(t)
  const src = path.join(root, 'src')
  await writeFile(path.join(src, 'a.txt'))
  await writeFile(path.join(src, 'sub', 'b.txt'))

  const result = await merger.expandSources([src])
  const files = result.files
    .map((f) => ({ src: f.src, rel: f.rel }))
    .sort((a, b) => a.rel.localeCompare(b.rel))

  assert.deepEqual(result.dirs, [src])
  assert.deepEqual(files, [
    { src: path.join(src, 'a.txt'), rel: 'a.txt' },
    { src: path.join(src, 'sub', 'b.txt'), rel: path.join('sub', 'b.txt') },
  ])
})

test('expandSources counts an overlapping file once', async (t) => {
  const root = await tempDir(t)
  const src = path.join(root, 'src')
  const inner = path.join(src, 'sub', 'b.txt')
  await writeFile(inner)

  const result = await merger.expandSources([src, inner])

  assert.deepEqual(result.dirs, [src])
  assert.equal(result.files.length, 1)
  assert.equal(result.files[0].src, inner)
})

test('expandSources dedups repeated source paths', async (t) => {
  const root = await tempDir(t)
  const file = path.join(root, 'notes.txt')
  await writeFile(file)

  const result = await merger.expandSources([file, file])

  assert.equal(result.files.length, 1)
})
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npm test`
Expected: FAIL — `merger.expandSources is not a function`.

- [ ] **Step 3: Implement `expandSources` in `src/merger.js`**

Add before the exports (uses `path.resolve`, `fs.stat`, `fs.readdir` with `withFileTypes`):

```js
async function expandSources(sources) {
  const seenFiles = new Set()
  const seenDirs = new Set()
  const files = []
  const dirs = []

  async function collectDir(dir, root) {
    const items = await fs.readdir(dir, { withFileTypes: true })
    for (const item of items) {
      const full = path.join(dir, item.name)
      if (item.isDirectory()) {
        await collectDir(full, root)
      } else if (!seenFiles.has(full)) {
        seenFiles.add(full)
        files.push({ src: full, rel: path.relative(root, full) })
      }
    }
  }

  for (const source of sources) {
    const abs = path.resolve(source)
    const stat = await fs.stat(abs)
    if (stat.isDirectory()) {
      if (!seenDirs.has(abs)) {
        seenDirs.add(abs)
        dirs.push(abs)
        await collectDir(abs, abs)
      }
    } else if (!seenFiles.has(abs)) {
      seenFiles.add(abs)
      files.push({ src: abs, rel: path.basename(abs) })
    }
  }

  return { files, dirs }
}
```

Add `expandSources` to the export line:

```js
module.exports = { buildPlan, execute, scanStats, expandSources, inspectPaths }
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `npm test`
Expected: PASS (5 tests).

- [ ] **Step 5: Commit**

```bash
git add src/merger.js tests/merger.test.js
git commit -m "feat: expand folder and loose-file sources with overlap dedupe"
```

---

### Task 3: `buildPlan` over multiple sources

**Files:**
- Modify: `src/merger.js`
- Test: `tests/merger.test.js`

**Interfaces:**
- Consumes: `expandSources(sources)` from Task 2.
- Produces: `merger.buildPlan(sources: string[], target: string, strategy = 'counter'): Promise<{ actions: Array<{ src: string, dest: string, renamed: boolean }>, sourceDirs: string[] }>`
  - Throws `Error('Target folder not found.')`, `Error('Target is not a folder.')`, or `Error('Target folder is inside a source folder. Merge cancelled.')`.
  - A loose file already at its destination is omitted from `actions`.

- [ ] **Step 1: Write the failing tests**

Append to `tests/merger.test.js`:

```js
test('buildPlan puts loose files in the target root', async (t) => {
  const root = await tempDir(t)
  const target = path.join(root, 'target')
  await fs.mkdir(target)
  const a = path.join(root, 'a.txt')
  const b = path.join(root, 'b.txt')
  await writeFile(a)
  await writeFile(b)

  const plan = await merger.buildPlan([a, b], target, 'counter')

  assert.deepEqual(plan.actions, [
    { src: a, dest: path.join(target, 'a.txt'), renamed: false },
    { src: b, dest: path.join(target, 'b.txt'), renamed: false },
  ])
  assert.deepEqual(plan.sourceDirs, [])
})

test('buildPlan preserves folder structure when merging a folder', async (t) => {
  const root = await tempDir(t)
  const src = path.join(root, 'src')
  const target = path.join(root, 'target')
  await fs.mkdir(target)
  await writeFile(path.join(src, 'a.txt'))
  await writeFile(path.join(src, 'sub', 'b.txt'))

  const plan = await merger.buildPlan([src], target, 'counter')
  const dests = plan.actions.map((a) => a.dest).sort()

  assert.deepEqual(dests, [
    path.join(target, 'a.txt'),
    path.join(target, 'sub', 'b.txt'),
  ].sort())
  assert.ok(plan.actions.every((a) => a.renamed === false))
  assert.deepEqual(plan.sourceDirs, [src])
})

test('buildPlan suffixes loose files whose names collide', async (t) => {
  const root = await tempDir(t)
  const target = path.join(root, 'target')
  await fs.mkdir(target)
  await writeFile(path.join(target, 'note.txt'), 'existing')
  const one = path.join(root, 'one', 'note.txt')
  const two = path.join(root, 'two', 'note.txt')
  await writeFile(one, 'one')
  await writeFile(two, 'two')

  const plan = await merger.buildPlan([one, two], target, 'counter')
  const bySrc = Object.fromEntries(plan.actions.map((a) => [a.src, a]))

  assert.equal(bySrc[one].dest, path.join(target, 'note_1.txt'))
  assert.equal(bySrc[one].renamed, true)
  assert.equal(bySrc[two].dest, path.join(target, 'note_2.txt'))
  assert.equal(bySrc[two].renamed, true)
})

test('buildPlan requires an existing target folder', async (t) => {
  const root = await tempDir(t)
  const file = path.join(root, 'a.txt')
  await writeFile(file)

  await assert.rejects(
    () => merger.buildPlan([file], path.join(root, 'missing'), 'counter'),
    /Target folder not found/
  )
  await assert.rejects(
    () => merger.buildPlan([file], file, 'counter'),
    /Target is not a folder/
  )
})

test('buildPlan refuses when the target is inside a source folder', async (t) => {
  const root = await tempDir(t)
  const src = path.join(root, 'src')
  const target = path.join(src, 'merged')
  await fs.mkdir(target, { recursive: true })
  await writeFile(path.join(src, 'a.txt'))

  await assert.rejects(
    () => merger.buildPlan([src], target, 'counter'),
    /Target folder is inside a source folder/
  )
  await assert.rejects(
    () => merger.buildPlan([src], src, 'counter'),
    /Target folder is inside a source folder/
  )
})

test('buildPlan skips a loose file that already sits in the target root', async (t) => {
  const root = await tempDir(t)
  const target = path.join(root, 'target')
  await fs.mkdir(target)
  const keep = path.join(target, 'keep.txt')
  await writeFile(keep)

  const plan = await merger.buildPlan([keep], target, 'counter')

  assert.deepEqual(plan.actions, [])
})
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npm test`
Expected: FAIL — loose files map with `path.relative` producing `../`, or no target validation (`ENOENT`) etc.

- [ ] **Step 3: Rewrite `buildPlan` and its conflict resolver in `src/merger.js`**

Replace `resolveConflict` with a claimed-aware resolver (this also stops the existing `note_1_1` double-suffix):

```js
function isSameOrInside(child, parent) {
  const rel = path.relative(parent, child)
  return rel === '' || (rel !== '..' && !rel.startsWith('..' + path.sep) && !path.isAbsolute(rel))
}

async function resolveDestination(destPath, strategy, isTaken) {
  if (!(await isTaken(destPath))) return destPath

  const dir = path.dirname(destPath)
  const ext = path.extname(destPath)
  const stem = path.basename(destPath, ext)

  if (strategy === 'date') {
    const today = new Date().toISOString().slice(0, 10)
    const candidate = path.join(dir, `${stem}_${today}${ext}`)
    if (!(await isTaken(candidate))) return candidate
  } else if (strategy === 'random') {
    const rand = crypto.randomBytes(2).toString('hex')
    const candidate = path.join(dir, `${stem}_${rand}${ext}`)
    if (!(await isTaken(candidate))) return candidate
  }

  let n = 1
  while (true) {
    const candidate = path.join(dir, `${stem}_${n}${ext}`)
    if (!(await isTaken(candidate))) return candidate
    n++
  }
}
```

Replace `buildPlan` with:

```js
async function buildPlan(sources, target, strategy = 'counter') {
  const targetAbs = path.resolve(target)

  let targetStat
  try {
    targetStat = await fs.stat(targetAbs)
  } catch {
    throw new Error('Target folder not found.')
  }
  if (!targetStat.isDirectory()) {
    throw new Error('Target is not a folder.')
  }

  const { files, dirs } = await expandSources(sources)

  for (const dir of dirs) {
    if (isSameOrInside(targetAbs, dir)) {
      throw new Error('Target folder is inside a source folder. Merge cancelled.')
    }
  }

  const claimed = new Set()
  const actions = []
  const isTaken = async (p) => claimed.has(p) || await exists(p)

  for (const { src, rel } of files) {
    let destPath = path.join(targetAbs, rel)
    if (destPath === src) continue

    let renamed = false
    if (await isTaken(destPath)) {
      destPath = await resolveDestination(destPath, strategy, isTaken)
      renamed = true
    }
    claimed.add(destPath)
    actions.push({ src, dest: destPath, renamed })
  }

  return { actions, sourceDirs: dirs }
}
```

`crypto` is already required at the top of the file. Delete the now-unused `walkDir` function (it has no remaining callers).

- [ ] **Step 4: Run the tests to verify they pass**

Run: `npm test`
Expected: PASS (11 tests).

- [ ] **Step 5: Commit**

```bash
git add src/merger.js tests/merger.test.js
git commit -m "feat: build merge plans from folders and loose files"
```

---

### Task 4: Safe source cleanup in `execute`

**Files:**
- Modify: `src/merger.js`
- Test: `tests/merger.test.js`

**Interfaces:**
- Consumes: plan shape `{ actions, sourceDirs }` from Task 3.
- Produces: `merger.execute(plan, progressCb): Promise<{ moved: number, errors: string[] }>` — unchanged signature, new cleanup behavior.

- [ ] **Step 1: Write the failing tests**

Append to `tests/merger.test.js`:

```js
test('execute moves files and removes emptied source folders', async (t) => {
  const root = await tempDir(t)
  const src = path.join(root, 'src')
  const target = path.join(root, 'target')
  await fs.mkdir(target)
  await writeFile(path.join(src, 'a.txt'))
  await writeFile(path.join(src, 'sub', 'b.txt'))

  const plan = await merger.buildPlan([src], target, 'counter')
  const progress = []
  const result = await merger.execute(plan, (p) => progress.push(p))

  assert.equal(result.moved, 2)
  assert.deepEqual(result.errors, [])
  assert.ok(await exists(path.join(target, 'a.txt')))
  assert.ok(await exists(path.join(target, 'sub', 'b.txt')))
  assert.equal(await exists(src), false)
  assert.equal(progress.length, 2)
})

test('execute keeps the source folder when a move fails', async (t) => {
  const root = await tempDir(t)
  const src = path.join(root, 'src')
  const target = path.join(root, 'target')
  await fs.mkdir(target)
  await writeFile(path.join(src, 'stuck.txt'), 'safe')

  const plan = {
    actions: [{
      src: path.join(src, 'gone.txt'),
      dest: path.join(target, 'gone.txt'),
      renamed: false,
    }],
    sourceDirs: [src],
  }
  const result = await merger.execute(plan, () => {})

  assert.equal(result.moved, 0)
  assert.equal(result.errors.length, 1)
  assert.ok(await exists(src))
  assert.ok(await exists(path.join(src, 'stuck.txt')))
})

test('execute never deletes the folder loose files came from', async (t) => {
  const root = await tempDir(t)
  const sourceDir = path.join(root, 'one')
  const target = path.join(root, 'target')
  await fs.mkdir(target)
  const file = path.join(sourceDir, 'a.txt')
  await writeFile(file)

  const plan = await merger.buildPlan([file], target, 'counter')
  await merger.execute(plan, () => {})

  assert.equal(await exists(file), false)
  assert.ok(await exists(sourceDir))
})
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npm test`
Expected: FAIL — the "keeps the source folder" test sees `src` deleted because the old code calls `fs.rm(plan.source, { recursive: true, force: true })`.

- [ ] **Step 3: Replace the cleanup in `execute`**

In `src/merger.js`, remove the `if (plan.source) { ... fs.rm ... }` block and add after the move loop:

```js
  for (const dir of plan.sourceDirs || []) {
    await removeEmptyTree(dir)
  }
```

Add this helper:

```js
async function removeEmptyTree(dir) {
  let items
  try {
    items = await fs.readdir(dir, { withFileTypes: true })
  } catch {
    return false
  }

  let empty = true
  for (const item of items) {
    if (item.isDirectory()) {
      const childEmpty = await removeEmptyTree(path.join(dir, item.name))
      if (!childEmpty) empty = false
    } else {
      empty = false
    }
  }
  if (!empty) return false

  try {
    await fs.rmdir(dir)
    return true
  } catch {
    return false
  }
}
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `npm test`
Expected: PASS (14 tests).

- [ ] **Step 5: Commit**

```bash
git add src/merger.js tests/merger.test.js
git commit -m "feat: delete only emptied source folders after a merge"
```

---

### Task 5: `scanStats` over multiple sources

**Files:**
- Modify: `src/merger.js`
- Test: `tests/merger.test.js`

**Interfaces:**
- Consumes: nothing from earlier tasks.
- Produces: `merger.scanStats(sources: string[]): Promise<{ files: number, folders: number, bytes: number }>` — folder counts only subdirectories inside dropped folders, as today.

- [ ] **Step 1: Write the failing test**

Append to `tests/merger.test.js`:

```js
test('scanStats combines a folder and loose files', async (t) => {
  const root = await tempDir(t)
  const src = path.join(root, 'src')
  await writeFile(path.join(src, 'a.txt'), 'abc')
  await writeFile(path.join(src, 'sub', 'b.txt'), 'de')
  const loose = path.join(root, 'c.txt')
  await writeFile(loose, 'wxyz')

  const stats = await merger.scanStats([src, loose])

  assert.deepEqual(stats, { files: 3, folders: 1, bytes: 9 })
})
```

- [ ] **Step 2: Run the test to verify it fails**

Run: `npm test`
Expected: FAIL — old `scanStats(dir)` calls `fs.readdir` on a file path or ignores the second source.

- [ ] **Step 3: Rewrite `scanStats`**

Replace the function in `src/merger.js`:

```js
async function scanStats(sources) {
  let files = 0
  let folders = 0
  let bytes = 0

  async function recurse(current) {
    const items = await fs.readdir(current, { withFileTypes: true })
    for (const item of items) {
      const full = path.join(current, item.name)
      if (item.isDirectory()) {
        folders++
        await recurse(full)
      } else {
        files++
        try {
          const stat = await fs.stat(full)
          bytes += stat.size
        } catch {
          // skip unreadable files
        }
      }
    }
  }

  for (const source of sources) {
    const abs = path.resolve(source)
    let stat
    try {
      stat = await fs.stat(abs)
    } catch {
      continue
    }
    if (stat.isDirectory()) {
      await recurse(abs)
    } else {
      files++
      bytes += stat.size
    }
  }

  return { files, folders, bytes }
}
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `npm test`
Expected: PASS (15 tests).

- [ ] **Step 5: Commit**

```bash
git add src/merger.js tests/merger.test.js
git commit -m "feat: scan stats across folders and loose files"
```

---

### Task 6: IPC and preload contract

**Files:**
- Modify: `main.js:36-54`
- Modify: `preload.js`

**Interfaces:**
- Consumes: `merger.scanStats(sources)`, `merger.inspectPaths(paths)`, `merger.buildPlan(sources, target, strategy)`, `merger.execute(plan, progressCb)`.
- Produces: IPC channels
  - `scan-stats` ← `{ sources: string[] }`
  - `inspect-paths` ← `{ paths: string[] }` → array of `{ path, kind }`
  - `preview-merge` ← `{ sources: string[], target: string, strategy: string }`
  - `run-merge` ← same, returns `{ moved, errors }`
  - preload `window.api.inspectPaths({ paths })`

- [ ] **Step 1: Update the IPC handlers in `main.js`**

Replace the four handlers with:

```js
ipcMain.handle('scan-stats', async (_event, { sources }) => {
  return merger.scanStats(sources)
})

ipcMain.handle('inspect-paths', async (_event, { paths }) => {
  return merger.inspectPaths(paths)
})

ipcMain.handle('preview-merge', async (_event, { sources, target, strategy }) => {
  return merger.buildPlan(sources, target, strategy)
})

ipcMain.handle('run-merge', async (event, { sources, target, strategy }) => {
  const plan = await merger.buildPlan(sources, target, strategy)

  return merger.execute(plan, (progress) => {
    event.sender.send('merge-progress', progress)
  })
})
```

- [ ] **Step 2: Expose `inspectPaths` in `preload.js`**

In the `contextBridge.exposeInMainWorld('api', {...})` object add:

```js
inspectPaths: (opts) => ipcRenderer.invoke('inspect-paths', opts),
```

- [ ] **Step 3: Verify syntax and tests**

Run (each on its own line):

```
node --check main.js
node --check preload.js
npm test
```

Expected: no syntax errors, 15 tests PASS.

- [ ] **Step 4: Commit**

```bash
git add main.js preload.js
git commit -m "feat: pass source lists through IPC and preload"
```

---

### Task 7: Renderer — multi-item source, folder/file browse, target validation

**Files:**
- Modify: `renderer/index.html:52-91,141`
- Modify: `renderer/app.js`
- Modify: `renderer/style.css` (append `.drop-error` rule)

**Interfaces:**
- Consumes: `window.api.scanStats({ sources })`, `window.api.inspectPaths({ paths })`, `window.api.previewMerge({ sources, target, strategy })`, `window.api.runMerge({ sources, target, strategy })`.
- Produces: UI state `{ sources: string[], target: string | null }`.

- [ ] **Step 1: Update `renderer/index.html`**

Replace the SOURCE `.drop-hint` (line 58) with:

```html
<span class="drop-hint">Drop folder or files here<br/>or <button class="link-btn" id="source-browse-folder">folder</button> · <button class="link-btn" id="source-browse-files">files</button></span>
```

Replace the TARGET `.drop-hint` (line 82) with:

```html
<span class="drop-hint">Drop folder here<br/>or <button class="link-btn" id="target-browse">browse</button></span>
<span class="drop-error" id="target-error" hidden></span>
```

Rename the old SOURCE browse button id `source-browse` to `source-browse-folder` (its app.js reference is replaced in Step 3). Replace the single hidden input (line 141) with:

```html
<input type="file" id="folder-input" webkitdirectory style="display:none" aria-hidden="true" />
<input type="file" id="files-input" multiple style="display:none" aria-hidden="true" />
```

Keep every other element (stats chips, preview panel, progress, done) unchanged.

- [ ] **Step 2: Append the error style to `renderer/style.css`**

```css
/* ── Drop-zone transient error ─────────────────────────────────── */
.drop-error {
  font-size: 11px;
  color: var(--danger);
  margin-top: 4px;
  font-family: var(--sans);
}
```

- [ ] **Step 3: Rewrite the source/target state and handlers in `renderer/app.js`**

Keep theme handling, panels, preview rendering, progress, done panel, and helpers unchanged. Replace the state block, DOM refs for inputs/browse, drop-zone setup, browse logic, `setFolder`/`loadStats`, `updateButtons`, preview/run guards, and reset with:

```js
const state = {
  sources: [],
  target: null,
  plan: null,
  sourceStats: null,
  targetStats: null,
}

const sourceBrowseFolder = document.getElementById('source-browse-folder')
const sourceBrowseFiles  = document.getElementById('source-browse-files')
const targetBrowse       = document.getElementById('target-browse')
const targetError        = document.getElementById('target-error')
const folderInput        = document.getElementById('folder-input')
const filesInput         = document.getElementById('files-input')

function getDroppedPaths(e) {
  return Array.from(e.dataTransfer.files)
    .map((f) => window.api.getPathForFile(f))
    .filter(Boolean)
}

function setupDropZone(zone, role) {
  zone.addEventListener('dragover', (e) => {
    e.preventDefault()
    e.stopPropagation()
    zone.classList.add('drag-over')
  })

  zone.addEventListener('dragleave', (e) => {
    if (!zone.contains(e.relatedTarget)) zone.classList.remove('drag-over')
  })

  zone.addEventListener('drop', (e) => {
    e.preventDefault()
    e.stopPropagation()
    zone.classList.remove('drag-over')
    const paths = getDroppedPaths(e)
    if (!paths.length) return
    if (role === 'source') {
      setSources([...new Set(paths)])
    } else {
      applyTargetDrop(paths)
    }
  })

  zone.addEventListener('click', (e) => {
    if (e.target === zone || e.target === zone.querySelector('.drop-zone-inner')) {
      triggerBrowse(role === 'source' ? 'source-folder' : 'target')
    }
  })
}

async function applyTargetDrop(paths) {
  if (paths.length !== 1) {
    showZoneError('Drop a single folder.')
    return
  }
  const [info] = await window.api.inspectPaths({ paths })
  if (!info || info.kind !== 'folder') {
    showZoneError('Target must be a folder.')
    return
  }
  setTarget(info.path)
}

let errorTimer = null
function showZoneError(message) {
  targetError.textContent = message
  targetError.hidden = false
  clearTimeout(errorTimer)
  errorTimer = setTimeout(() => { targetError.hidden = true }, 4000)
}
```

Browse wiring (replaces `browseRole`/`fileInput` logic):

```js
let browseRole = null

sourceBrowseFolder.addEventListener('click', (e) => { e.stopPropagation(); triggerBrowse('source-folder') })
sourceBrowseFiles.addEventListener('click', (e) => { e.stopPropagation(); triggerBrowse('source-files') })
targetBrowse.addEventListener('click', (e) => { e.stopPropagation(); triggerBrowse('target') })

function triggerBrowse(role) {
  browseRole = role
  if (role === 'source-files') {
    filesInput.value = ''
    filesInput.click()
  } else {
    folderInput.value = ''
    folderInput.click()
  }
}

folderInput.addEventListener('change', () => {
  if (!folderInput.files.length) return
  const f = folderInput.files[0]
  const filePath = window.api.getPathForFile(f)
  if (!filePath) return
  const folderPath = filePath.slice(0, filePath.lastIndexOf(f.name) - 1)
  if (browseRole === 'target') setTarget(folderPath)
  else setSources([folderPath])
})

filesInput.addEventListener('change', () => {
  const paths = Array.from(filesInput.files)
    .map((f) => window.api.getPathForFile(f))
    .filter(Boolean)
  if (paths.length) setSources([...new Set(paths)])
})
```

State setters (replace `setFolder` and `loadStats`):

```js
function setSources(paths) {
  state.sources = paths
  sourcePath.textContent = paths.length === 1 ? paths[0] : `${paths.length} items`
  sourcePath.title = paths.join('\n')
  sourceZone.classList.add('has-path')
  resetPanels()
  updateButtons()
  loadStats('source', paths)
}

function setTarget(path) {
  state.target = path
  targetPath.textContent = path
  targetPath.title = path
  targetZone.classList.add('has-path')
  resetPanels()
  updateButtons()
  loadStats('target', [path])
}

async function loadStats(role, paths) {
  const statsEl = role === 'source' ? sourceStats : targetStats
  statsEl.hidden = true
  try {
    const stats = await window.api.scanStats({ sources: paths })
    const filesEl   = document.getElementById(`${role}-files`)
    const foldersEl = document.getElementById(`${role}-folders`)
    const sizeEl    = document.getElementById(`${role}-size`)
    filesEl.textContent   = `${stats.files} file${stats.files !== 1 ? 's' : ''}`
    foldersEl.textContent = `${stats.folders} folder${stats.folders !== 1 ? 's' : ''}`
    sizeEl.textContent    = formatBytes(stats.bytes)
    statsEl.hidden = false
    state[`${role}Stats`] = stats
  } catch {
    // non-fatal: stats are informational only
  }
}

function updateButtons() {
  const ready = state.sources.length > 0 && state.target
  previewBtn.disabled = !ready
  runBtn.disabled = true
}
```

Preview and run guards/payloads:

- `previewBtn` handler: guard `if (!state.sources.length || !state.target) return`, call `window.api.previewMerge({ sources: state.sources, target: state.target, strategy: strategySelect.value })`.
- `runBtn` handler: same guard, call `window.api.runMerge({ sources: state.sources, target: state.target, strategy: strategySelect.value })`.
- `resetBtn` handler: set `state.sources = []`, `state.target = null`, clear both path texts and `title`, remove both `has-path` classes, hide both stats, reset buttons/panels as today.

Remove every reference to the old `fileInput`, `source-browse`, `state.source`, and `setFolder`.

- [ ] **Step 4: Check syntax and run unit tests**

Run (each on its own line):

```
node --check renderer/app.js
npm test
```

Expected: no syntax error; 15 tests PASS.

- [ ] **Step 5: Manual smoke test**

Run: `npm start`

Verify each, in order:

1. App opens with no DevTools console errors.
2. Drop two loose files onto SOURCE → path label reads "2 items", chips read `2 files · 0 folders` plus total size.
3. Click `folder` in SOURCE → choosing a folder merges exactly like before (stats chips update).
4. Click `files` in SOURCE → multi-select files works and shows "N items".
5. Drop a single file onto TARGET → inline message "Target must be a folder.", target unchanged.
6. With a folder source, Preview still shows the same relative destination structure as before the change.
7. Create `note.txt` inside TARGET first, then preview two loose `note.txt` files from different folders → rows show `note_1.txt` and `note_2.txt`, highlighted as renamed.
8. Run merge → files land in TARGET root, source loose files disappear, the pre-existing `note.txt` is untouched, and every dropped source folder is gone.
9. Put TARGET inside the SOURCE folder, Preview → the alert includes "Target folder is inside a source folder. Merge cancelled." and no files move.
10. Theme toggle and "Merge another" reset still work.

- [ ] **Step 6: Commit**

```bash
git add renderer/index.html renderer/app.js renderer/style.css
git commit -m "feat: accept folders and loose files in the source zone"
```

---

## Self-Review Notes

- Spec coverage: multi-item source (Tasks 2, 3, 7), loose files to target root (Task 3), recursive folder merge (Task 3), conflicts including same-name loose files (Task 3), combined stats (Task 5, 7), target folder validation (Task 3 + manual Task 7), target-inside-source guard (Task 3), safe source cleanup (Task 4), browse folder/files (Task 7), move semantics (Task 4 tests).
- Type consistency: `sources` is `string[]` across merger, IPC, preload, renderer; `sourceDirs`, `actions`, `{ path, kind }` used consistently.
- Review Focus items map to tests: loose file in target root (Task 3), target inside source (Task 3), failed move keeps source (Task 4), same-name loose files (Task 3), target file drop (manual Task 7 step 5).

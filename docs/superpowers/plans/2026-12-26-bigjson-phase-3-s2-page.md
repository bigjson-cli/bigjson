# bigjson phase 3, package s2: task list

**Package:** "Package s2: Seams in the page" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-s2-page`.

**Goal:** the page has the places, elements and hooks for all page packages of this phase, and looks as before.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan. Each guard is taken out once by hand at the end, and a test has to fail.

Before each commit, in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.

## Decisions

- **Which `Actions` of `help.ts` the new ones join** (left to the package): `HelpActions`. `Actions` stays what `openFiles` and `goTo` need.
- **`Ctrl S` with `--read-only`** is taken and does nothing, so that the browser does not save the page. `Ctrl Z` and `Ctrl Y` are left to the browser then.
- **`Ctrl Shift S` and `Ctrl Shift Y`** are not ours. Undo and redo are taken only with an open file, as the other keys.
- **The dialog of the shortcuts** lists `Ctrl Y` too: the spec, section 15, wants every shortcut in it.
- **New texts** stand in the catalogue: `pending` (the bar), `bulk_edit` (the button), `help_dialog` (the group "Edit"), `index_panel` (the label of the drawer, moved as it was). The markup of `layout.ts` takes a message through `text`, which escapes it; the plan of the language packages names this function for l4b.
- **`Stop` in place of `Cancel`** on `#pending-stop`: the dictionary has "stop" for work that runs. The id stays.
- **The label of a panel in the drawer is a `Text`,** because a new file has no old door.
- **`Esc` and the narrow sidebar** are done by `drawers.ts`, for every panel: the listener of `Indexes` on the element would take the key also when another panel has the drawer.
- **Closing leads back to where the last panel was opened from.** The code in the plan remembers only the first one.
- **`isLate` ends** with a save, a reload or a rebuild here, and when a view turns out to be gone, because another tab has read the file again.
- **The drawer is filled when a panel gets it.** What `Indexes` shows is kept in its own elements.
- **A line of the kind `editor`** is empty in `render.ts`, like `gone`: the data view draws it.
- **Two of the three limits of the page** are sent by `hello`, too. A test holds them equal to it; the third, 1,000 entries, is not sent and is held to the program and to the demo.

## Where the plan's text and the code differ

- `DrawerPanel.label` is a `Text`, not a `string`.
- `drawers.ts`: when `leave` of a panel that closes opens another one, the code of the plan hides the drawer of the new one. Here it stays.
- `demo/handler.ts` needs no line.
- `moveTo` of the host runs as one action, so that no listener sees a half of it.

Task 4 was done before task 3, because `mountPending` gets the drawers.

## Task 1: elements, styles, limits

Files: `crates/bigjson-text/texts/{pending,bulk_edit}.toml` with what `cargo texts` writes; `web/index.html`, `web/demo.html`, `web/src/{layout,limits}.ts`, `web/src/demo/limits.ts`, `web/src/styles/{editing,recordeditor,pending,bulkedit}.css`; `web/test/{layout,limits,rowactions}.test.ts`.

| Test | Input | Result |
|---|---|---|
| `the page has the parts for editing` (`layout`) | the layout | `#bulk-menu` beside `#bulk-edit`, `#pending` last in the content; hidden, with their roles and words |
| `a text in the markup is escaped` (`layout`, added) | `<`, `&`, `"` | HTML that gives the same text |
| `has no style attribute and no script` (`layout`, exists) | the new elements | holds |
| `both pages link the fourteen style sheets, in the same order` (`layout`, longer) | both pages | the four behind `export` |
| `the limits are those of the program` (`limits`) | 1 MiB, 16 MiB, 1,000 entries | equal to `hello.limits` of the demo server, and to its list of changes |
| the limits of the demo (`limits`, longer) | the new numbers | equal the Rust file |
| `Stop` in `indexpanel` | the page has a hidden button of this name | the test looks in the menu |
| `no control of a later phase` (`rowactions`) | the page | only `Schema check` is looked for |

- [x] Commit `feat: add the parts of the page for editing`

## Task 2: hooks of the session

Files: `web/src/{changes,editing,recordeditor}.ts`, `web/src/{session,files,windows,render}.ts`, `web/src/demo/{pending,server}.ts`; `web/test/{edit-hooks,savestate}.test.ts`.

| Test | Input | Result |
|---|---|---|
| `an event of changes reaches the changes` (`edit-hooks`) | `changes.updated`, `save.progress` | `take` and `progress` are called with them, also for a file that is not on the screen |
| `another program still writes` | `save.late` | `isLate`, topic `changes`; gone after a save, a reload here, one of another tab |
| `an unknown file is no fault` | the same with an id that is not open | nothing |
| `the state of a place stays readable` (`savestate`) | a place with an open editor | neither the editor nor its draft is saved, and it alone makes no place |
| `what the changes can ask of the session` (`edit-hooks`, added) | the host: `active`, `place`, `fileOf`, `refresh`, `moveTo`, `changed`, `tell` | what the seam says of each; `pin` only for the place on the screen |
| `a save leads each place on` (`edit-hooks`, added) | `moveTo` of the host | each place of this file gets the anchors while its view is there; then a new view, as one action |
| `a place that was saved keeps its share` (`edit-hooks`, added) | `moveTo` of a place with a tree | no anchor, no current line; the fraction stays, also of each stage |
| `the rev of the windows never goes down` (`edit-hooks`, added) | `refresh` with 5, then 3 | 5 |
| `the editors are there when the panels are` (`edit-hooks`, added) | before and after `attachEditors` | `null`; what was given |
| `the demo forgets the changes of a file` (`edit-hooks`, added) | a file is closed, or read again | `forget` with its id |

- [x] Commit `feat: hand the changes of a file to the page`

## Task 3: keys

Files: `crates/bigjson-text/texts/help_dialog.toml`; `web/src/{help,panels,banner}.ts`, `web/src/{pending,saveas,bulkedit}.ts`; `web/test/{help,layout}.test.ts`, `web/e2e/keys.spec.ts`.

| Test | Input | Result |
|---|---|---|
| `save works while typing` | `Ctrl S` in the filter bar, in a text area, on the body | `save()` each time; the browser's own is stopped |
| `undo belongs to the field while typing` | `Ctrl Z` in the filter bar; on the body | nothing taken; `undo()` |
| `redo has two keys` (added) | `Ctrl Shift Z`, `Ctrl Y`; without a file; with `Alt` | `redo()`; nothing |
| `a dialog keeps its keys` | a modal dialog is open | none of the four does anything |
| `read-only has no keys of editing` | `readOnly` in `hello` | nothing is called, `Ctrl S` is stopped, the group is not in the dialog |
| `the shortcuts dialog lists what works` (longer) | the group "Edit" | its six lines |
| `every way leads to its place` (`layout`, longer) | the new mounts | save, the editors, Save as, the export, the drawers |

- [x] Commit `feat: add the keys of editing`

## Task 4: one drawer for several panels

Files: `crates/bigjson-text/texts/index_panel.toml`; `web/src/{drawers,indexpanel,panels}.ts`; `web/test/drawers.test.ts`.

| Test (`drawers`) | Input | Result |
|---|---|---|
| `one panel has the drawer` | open A, open B, close A | A is told `leave` once; B has it, with its label |
| `the focus goes back` | the button; another panel opened from elsewhere; it is gone or hidden by then; the focus was not in the drawer | the button; the newer place; the records; it stays |
| `a panel that closes itself when it is left` | `leave` of A calls `close(A)`; then open B | one `leave`; B has the drawer, and it is not hidden |
| `a panel that opens another one` | `show` of A calls `open(B)` | B has it, each was told `leave` at most once |
| `a panel that opens another one when it is left` (added) | `leave` of A calls `open(B)`; close A | B has the drawer, and it is not hidden |
| `Esc closes the panel that has the drawer` (added) | `Esc` in it; one that the panel has used itself | closed; open |
| `a narrow sidebar makes room` (added) | open in a narrow window, with the sidebar and without | folded; stays |
| `the indexes share the drawer` (added) | another panel takes it from `Indexes` and gives it back | the question of `Indexes` closes; it asks for nothing meanwhile; its content comes back |
| the tests of `indexpanel.test.ts` | as they are | pass |

- [x] Commit `feat: let several panels use the drawer`

## At the end

- [x] Take each guard out once, see its test fail, put it back
- [ ] Merge `origin/main`, all checks, one push, the report

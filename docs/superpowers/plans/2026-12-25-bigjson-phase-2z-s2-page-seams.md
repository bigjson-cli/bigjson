# bigjson phase 2z, package s2: task list

**Package:** "Package s2: Seams in the page" of `2026-12-25-bigjson-phase-2z-stages.md`. Branch `claude/p2z-s2-page-seams`.

**Goal:** a place of the page has a stage and a tree, every hook is there, and every shared file of `web/` is done with. Nothing of it can be seen but a button that is off.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan.

Before each commit, in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`. Before the push also `cargo test -p bigjson --test protocol_typescript` and the end-to-end tests in Chromium.

## Decisions

- **How `Ctrl Enter` and the keys are tested before f** (left to the package). `N` and `T` are pressed in `help.test.ts` with `session.stages.next` and the panel replaced; `layout.test.ts` shows where they lead. Of `Ctrl Enter` two things are tested: that the dialog lists it, and that a listener on `#query-box` in the capturing phase keeps it from the filter bar. What it does is a test of f. Until then it applies the filter, as `Enter` does.
- **Chains in tests.** The demo server refuses `within` until package w. `test/chains.ts` notes each chain that was asked for and gives the server the same condition as one text. The tests stay right when w is done.
- **The limits.** The four numbers go into `demo/limits.ts` alone. The page asks the server and has no use for them, so the eleven of `limits.ts` stay eleven.
- **A stage is opened again with its filter.** `StageHost.open` keeps the text of the bar when it is asked for the stage that is on the screen, and leaves it behind when it goes to another one. Otherwise a change of another tab, or a tree that differs from that of the session, would drop the filter of the user (decision 17). To empty the bar there is `enterFilter('')`.
- **The tree is asked for again when a view is gone.** `areStagesKnown` ends with the view in `#drop`, so after a reload here or in another tab too, and not only with the connection (decision 23).
- **What is typed while another stage is being opened stays**, as with "Show in context".
- **"The filter was not removed"** is told only when one stood in the bar.
- **Between two conditions of `conditionsOf`** stands a comma. With a line end alone, a pattern at the start of a condition would be read as a division, and the words in it as fields.
- **`copyText` with a promise** tells why the promise failed. `copyValue` uses it, so there is one way to write to the clipboard.
- **The label in the export dialog** comes from `labelOf`, which gives nothing until w. The test compares with `labelOf`.

## Where the plan's text and `main` differ

- `savestate.ts`: `isMoved` and `saved` have `query` on `main`. It stays.
- `files.ts`: `restore` reads `query` of a place and sets `place.query`. It stays.
- `filterbar.ts`: a plain click calls `setFilter` directly, as on `main`, and not `useCondition(text, false)`, which does the same: `sidebar.test.ts`, which this package does not own, looks at that call.
- `demo/server.ts`: the preferences have `queries`. Nothing to do with this package.

## Task 1: the state of a place

Files: `src/{files,savestate,client,session,filterbar,statusbar,indexpanel}.ts`, new `src/stages.ts`; new `test/{chains,stage-hooks.test}.ts`; `test/{filter-session,saved-session,savestate,files,filterbar,statusbar,indexpanel,client,session}.test.ts`.

| Test | Input | Result |
|---|---|---|
| `a stage without a filter in the bar is a condition` (`filter-session`) | a place put on a stage by hand, read again | `within` and `text: ''` in the request; `filter.text` is `''`; the count and the export are there |
| `a wrong stage does not empty the bar` (`filter-session`) | `view.open` fails with `link: 0` | the draft stays, `refused` is `null`, the message is told |
| `only Enter changes a stage that is edited` (`filter-session`) | `editing` set by hand; `applyFilter` from a list, with Shift, `useCondition`, `setFilter('')`, `Enter` | the draft; the draft `and` the text; `stopEditing`; no request until `Enter`, which calls `applyEdit` once |
| `a click still filters` (`filter-session`) | the same without an edit | as before |
| `a place comes back with its stages` (`saved-session`) | a session whose place has a tree and a `stage` | the first `view.open` has the chain; `left` has the places |
| `what is saved has the tree` (`savestate`) | a place with two stages, the second shown | the anchor of the shown one is that of the place |
| `a tree is not dropped for a place` (`savestate`) | 25 places, 3 with trees | as `places_with_a_tree_stay` of s1 |
| `leaving a stage remembers its place` (`files`) | `goTo` there and back | anchor and fraction of each |
| `nothing is cleared where nothing stands` (`filterbar`) | a stage with an empty bar | no `×` |
| `the indexes of a chain are named` (`statusbar`, `indexpanel`) | stages on `level` and `service`, an empty bar, both indexed; then `service` not | both in the tooltip; `Index service` on this stage and again on another; `service` first in the list |
| `a refusal names its link` (`client`, added) | an `error` with `link: 0` | `RequestError.link` is 0 |
| `a stage opens at its own place`, `a stage whose record is gone opens at its share`, `what is typed while a stage is being opened stays` (`stage-hooks`, added) | the host opens another stage, the same one, and one that fails | the bar is empty and the place that of the stage; the bar and the place stay; all as before |
| `show in context goes to the stage above` (`stage-hooks`, added) | with a filter in the bar; with an empty bar | the same stage; its parent; then all records |
| `the tree is asked for when the view is gone` (`stage-hooks`, added) | a reload, a lost connection | `load` with a place that does not know its tree |
| `a tree of another tab reaches its place` (`stage-hooks`, added) | `stages.updated` for a known container and for others | `take` once |
| `a change of the tree is told and noticed`, `a lost connection does not speak of a filter where none stood` (`stage-hooks`, added) | `changed`, `moved`, `tell` of the host; an empty text on a stage | the topics; a file that is moved; no word of a filter |
| `a filter that no longer opens leaves the stage` (`filter-session`, added) | the filter in the bar is refused after a reload | the stage without it |
| `a copy tells why there is none` (`session`, added) | a promise that fails; a browser that refuses | the reason; "The browser did not allow copying" |

Commit: `feat: give each place its stages`

## Task 2: the page around it

Files: `src/{layout,help,panels,bulk}.ts`, new `src/{stagebar,stagespanel}.ts`, `src/styles/stages.css`, `index.html`, `demo.html`; `src/demo/{server,sessions,fieldindexes,handler,limits}.ts`, `src/demo/handlers/view.ts`, new `src/demo/stages.ts`, `src/demo/handlers/stages.ts`; `test/{layout,help,bulk,limits,demo-indexing,filterbar,stage-hooks}.test.ts`; `e2e/keys.spec.ts` (`LISTED`).

| Test | Input | Result |
|---|---|---|
| `the export says in which stage it is` (`bulk`) | the four views of the table under "Beside phase 2y" | its lines; without a filter the button is off until f3 |
| `the demo names the fields of a chain` (`demo-indexing`) | `forFilter` with two texts | `unindexed` of both, each field once |
| `the page has every element`, `both pages link the nine style sheets, in the same order`, `every way leads to its place` (`layout`) | the new elements, the sheet, the two keys | there, waiting; `stages.css` after `filter.css` |
| `the shortcuts dialog lists what works`, `the keys of stages` (`help`, the second added) | the three keys; `N`, `T` with and without a file, a tree, a dialog, a text field | listed; taken only where they do something |
| `Ctrl Enter can be caught before the bar` (`filterbar`, added) | a capturing listener on `#query-box` | nothing is applied |
| the limits (`limits`) | the four numbers | equal the Rust file |
| `indexes answer a chain when they have all its fields` (`demo-indexing`, added) | an index on both fields, on one, and a search in one stage | 1; 0; 0 |
| `the elements of stages wait` (`layout`, added) | the page | where they stand, hidden or off |
| `a text without stages is a condition as before` (`stage-hooks`, added) | `conditionOf` with no `within` | as `view.open` before |
| `a refusal names its link`, `a file that is closed has no trees`, `a save goes through the trees` (`stage-hooks`, added) | a `Refusal` with `link`; `file.close`; `session.save` with trees in the state | the `error` has it; `forget`; `fill`, `putInto`, `addMissing` in this order, and an old place with a tree stays |

Commit: `feat: make room for the stages in the page`

## After the review

- A filter that is entered while another stage is being opened is for that stage: `opening` knows its stage. "Add with `and`" then starts from the text of that view, and not from the filter of the stage that is left.
- Going to another stage takes the wish for a filter back, so nothing is told about it.
- `Stages.counted(place)` is called with each new count, also one that came before its view was known, and before the topic `count`. The body is w's.
- A `stage` of a session that is not in its tree is none.
- Tests: `a filter that is entered while a stage is being opened is for that stage`, `a stage that is chosen while a filter is on its way takes its place`, `each count is told` (`stage-hooks`); `a stage that is not in the tree is not on the screen` (`savestate`). `the export says in which stage it is` says nothing about all records any more: that is for 2y f3.

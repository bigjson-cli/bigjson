# bigjson phase 2, package 2e: task list

**Package:** "2e: Count, marks, show in context, export dialog" of `2026-12-23-bigjson-phase-2-filter.md`. Branch `claude/p2-2e-count-and-marks`.

**Goal:** the user sees the count, where the matches are, why a record matches, and how a search goes; filters by a value; shows a match among its neighbours; exports the matches. Four faults of phase 1 are gone.

All paths are below `web/`. Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests of the plan exist under exactly its names; tests marked **+** are added here. Before each commit `npm run check`, `npm run typecheck`, `npm test` and `npm run build` pass.

## Task 1: the count

Files: `src/{statusbar,scrollbar,scroller,dataview}.ts`, `src/styles/{data,panels}.css`; `test/{statusbar,scrollbar}.test.ts`.

- [x] `the status bar counts`: `counting… 40%` with `Cancel`; `counting stopped at 40%`; `1,234 match · 1.2% · counted in 3.1 s`
- [x] `records too large are told`: `skipped` 2 and 1, at the end of the text
- [x] `a rare match is not nothing`: 1 of 1,000,000 is `<0.01%`
- [x] `the line under the bar shows the progress`: `#count-progress` is as wide as `share`, and gone at the end
- [x] `marks on the scrollbar`: `ticks` 0, 1, 100: no mark, 0.12, 0.55
- [x] **+** `the marks fit the height and the theme`: drawn again when the track has another height or the theme changes; gone without a count
- [x] `a filter does not move the thumb`: the same fraction, also the same height of the thumb when the records are of one size
- [x] **+** `a count draws no row`: ten counts, and no frame of the rows

Commit: `feat: show the count and where the matches are`

## Task 2: marks in the records

Files: `src/{marks,render,dataview,statusbar}.ts`, `src/markworker.ts` (new), `src/styles/data.css`; `test/{marks,markworker}.test.ts` (new; the second runs without a page), `test/{render,statusbar}.test.ts`.

- [x] `plain text`: every place, also as it is written in JSON (`"` as `\"`); `case ignored`; `marks that touch are one`; **+** `at most 1,000 places in a line`
- [x] `a pattern with flags`, `a pattern that the browser does not know` (`(?x) a`: no marks, no message), `an empty match marks nothing`: asked of the worker's own module
- [x] `a pattern runs only in the worker`, `a pattern that takes too long is given up`, `a late answer changes nothing`, `a new filter gets a new worker`: as in the plan, with a stand-in for the worker
- [x] **+** `an answer in time is not given up`: the limit is for each text, from the moment at which it is sent to a worker that is loaded
- [x] **+** `a worker that does not load is given up`: the note, no message
- [x] **+** `long texts are not sent`: 4 KiB are, one byte more is not
- [x] **+** `names are not marked` and `marks are text` (`test/render.test.ts`)
- [x] **+** `the build has the worker as a file`: below `assets/`, and no `blob:` or `data:` in the call

Commit: `feat: mark what the filter looks for`

## Task 3: the states of the view

Files: `src/{dataview,scroller}.ts`, `src/styles/{data,panels}.css`; `test/states.test.ts` (new).

- [x] `a note says how far the search is`: `searching… N records checked`, below, above, and above old rows while the first match is looked for; the number grows
- [x] `a slow search dims the rows after 150 ms`; `a refused text dims the rows until the next key`
- [x] `nothing matches`: `No record matches the filter`, `Clear the filter`; **+** `an empty file is not a filter without a match`
- [x] `a finished count with nothing needs no search`: no `view.window` is sent, or the one that runs is stopped
- [x] `a fault offers to try again`; `rows stay while a new view opens`
- [x] **+** `records that come above leave the top row where it is`; `the place stays while the count grows`; `a filter keeps the place, and so does removing it`

Commit: `feat: say how a search goes`

## Task 4: row actions

Files: `src/{rowactions,dataview,scroller}.ts`, `src/styles/{data,panels}.css`; `test/{rowactions,scroller}.test.ts`.

- [x] `filter by a value`: `n == 9007199254740993` from a closed record; `filter by a broken line`: `$valid == false`
- [x] **+** `a click uses a condition, Shift adds it`; `filter by a value that is not here as a whole`; `filter by a value of an open record`, also in an opened part; `filter by a member of an object`
- [x] `show in context flashes`: the same height on the screen, the class for 900 ms, none with reduced motion; **+** `show in context needs a filter`
- [x] `no control of a later phase` names those of phases 3 and 4 only

Commit: `feat: filter by a value and show a match in context`

## Task 5: export

Files: `src/bulk.ts`, `src/styles/panels.css`; `test/bulk.test.ts` (new).

- [x] `the format changes the extension`, `an existing file asks`, `the result is told after the dialog has closed`, `an export can be stopped`, `an error stays in the dialog`, `read only offers a download`, `a download is a link`: as in the plan; **+** `the path starts as the name of the file`
- [x] **+** `the button waits for a match`; `the number is live`; `broken records are told before`; `the open file is never replaced`; `a failed download shows no path`; `a refusal of the program is shown`; `the dialog goes with its filter`

Commit: `feat: export the matching records`

## Task 6: what phase 1 left

Files: `src/{dataview,statusbar,rowactions,topbar}.ts`, `src/styles/layout.css`; `test/{scroller,statusbar,topbar,rowactions}.test.ts`.

- [x] `go to first makes it current`, `a zoomed container shows a percentage`, `the top bar fits in 380 pixels`, `a picked list behind the cut can be zoomed`: as in the plan

Commit: `fix: mend what phase 1 left in the page`

## At the end

- [x] The page of the demo in Chromium with `?filtering=`, both themes, 1280 px and 380 px: wheel, keys, the scrollbar with its marks; no message in the console
- [x] The worker loads under the policy of the program
- [x] All checks of "Global Constraints", `npm run contract`, `npm run e2e -- --project=chromium`; `git status --porcelain` prints nothing

## Decisions left to the package

- **Whether the marks on the scrollbar are elements or a canvas:** a canvas, as in the preview. The thumb moves over them with every frame, and hundreds of elements with an opacity of their own would be put together again each time. Where several parts share a row of pixels, the fullest one counts, so that nothing adds up.
- **How the note above the first row keeps the rows in place:** it lies over the first row, as in the preview, and takes no room in the flow. The anchor names a record, so records that come above it change nothing.

Further decisions:

- **The note about patterns** belongs to the applied filter, not to a view or a tab: coming back to the container does not try the pattern again.
- **One text at a time** is sent to the worker, and only of rows on screen. What was scrolled past is never asked for.
- **"No record matches the filter" and the fault** are shown by the data view. `DataView.nothing` says `'empty'` only for a container without records, as its description says, so `banner.ts` goes on telling that.
- **The height of the thumb** counts the bytes of the records on screen, not those between them, which a filter hides. Without a filter the two are the same.
- **With reduced motion** the record gets a still background for the same time, under another class.
- **`Cancel` while an export runs** stops it and closes the dialog, as `Esc` and `×` do.
- **The order of the row actions** is `Copy value`, `Filter by this`, `More`. The preview has `Filter by this` first, but the end-to-end test `row actions` of phase 1 goes to `Copy value` with one `Tab`, and that file belongs to another package.
- **At 600 pixels and less** the status bar shows the count in the place of the facts of the file, so that `Cancel` stays in reach.
- **A value about which no condition can be written,** such as a whole record that is one long text, gets the line `Click on a value in the record to filter by it.` in the menu.

# bigjson phase 2, package 2w: task list

**Package:** "2w: Tab state and demo server" of `2026-12-23-bigjson-phase-2-filter.md`. Branch `claude/p2-2w-tab-state`.

**Goal:** the page knows filters: a session that applies them, a window cache that searches, a demo server that answers all messages of phase 2, and the elements and stubs that 2d and 2e fill.

All paths are below `web/`. Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests of the plan exist under exactly its names; tests marked **+** are added here. Before each commit `npm run check`, `npm run typecheck`, `npm test` and `npm run build` pass.

## Task 1: the demo filters

Files: `src/demo/{query,evaluate,passes}.ts`, `src/demo/handlers/{analyze,export}.ts` (new); `src/demo/{server,handler,profile,limits,main}.ts`, `src/demo/handlers/{view,cancel,prefs,profile}.ts`; `test/{demo-query,demo-filter}.test.ts` (new), `test/{views,demo-panels,demo-indexing,limits}.test.ts`.

- [x] `test/demo-query.test.ts`: each case of the conditions file with `preview: true`, one test for each; **+** `there are 257 of them`
- [x] **+** `a record that is too large to test`: `$bytes > 5` true; `level == "a"`, `$valid`, `"x"` and their `not` unknown
- [x] **+** `the texts to mark`: order, `ignoreCase`, the pattern and flags as typed; none for `level == "a"`
- [x] `a filtered window holds only matches`: `level == "error"`, 50 records from both ends: only matches, in file order
- [x] `a refused text has its span`: `level ==`: `filter`, 8 to 8; the older view still answers. **+** a wrong pattern: `regex` with its span
- [x] `a sparse search reports how far it is`, `a count can be stopped`, `the first count follows the answer`, `suggestions are those of the rules`: as in the plan
- [x] **+** `a window that ends in the middle goes on`: `end` is `null` with records, never without; the next request gets the rest, or nothing and `"end"`
- [x] **+** `a search can start at a record that does not match`: from an id, a number, a fraction, both ways, with and without `inclusive`
- [x] **+** `an empty filter is none`; `a schema view is refused` (in `test/views.test.ts`, in place of `refuses a spec, …`)
- [x] **+** `the last count has the whole`: `done`, `matched`, `total`, the sum of 1,024 `ticks`, `broken`, `skipped`
- [x] **+** `the editor is answered`: tokens, the error, completions after a field, an operator and `is`; `a newer text ends the older one`
- [x] **+** `the history changes in steps`: use, star, clear, the limit, a text that is too long
- [x] **+** `an export tells what it wrote`: a download, a path, `exists`, `overwrite`, broken records left out, stopped with `cancel`
- [x] **+** `an index tells its size` when the end of the container is known

Commit: `feat: let the demo server filter`

## Task 2: windows under a filter

Files: `src/windows.ts`; `test/windows.test.ts`.

- [x] `a filtered view goes on after a null end`, `an empty pending answer keeps the search`, `a search tries the other way`, `nothing either way is said once`, `a new view leaves the old one alone`: as in the plan
- [x] **+** `a file that grew is searched again`: both sides had ended without a match; after `index.progress` the next search asks again; a view with matches asks beyond its last one

Commit: `feat: search in the window cache of a filtered view`

## Task 3: the session

Files: `src/{conditions}.ts` (new), `src/{client,session,files,dataview}.ts` (`flash` in `dataview.ts` is a stub); `test/{conditions,filter-session}.test.ts` (new), `test/{client,files,session}.test.ts`, `test/{view,panels-page}.ts`.

- [x] `test/conditions.test.ts`: `combine` and `conditionsFor`, the inputs of the plan; **+** each condition that is offered compiles in the demo and is true for the value it was made from, unless it says the opposite
- [x] `test/client.test.ts`: **+** `an error keeps its span`; **+** `a count can be stopped as long as the connection lives`
- [x] `test/filter-session.test.ts`: the thirteen tests of the plan, from `a filter keeps the top record` to `a filter that no longer opens is dropped`
- [x] **+** `a count that comes before its view is known is kept`, `a count of an older view is dropped`, `the same filter again opens nothing`, `the analysis of an older text is null`, `the history is asked for each time`, `an export names the view`, `the strip stays folded`, `a refusal of a text that was changed meanwhile is not shown`

Commit: `feat: apply filters in the session`

## Task 4: the elements

Files: `src/{layout,panels}.ts`, `index.html`, `demo.html`; `src/{filterbar,suggestbar,bulk,marks}.ts`, `src/styles/filter.css` (new, stubs); `test/layout.test.ts`.

- [x] `the page has every element`: only `#pending`, `#drawer`, `#modes` and the schema controls are missing
- [x] `both pages link the six style sheets, in the same order`
- [x] **+** `the button for the export waits`: `Export…`, disabled; `#st-filter`, `#filter-error`, `#count-progress`, `#filter-clear` hidden

Commit: `feat: add the elements of the filter bar`

## Task 5: after the review

Branch `claude/p2-2w-races`. One commit for each point; each test was seen to fail first.

- [x] `test/filter-session.test.ts`: `a newer filter on its way is not thrown away`, when the user comes back to a stopped count, and by "Try again" after a fault
- [x] `test/windows.test.ts`: `a file that grew is searched again`: the last match is read again; it may have become longer, or not match any more
- [x] `test/filter-session.test.ts`: `what is typed meanwhile stays`, while a record is shown in context
- [x] `test/conditions.test.ts`: `combine takes no longer for quotes that never close`, 128 KiB and 1 MiB
- [x] `test/filter-session.test.ts`: `a filter that got lost says so`: no connection, or the file was reloaded. A notice tells it; the text stays as a draft without a refusal
- [x] `a full history is told once, and is no fault of the filter`; in the demo `the history has room for 4 MiB of text`
- [x] `test/demo-query.test.ts`: `two hundred levels`, as in the engine

## Task 6: growth at any moment

Branch `claude/p2-2w-growth`.

- [x] `test/windows-growth.test.ts`: `a file that grows at any moment is shown as it is`: a model of the server; growth, events and answers in any order; 3,000 runs, more with `BIGJSON_RUNS` and `BIGJSON_SEED`
- [x] `test/windows.test.ts`: `and what was wrong with its last line is forgotten`
- [x] `test/filter-session.test.ts`: `and a filter that was to be removed is told as that`; `when four other places are shown before the answer`
- [x] `test/demo-filter.test.ts`: `what is blank is what the program calls blank`, every code point

A request remembers how often the file had grown when it was asked for. When its answer comes after that, the end that it tells is not believed, and the records from the old end on are read again.

## Task 7: a stopped export says how it ended

Branch `claude/p2-2w-export-cancel`.

- [x] `test/client.test.ts`: `a request whose end is waited for`: after an abort the answer, `cancelled` or a lost connection ends it; one that was stopped before is not sent
- [x] `test/filter-session.test.ts`: `a stopped export says how it ended`; in the demo a stopped export leaves no file

## At the end

- [x] The page of the demo in Chromium, both themes, 1280 px and 380 px, with a filter applied through the session; no message in the console
- [x] All checks of "Global Constraints", `npm run contract`, `npm run e2e -- --project=chromium`, `cargo test --workspace`; `git status --porcelain` prints nothing

## Decisions left to the package

- **Whether the applied filter of a place survives `file.reload`:** yes. The view is opened again with it. If it is refused then, the records are shown without a filter, and the text stands in the input with its refusal. A reload as the other kind makes new places, without filters.
- **How many old views stay open while a new one is opened:** one for each place, the one on screen. A newer filter replaces the request that is on its way; when its view opens nevertheless, it is closed at once.

Further decisions:

- **The same filter again** goes into the history and opens no new view, unless its count was stopped or its pass had a fault.
- **"Show in context"** loads the records around the line into the new view first, and then changes the view in one step. So the line does not jump.
- **Counts and faults of a view that is not known yet** are kept while a view is being opened: in the demo they come before the page has read the answer.
- **`combine` puts a side into parentheses also when the `or` stands inside parentheses already,** as the seam says. Too many never change the meaning. A side with a `/` outside quotes and an `or` anywhere gets them too, because only the server can tell a pattern from a division.
- **A record that is an array** has no path for its items (`[0]` and `.[0]` are errors of the language). Its conditions speak of `.`: `. contains 5`, or `any(., …)`.
- **The demo** tests 1,000 records in one turn of the event loop. A search does not wait for the count.

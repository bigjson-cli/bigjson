# bigjson phase 2, package 2d: task list

**Package:** "2d: Filter bar and suggestion strip" of `2026-12-23-bigjson-phase-2-filter.md`. Branch `claude/p2-2d-filter-bar`.

**Goal:** the filter bar (colours, errors, completion, history, cheat sheet), the suggestion strip and the conditions of the field card work as in the approved preview.

All paths are below `web/`. Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests of the plan exist under exactly its names; tests marked **+** are added here. Before each commit `npm run check`, `npm run typecheck`, `npm test` and `npm run build` pass.

## Task 1: the input

Files: `src/filterbar.ts`, `src/styles/filter.css`; `test/filterbar.test.ts` (new).

- [x] `colours come with the answer`: type `a == 1`: at first one plain piece, then `t-field`, `t-op`, `t-number`
- [x] `an answer to older text is dropped`: two texts, answers in the wrong order: the colours of the second
- [x] `enter applies`: `Enter`: `setFilter` with the text; the summary leaves `Enter to apply`
- [x] `an error in the middle is told at once`: `a === 1`: underline, `MESSAGE (column N)` with N = `start` + 1, red border
- [x] `an unfinished text has patience`: `level ==`: underline at once; the message after 800 ms, and not while the list is open
- [x] `leaving or enter ends the patience`: blur; `Enter`: the message at once
- [x] `escape goes back in three steps`: list closes; the applied text comes back; the focus goes to `#viewport`
- [x] `clear empties and removes`: `×`: empty input, no filter; hidden without a text and a filter
- [x] `the summary`: `N so far`, `N match · P%`; empty when stopped
- [x] `a slash focuses the filter` (key in `src/help.ts`): focus, text selected
- [x] `the bar works in an object container`: sample `orders`: not disabled, same placeholder
- [x] `the text of a filter is text`: `"<img onerror=…>"`: text nodes only
- [x] **+** `a refusal of another kind is shown`: `view.open` answers `internal`: the sentence under the input, the typed text stays, `Enter to apply`; gone when the text changes
- [x] **+** `a text that was not applied stays`: the connection is away: text kept, `Enter to apply`
- [x] **+** `a very long text is not coloured`: 1,000,000 characters: no `analyze`, no copy, the input shows its own text; `Enter` applies all of it
- [x] **+** `enter belongs to the input method`: `isComposing`: nothing is applied
- [x] **+** `a count that broke is not shown as running`: a fault of the pass: the summary is empty

## Task 2: completion

Files: `src/completion.ts` (new), `src/filterbar.ts`; `test/completion.test.ts` (new).

- [x] `opens while typing`, `opens with arrow down on an empty input`, `the arrows go round`, `tab and enter accept`, `shift takes no key`, `a click keeps the focus`, `accepting is one step of undo`, `a space after an accepted word is swallowed`, `closes when nothing fits`, `closes on blur and when the container changes`
- [x] **+** `an offer for an older text takes no key`; **+** `a long label is cut, and accepted whole`

## Task 3: history and cheat sheet

Files: `src/filterbar.ts`, `src/styles/filter.css`; `test/filterbar.test.ts`.

- [x] `the history has stars first`, `a click uses, shift adds`, `a star keeps the focus`, `clear history keeps the stars`, `an empty history says so`, `every example is a condition`
- [x] **+** `the history is asked for each time`; **+** `a long entry is cut in the list and used whole`

## Task 4: the strip

Files: `src/suggestbar.ts`, `src/styles/filter.css`; `test/suggestbar.test.ts` (new).

- [x] `at most fourteen, one group in turn`, `more shows all by group`, `a share below a tenth of a percent is a count`, `an exact share has no sign`, `the strip folds and stays folded`, `an object offers to zoom`, `waits for the sample`, `a chip is applied, with shift added`
- [x] **+** `an estimated p95 has the sign`: a whole profile with `numbers.estimated`: `≈` for `path > p95` only
- [x] **+** `very many suggestions are cut`: 100,000: 14 chips, 1,000 rows, a note; a long condition is cut and applied whole

## Task 5: field list and shortcuts

Files: `src/sidebar.ts`, `src/help.ts`, `e2e/keys.spec.ts` (`LISTED`); `test/{sidebar,help}.test.ts`.

- [x] **+** `the card offers conditions`: up to 4 without `values`; `exists`/`missing` if fewer than 2 (`is not null` inside an array); click applies, shift adds
- [x] **+** `a click puts the path at the caret`: with spaces where needed
- [x] **+** `a part of the fields is said`: `partly`: `Only a part of the fields is listed.`
- [x] **+** `an estimated median has the sign`
- [x] `the shortcuts dialog lists what works` with the filter keys
- [x] Tests of phase 1 that opened the card by a click open it by resting on the field

## Decisions left to the package

- **The row for "Clear history":** a divider and one row `Clear history` below the list, in the popover. It is there only when an entry without a star exists. The arrow keys reach it.
- **One `analyze` for each key, or for the last one of a frame:** the last one of a frame. One request gives the colours, the error and the completions.

## At the end

- [x] The bar in the demo in Chromium: both themes, 1,400, 1,280, 900, 700 and 380 px, beside the preview, keyboard only
- [x] `npm run check`, `typecheck`, `test`, `build`, `contract`, `e2e -- --project=chromium --trace off`; `git status --porcelain` prints nothing

## Where this differs from the text of the plan

- `every example is a condition` sends the examples to the demo, except the group `Calculate and names`: the demo knows no arithmetic and no `$key`. The test pins the two texts.
- Tasks 1 and 2 are one commit: the input needs the list (`an unfinished text has patience`, `escape goes back in three steps`).

# Phase 5, package h1 (Keys): task list

Plan: [phase 5](2026-12-26-bigjson-phase-5-hardening.md), "Packages h1 and h2: Keyboard and screen readers", tasks 1 and 2, decisions 22 to 25, point 32.

## Decisions left to the package

The three points of the plan (the sentences that are said, how long "a moment" is, the way out of the listbox for `More`) belong to tasks 3 and 4, so to h2. What the rows of task 1 leave open:

- **`Shift →` on a line inside of a record** unfolds the whole record, and the current line stays the same line at the same place on the screen. On a stub inside, the stub stays one, as after `Alt click` on the arrow of the record. On a list to zoom into it zooms in, as `Alt click` does. On a record that is a plain value and on the error row it does nothing.
- **`Unfold fully` in the menu** stands where the menu is about a record that can be unfolded: on its one line, or on its first or last line when it is open. When a value in the record is picked, the menu is about that value, and the entry is not there.
- **What `.` and `,` go through:** texts, numbers, words, and empty lists and objects, in their order on the line. A list or object with something in it is passed over: its values are the next ones. What is behind the `…` of the line cannot be picked, as with the pointer.
- **A picked value beyond the right edge** is seen without `Wrap` too: the text of that one line is moved until it is, clear of the actions of the row, and goes back when nothing is picked any more. A click never moves the text.
- **A row that is drawn anew keeps its pick** when the same value stands there: a late answer of the server can come right behind the key, and the outline is the only sign of where the keys are.
- **`→` on the error row** reads the file once, also when the key is held.
- **Where the new keys stand in the shortcuts dialog:** `. ,` under `Move`, `Shift →` under `Fold` before `Alt click`, `Shift Enter` under `General` after `Shift click`.

## Tasks

- [x] 1. `feat: unfold a record fully with the keyboard`: `dataview.ts`, `rowactions.ts`, a new text `records.unfold_fully`. Tests: `Shift → unfolds a record fully` (a closed record; one with a stub; a line inside; a plain value and the error row: nothing), `the menu unfolds a record fully`.
- [x] 2. `feat: show more of a long text with the keyboard` and `feat: read a broken document as JSONL with the keyboard`: `dataview.ts`. Tests: `→ shows more of a long text`, `→ on the error row reads the file as JSONL`.
- [x] 3. `feat: pick a value of a closed record with the keyboard`: `rowactions.ts`. Tests: `. and , go through the values of a closed record`, `the pick goes with its record`, `. and , leave other keys and fields alone`; end to end: a value beyond the edge is seen.
- [x] 4. `feat: list the new keys`: `help.ts`, `help_dialog.toml`, `LISTED` in `web/e2e/keys.spec.ts` with a step for each. Tests: the count of keys in `help.test.ts`, `every shortcut`.
- [x] 5. `test: hold the focus and Shift Enter in a browser`: `web/e2e/keys.spec.ts`. Tests: `a star keeps the focus`, `Shift Enter adds with and` (the history, the cheat sheet, the suggestions, "Filter by this"), `the drawer keeps the focus on a switch`. The first two needed no code. The third did: the drawer gives the focus to the records while they are hidden, so the data view takes it back when they are on the screen again (`dataview.ts`, with unit tests in `states.test.ts`); `drawers.ts` stays as it is.
- [x] Each guard taken out once, all checks, the new end-to-end tests ten times, one push, report.

## After the review

- [x] A value picked by key comes into the view from above, below and beyond the edge, also when it is the last one and the key finds no next.
- [x] It stays in sight when the width changes. A value picked by a click does not: the text is not moved for it.
- [x] A value wider than the line is shown with its name, when that leaves it half of the line.
- Not done: the first file opened with `Ctrl O` on an empty page leaves the focus on the page itself. The data view is not told when the dialog closes, so that belongs to the dialog.

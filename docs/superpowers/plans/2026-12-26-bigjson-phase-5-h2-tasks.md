# Phase 5, package h2 (Screen readers): task list

Plan: [phase 5](2026-12-26-bigjson-phase-5-hardening.md), "Packages h1 and h2: Keyboard and screen readers", tasks 3 and 4, decisions 22 to 25, point 29.

## Decisions left to the package

**The sentences.** They are in `crates/bigjson-text/texts/reader.toml`.

| Line | Sentence |
|---|---|
| A closed record, an open one | `Record 41, folded, 14 keys`, `Record 41, unfolded, 14 keys`; a list has `14 items`. While the number is not known (the record was cut, or is still being read) it is left out |
| Its number is an estimate | `About record 41` stands for `Record 41` in each sentence. Without any number it is `Record` |
| A record that is a key of an object | `Record 3, orders, folded, 2 items` |
| A record that is a plain value | `Record 41: 7` |
| A value in a record, an item of a list | `level: "error"`, `[0]: 3` |
| A list or object in a record | `user, folded, 3 keys`, `user, unfolded, 3 keys` |
| The last line of a list or object | `user, end`, `Record 41, end` |
| A value or a name of more than 100 characters | its first 100, with `…` |
| A text of which nothing is here yet | `body, a text of 5.2 MB` |
| A broken record | `Record 41, not valid JSON: ` and the reason |
| A line that shows a sentence itself (still being read, a fault, `Zoom in to see all`) | that sentence |
| A value picked with `.` or `,` | its path in the record and the value: `b.c: 2`, `d[0]: 3` |

- **Which keys speak:** `↑ ↓ ← →`, `Shift →`, `.` and `,`; `Home` and `Go to` when a key was used last, as soon as the record is there. At the first and the last line the same sentence comes again, so that the end can be heard. `PgUp PgDn Space End` move no current line and say nothing; `↓` behind them says the first line on the screen.
- **A moment** is 200 ms without a further key. That is longer than the time between two repeats of a held key.
- **The way out of the listbox for `More`:** the buttons stand beside the listbox, not in it. `→` on a session goes to its `More`, `←` back; `Tab` goes there as before. A `grid` would have changed the roles that the UI reference, section 18, gives.

## Tasks

- [x] 1. `feat: say the current line to screen readers`: `scroller.ts`, `reader.toml`, the unit `key`, hooks in `dataview.ts` (`Rows.record`, `isOff`, the calls behind the arrow keys). Tests: `the current line is said`, `held keys say the last one`, `the pointer says nothing`, `values are text`, `nothing is said of rows that are out of date`, `a growing file says nothing`, `without a line nothing is said`, `a fault is said`, `home and go to are said when they were done by key`, `at the end the same sentence comes again`, `another list takes back what was to be said`, `a number that is not known yet is about`, `a record without a number, and one that is a key of an object`, `values that are not here have a size or the state of their reading`, `the current row is marked for readers`.
- [x] 2. `feat: say the value that a key has picked`: `scroller.ts` (`sayValue`, `showElement`), `dataview.ts` (the small scroll by hand goes). In one commit with task 1: both share the way of speaking. Tests in `rowactions.test.ts`: `the picked value is said`, `a picked value that the line does not show whole says so`; the tests of h1 for the scroll stay.
- [x] 3. `fix: hide the scrollbar from screen readers`: `scrollbar.ts`. Test: `the scrollbar is hidden from readers`.
- [x] 4. `fix: give each page its landmarks and a heading`: `layout.ts`, `completion.ts` (the list lies in the landmark of its field). Tests: `the page has its landmarks`, `the list lies in the landmark of its field`.
- [x] 5. `fix: keep the buttons out of the list of sessions`: `sessionspanel.ts`, `sessions.css`. Tests: `the list of sessions holds rows only`, `the button of a session goes with it`.
- [x] 6. `fix: say the words that are seen`: `sessionspanel.ts` (the session button), `stagespanel.ts`. Test: `names hold what is seen`.
- [x] 7. `test: turn the clock where rows are kept`: `scroller.test.ts`, `row elements are kept for a while`.
- [x] 8. Each guard taken out once, the accessibility tree looked at in Chromium, all checks, one push, report.

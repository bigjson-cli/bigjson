# bigjson phase 3, package h: task list

**Package:** "Package h: Editing in the rows" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-h-rows`.

**Goal:** values are changed in place, records duplicated, deleted and restored, and every state shows as in the UI reference.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan. Each guard is taken out once by hand at the end, and a test has to fail.

Before each commit, in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`; after new texts also `cargo texts` and `cargo test -p bigjson-text-tools`.

## Decisions

- **Where the field lives while its row is off the screen** (left to the package): it is **kept**, not committed. The field is no part of the row. It stands over the value, directly in `#viewport`, and follows it with each frame. So nothing that is drawn again can take it out of the document: the text, the cursor, the focus and a word that is being composed stay. While its row is off the screen it cannot be seen, and keeps the focus; the first letter that is typed brings the row back.
- **One function ends the field**, and is told why: saved, left, given up, or its record is gone. It lets go of the field first, so the `blur` of an element that is taken away means nothing.
- **A browser window that loses the focus** is no leaving: the field is still the active element then.
- **`Enter` waits for the answer** before the field closes. When the server refuses, the field stays, with the sentence of the server below it. A field that was left closes at once, and a refusal of its value is told as a notification.
- **`commit()`** of a value that was left a moment ago waits for that answer, too.
- **Unchanged** is the same text, without the space around it. What differs in spacing only, the server knows.
- **After a save or a reload** the field closes: its id can lead to another record. After a lost connection it stays, unless the file turns out to be another one.
- **A value that a line shows more than once** (a name that occurs twice in an object): a path names the last one. For an earlier one, on the one line of a closed record, and where a name on the way occurs twice, the whole record opens as JSON.
- **`Enter` on a closed record** edits the value that `.` or `,` has picked, else opens the JSON editor.
- **What has a bar says its state**, on each line: `new record`, `deleted`, `changed`. The first line of a new record is called "New record".
- **A deleted record** is struck through in `--text-muted`, not at 55%: that would have too little contrast (spec 15, WCAG AA). The rows under a refused filter do the same.
- **While a save runs** all entries that change something are off, and `Edit` and `Enter` say why.
- **`No record matches the filter`** is known without asking only as long as nobody has changed the file. After the first change the server is asked for the records: deleted and changed ones, also those that were changed back, stay listed without being counted.
- **The JSON editor** gets a row that the data view keeps as long as the editor is open, so that it is not drawn again. When it leaves the screen the records take the focus, and it gets it back when it returns.

## Texts

New ones, area `editing`; the words are those of the UI reference, section 7, where it has them.

## Task 1: states

Files: `web/src/{render,lines,scroller}.ts`, `web/src/styles/editing.css`, `web/test/{render,lines,scroller}.test.ts`, `crates/bigjson-text/texts/editing.toml` with what `cargo texts` writes.

| Test | Input | Result |
|---|---|---|
| `the bars of an edited record` | `changed` with a value deep inside, a list, the whole record; folded and open | the bar on the first line and on each line at or under a changed path |
| `new and deleted records` | | green on all lines, number `new`; red on all, struck through; both said to assistive technology |
| `no longer matches` | `kept` | the words on the first line, with the tooltip |
| `states are text` | markup and direction marks in names and values | text |
| `a line is under a path` (`lines`, added) | | |
| `the state of a line is said` (`scroller`, added) | new, deleted, changed, kept; the first line and one inside | the words behind the sentence |

- [x] Commit `feat: show what has been changed`

## Task 2: what stays listed, and room for the editor

Files: `web/src/{dataview,scroller,rowactions,lines}.ts`, `web/test/{states,scroller}.test.ts`. In files of w: `web/src/session.ts` (`showLine` and `sayCurrent` of `DataView`, and the call in `goToRecord`), `web/test/changes.test.ts` (the record is in sight, no longer at the top), `web/test/changes-random.test.ts` (the editor is closed before two tabs are compared). `web/test/contrast.test.ts` lists the field that is off the screen.

| Test (all added) | Input | Result |
|---|---|---|
| `the last match stays listed` (`states`) | it is edited, deleted; in a stage, too | the row, no message over it |
| `a list without a match gets one` (`states`) | a record is replaced, undone, by this tab and another one | the row |
| `a file without records gets one` (`states`) | insert, undo, with and without a filter | the row; empty |
| `random changes under a filter` (`states`) | two tabs, random steps | the rows are those of the server |
| `a record is shown a third down` (`scroller`) | far away, near the start, at the end | a third of the way down |
| `the editor has a row` (`scroller`) | in place of a record, below one, above the first, in an empty list | one line, as high as its element, the same element after a change |
| `the editor off the screen` (`scroller`) | scrolled away and back | the focus goes to the records and comes back |

- [x] Commit `feat: keep changed records in sight, and give the JSON editor a row`: the two share the way in which the records are looked for

## Task 3: a value in place

Files: `web/src/{editing,dataview,rowactions}.ts`, `web/src/styles/editing.css`, `web/test/editing.test.ts`.

The table of the plan, as it stands, and:

| Test | Input | Result |
|---|---|---|
| `a name that occurs twice` (added) | the first and the last value | the editor; the field |
| `a picked value` (added) | `.` and `Enter` | the field on that value |
| `the window loses the focus` (added) | | nothing is sent |
| `read-only` (added) | double-click, `Enter` | nothing |

- [x] Commit `feat: edit a value in place`

## Task 4: whole records

Files: `web/src/{rowactions,editing}.ts`, `web/test/{rowactions,editing}.test.ts`.

The table of the plan, as it stands, and `Duplicated below` (added).

- [x] Commit `feat: duplicate, delete and restore records`

## At the end

- [x] Take each guard out once, see its test fail, put it back
- [x] By hand in `demo.html` in Chromium: edit, scroll away and back, with a second tab
- [ ] Merge `origin/main`, all checks, one push, the report

# bigjson phase 2x, package g: task list

**Package:** "Package g: Indexes in the page" of `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`. Branch `claude/p2x-g-indexes-page`.

**Goal:** everything of UI reference 16.

All paths are below `web/`. Files: `src/indexpanel.ts`, `src/statusbar.ts`, `src/styles/indexes.css`, new `test/indexpanel.test.ts`, `test/statusbar.test.ts`. Each task: the tests, see them fail, the code, see them pass, one commit. Tests of the plan have exactly its names; those marked **+** are added here. Every test of the drawer runs twice: messages in the turn of their answer, and each in a turn of its own.

## Task 1: the drawer

| Test (`test/indexpanel.test.ts`) | Input | Result |
|---|---|---|
| `each state has its line` | the four states, for records and fields | the texts of UI reference 16 |
| `progress moves without drawing anew` | 100 `index.updated` | the same row elements; the focus stays |
| `a field is added` | pick `level`, `Enter` | `createIndex(['level'])`; the input is empty and has the focus |
| `a field in a list names the list` | `items[].price` | the note; `createIndex` with the field as typed |
| `why nothing can be added` | the three reasons, and 16 fields | the texts; `Save as session…` in the first case |
| `the menu of a field` | building, ready, stopped, failed | `Stop` only while it builds, `Go on` only when stopped or failed (calls `createIndex`) |
| `rebuilding asks first` | `Rebuild all…`, with and without a session | the question; `rebuildIndexes`; the button is not there |
| `a drawer follows the container` | zoom into a list, another file | the indexes of that one |
| `the end is announced once` | building, then ready | the `role="status"` has `level is indexed` once |
| **+** `after a delete the focus goes on` | delete the first, then the last row | the next row; the input |
| **+** `the key opens and closes it` | `open` twice; `open` from a menu button | open, closed; stays open |
| **+** `it closes without a file` | close all files | hidden |
| **+** `an old menu or question does nothing` | another tab switches the session, or the file changes, while it is open | it is gone; no request |
| **+** `a failed request is told and leaves nothing behind` | `createIndex`, `deleteIndex`, `stopIndexes`, `rebuildIndexes`, `storage` answer errors or the connection is lost | the message; the field is back in the input; nothing is disabled |
| **+** `it looks right while the program knows no indexes` | `index.list` and `storage.get` answer `internal` | no form, no list, no usage text |
| **+** `the footer says what all indexes take` | build and delete | `… of 50 GB used`, asked again after a change of states only |
| **+** `what was asked without a session is dropped when the user gives up` | `add`, then a press outside the dialog, then a session | no `index.create` |

## Task 2: the field card and the file row

| Test | Input | Result |
|---|---|---|
| `the field card has one line` | without, with, growing index; small file; no session | the three forms; `null` twice |
| **+** `an index of a list serves what is in it` | `items` indexed, card of `items[].price` | `Indexed` |
| **+** `the file row says what is being built` | building field; records still indexing | `indexing level 40%`; `null` |

## Task 3: the status bar

| Test (`test/statusbar.test.ts`) | Input | Result |
|---|---|---|
| `the count says that an index helped` | `fromIndex` 1, 0.5, 0.49, absent | `· index` twice, then not; the tooltip names the fields |
| `a slow filter offers an index` | `elapsed` 1,001 and 1,000, one and two fields; the same filter again | `Index level`, `Index 2 fields`; nothing at 1,000; not a second time |
| `every way leads on` (in `indexpanel.test.ts`) | `Storage…`, `Save as session…`, the hint with and without a session | `openStorage`; `saveAs`; `addIndexes` with the fields; `saveAs` first, and the fields when a session is there |
| **+** `the offer goes away when the index is made` | hint, then `index.updated` with the field | hidden |

## Task 4: looks

`src/styles/indexes.css`; the demo page in Chromium, dark at 1280 px, light at 380 px, 1400 px, keyboard alone. The checks of `web/`.

## Decisions left to the package

- **Names in the input: a plain `datalist`.** `completion.ts` cannot be reused without a change: its `CompletionList` takes the id `completion` and removes the filter bar's list, and offers what the server says for a filter text.

## Further decisions

- `open()` is the only way `help.ts` has for `I`, so it closes an open drawer. Called while the focus is on a button that opens a menu outside the drawer (a `More` menu gave it back), it only opens.
- The offer of the status bar is "once for each filter": once for each filter of a container of a file, on the view it came with (after the review).
- `Stop` in the menu of a field stops every index that is being built: `index.stop` names a container, not a field.
- Errors of the requests are told as every other one (`Session.tell`).
- A field is "indexed" for the card and the offer when its index, or one of what it lies in, exists.

## After the review

| Test | Input | Result |
|---|---|---|
| `only fields are offered, not the members of an object` | a profile with members and fields | the paths of the fields |
| `the offer is once for each filter of each file` | the same text on two files | offered on both |
| `a narrow sidebar does not lie over the drawer` | 380 px, the drawer closed and already open | the sidebar closes |
| `the focus stays in the drawer when what has it goes away` | a reason in place of the form; `Rebuild all…` goes | the focus is on something shown in the drawer |
| `the names that a filter reads` | division, patterns, quoted names | only real reads |
| `the count says that an index helped` | fields building, failed, stopped | the tooltip names the ready ones |
| `an entry or a button of what was there before does nothing` | a menu entry and `Rebuild` after a change of file | no request |
| `a field that is refused late does not go into the input of another file` | the refusal after a switch | the input stays empty |
| `a field whose request failed is not announced` | the field is made by another tab later | nothing is said |
| `an old answer about the sizes does not replace a newer one` | answers in the wrong order | the newer one stays |

## After the second review

| Test | Input | Result |
|---|---|---|
| `the count says that an index helped` | building, stopped, failed, with and without a built part | the tooltip names what is built and read; else `Answered from indexes` |
| `the names that a filter reads` | keywords in capitals, texts in single quotes, two divisions | only real reads |
| `a field that is not in the text costs no pattern` | 10,000 fields | no `RegExp` is made |
| `a zoomed list has its own offer` | the same text in two lists of a document | offered in both |

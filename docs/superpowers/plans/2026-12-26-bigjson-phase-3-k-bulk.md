# Phase 3, package k: Bulk edit

**Plan:** [bigjson phase 3](2026-12-26-bigjson-phase-3-editing.md), section "Package k". **Branch:** `claude/p3-k-bulk`, from `3e81936`.

## Decisions left to the package

- **The pause before a preview is asked for:** 300 ms after the last keystroke, the pause of the export preview (one constant, `PREVIEW_PAUSE` in `bulk.ts`). While the count runs, the preview is asked for again at most every 2 seconds.

## Decisions made while building

- **What the preview shows before the fields parse:** whole records. It is the preview of a delete, which is the same records and needs no field.
- **Which number the count line shows:** that of the view of the page (`place.count.matched`), which is live. While the count runs it says ", still counting"; no projected "≈" number.
- **When "Add to pending changes" is on:** the fields parse, the server has answered a preview for exactly these fields without a refusal, the count is complete and above 0, no save runs.
- **An empty set:** the button is off, so that no toast says "Added" for `seq: 0`.
- **A count that has failed** (`isBroken`) is treated as a stopped one: "Apply the filter again" is the way out of both.
- **The download link** is made by `startDownload` of `changes.ts`, which `bulk.ts` imports (one `export` in the file of w).

## Tasks

### 1. The lines of a view in one place (`bulk.ts`)

Files: `web/src/bulk.ts`, `web/src/changes.ts` (export only), `web/test/bulk.test.ts`.

| Test | Input | Result |
|---|---|---|
| the tests of the export dialog | as they are | pass unchanged |
| `a preview of a view that is gone says nothing` | the preview refused with `cancelled`, `not_open`, `internal` | nothing told for the first two; the message for the third |
| tests of `forgetRefusal` and `showControls` after `renewField` | see the report | |

### 2. The menu and the four dialogs (`bulkedit.ts`)

Files: `web/src/bulkedit.ts`, `web/src/styles/bulkedit.css`, `web/test/bulkedit.test.ts`, `crates/bigjson-text/texts/bulk_edit.toml` and what `cargo texts` writes.

| Test | Input | Result |
|---|---|---|
| `the menu` | a filter; none; a stage with an empty bar; no match; read-only; saving | on; off with "Apply a filter first"; on; off; not there; off |
| `each dialog sends its action` | the four | the action of the protocol; the toast after the dialog has closed |
| `the fields say what is wrong` | bad path; name with a dot; value that is no JSON; empty field | the sentences; the button off |
| `the preview follows the typing` | quick typing; answers out of order | only the last; no flash |
| `it waits for the count` | counting; done; stopped | "Still counting"; the number; "The count was stopped. Apply the filter again." |
| `another tab changes the file` | while the dialog is open | the count and the preview of now |
| `records that stay as they are` | broken records in the set | "N broken records stay as they are" for set, remove, rename; none for delete |
| `the where line` | a long filter; a chain of stages; direction marks | the lines of the export dialog |
| `by keyboard` | | menu, fields, the list of field names, add |
| `a refused add keeps the dialog` | a save that another tab runs; a refusal | the message; the dialog stays |
| `names and values are text` | markup, U+202E, a line break in names and values | text, cleaned |
| `a view that is gone closes the dialog` | file reloaded | closed, nothing left running |

Added while taking the guards out: late refusals, a preview that fails after one that was shown, a count that must not hold back typing, the same settings asked twice, a message that is not written again, a refusal that goes with the next keystroke, a closed dialog that asks for nothing, another file, quoted names.

- **A name with a control character or a direction mark** is not offered in the list of field names: the browser would show it as it is. It can be typed.
- **Narrow windows:** up to 640 px the filter has a line of its own while `Bulk edit` is shown; beside two buttons and the new one its input had 16 px at 380 px.

## After the review of pull request 170

- The focus of a delete stays on `Cancel`, and a held `Enter` presses nothing in a bulk dialog. This replaces the test "a delete gives the focus to the button".
- A removal or rename that changes nothing (an item of an array, the path `.`) shows the value before and after.
- "Add to pending changes" is on only for a preview asked for the state of the file as it is now.
- Tests for the value as typed, the toast after the answer, and what a preview shows.
- A field with an error has `aria-invalid` and `aria-describedby`.

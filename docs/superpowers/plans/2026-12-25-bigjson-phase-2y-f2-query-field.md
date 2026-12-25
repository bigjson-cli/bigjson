# bigjson phase 2y, package f2: The query field — Task list

**Goal:** a field of several lines that colours, completes and checks a query with the answers of the server, and what the session of the page needs for exports.

**Spec:** section 19 of the [UI reference](../specs/2026-12-23-bigjson-ui-reference.md), with section 5 for what the field shares with the filter bar, and the [Queries reference](../specs/2026-12-25-bigjson-queries-reference.md), 2, 11 and 15. Seams and rules: "TypeScript: the page" in the [plan](2026-12-25-bigjson-phase-2y-queries.md).

Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan. Before each commit, in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.

## Files (all in `web/`)

| File | What changes | Task |
|---|---|---|
| `src/completion.ts`, `test/completion.test.ts` | `TextField`; the third parameter `{ id, host }`; `remove()`; where the list stands in a field of several lines, and its keys there | 1 |
| new `src/queryfield.ts`, new `test/queryfield.test.ts` | `queryField`, `lineAndColumn` | 2 |
| new `src/styles/export.css`, `index.html`, `demo.html`, `test/layout.test.ts` | the tenth style sheet, before `layers.css` | 2 |
| `src/session.ts`, `test/session.test.ts`, `test/saved-session.test.ts` | the calls of `SessionAdditions` | 3 |

`src/filterbar.ts` is read only. Not touched: `src/bulk.ts`, `src/demo/`, `src/layout.ts`.

## Task 1: the completion list for both

| Test (`test/completion.test.ts`) | Input | Result |
|---|---|---|
| all that are there | | unchanged |
| `a list for a field of several lines` | a `textarea` of three lines in an element; the caret on line 2; `↓` on line 2 and on the last one; `Enter`, `Tab`, `Escape` with and without the list; `Ctrl Enter` with it | the list lies in the element, below line 2 and beside the caret; it is asked for on the last line only; without a list no key is taken; with it `Escape` does not reach what is around the field, and `Ctrl Enter` does |
| `two lists do not meet` | the page with its filter bar, and a field | two lists; each its own id, `aria-controls` and ids of rows |
| `the list stays beside the caret` (added) | the field is scrolled; there is no room below the line | it moves along; it stands above the line |
| `a list that is taken away` (added) | `remove()`, then keys and typing | no list, no call |

- [x] Commit: `feat: complete in fields of several lines`

## Task 2: the field

| Test (`test/queryfield.test.ts`) | Input | Result |
|---|---|---|
| `the text is coloured by the answer` | tokens of three lines, a template, a comment | spans `t-…`; the copy has the same lines as the text |
| `an empty field asks only when it is told to` | the field opens empty; its text is deleted; `↓`, a click; `Ctrl Space` | no request, three times; one, and the list with its offers |
| `an older answer is dropped` | two answers in the wrong order | the newer one; `answer` is `null` in between |
| `an error has its line and column` | an error on line 2; at the end of the text; behind it a comment; without a place | `(line 2, column 9)` at once; after 800 ms, or when the field is left; no place |
| `a refusal of the server stays until the text changes` | `refuse` with and without a span, an answer, then a key | shown, still shown, gone |
| `the format is asked for again` | `setFormat('csv')` twice | one request with `csv`; `answer` is `null` until it is there |
| `a pasted text is one step for the browser` | `put` with three lines | one `insertText` over the whole text; `changed` once, also when the browser tells of each line |
| `a very long text is left plain` | 20,001 characters | no copy, no request |
| `names are text` | `<img onerror=…>` in the text, in a completion, in a message | text nodes |
| `lines and columns` | `\n`, `\r\n`, `😀`, the end | the examples of `a_place_has_a_line_and_a_column` in the core |
| `it scrolls with its copy` | 30 lines, a long line | both at the same place in both directions |
| `a long message is cut, and shows no control characters` (added) | 256 KiB with `\u0007` and a sign that turns the direction around | about 300 characters, with `\ufffd` in their place; the line and the column are there |
| `it grows with its text` (added) | 1, 10 and 30 lines | 6, 10 and 14 rows |
| `an escape closes the list first` (added) | `Escape` twice in an open dialog | the list, then the dialog |
| `an answer that did not come is asked for again` (added) | `null`; then the field gets the focus | one more request |
| `it is taken away with its list` (added) | `close` with a request on its way, a message that waits and an open list | no call of `changed`, no list, no message |
| `a field that is disabled shows no list` (added) | `setDisabled(true)` while the list is open, then `false` | closed; the text can be changed again |

- [x] Commit: `feat: add a field for queries`

## Task 3: the session

| Test | Input | Result |
|---|---|---|
| `an export sends its settings` (`session`) | each field; `guard: true` and `excel: false` | as given; the last two are left out |
| `a query that was used goes into the history` (`session`) | an export that worked, one that was refused, one that was stopped, ones without a query: none, blank, `$`, a comment | `queryUse` once, for the first |
| `a newer preview stops the older one` (`session`) | two calls; a refusal; no view | `cancel` for the first, which gives `null`; the others reject |
| `the analysis of a query is not that of the filter` (`session`, added) | `analyze` and `analyzeQuery` side by side; two queries; a failure | both answers; `null` for the older one and for the failure |
| `the queries are asked for each time` (`session`, added) | `queries`, `starQuery`, `clearQueries`; no answer; a refusal | the requests; what was there last; a notice |
| `a full history of queries is told once` (`session`, added) | two exports that the history refuses with `query` | one notice; both exports have worked |
| `a place keeps its query` (`saved-session`) | an export in one container, zoom, back; `viewOf`, `placesFor` | the query is there; `session.save` holds it; a draft that was never exported is not sent |
| `queries follow the session` (`saved-session`) | another session is opened | its queries, and none of the ones before when it cannot be asked |

The demo server refuses queries until package f1b is there, so the answers in these tests are written by hand.

- [x] Commit: `feat: ask for exports with queries, their previews and their history`

## Decisions

**Left to the package**

- **The place of the caret in a `textarea`** is calculated, not read from the hidden copy. The field does not wrap, so the line follows from the line breaks, and the column from the width of the text before it, measured on a canvas as in the filter bar, with tab stops. The list then needs no copy, and it is right in the frame in which the copy is not painted yet.

**Further ones**

- **The list flips above the line** when there is no room below it: the dialog can lie low in a small window. It follows when the field or what is around it is scrolled.
- **`↓` in an empty field does nothing.** The UI reference lets the empty text be asked for only by the button and by `Ctrl Space`.
- **`Ctrl Enter` and `⌘ Enter` never accept a completion** in a field of several lines: they belong to the dialog.
- **An error of the analysis at 0 to 0 has no place** ("Protocol" in the plan). It is shown without a line and column.
- **An error that is empty in width is one at the end**, also when a comment follows it: it waits.
- **What is no query** is decided on the page by the rule of the Queries reference, 10: white space, comments and one `$`. Such an export goes neither into the history nor to the place.
- **An export without a query takes the query of its place away**: `Place.query` is that of the last export.
- **A refusal goes with the format too**, not only with the text: "A table needs a query …" says nothing about JSONL.
- **`isQuery` is exported by `session.ts`**: the dialog asks the same question to show its settings.
- **What a message shows:** 300 characters, and U+FFFD for control characters and for those that turn the direction around, by the rule of `printable` in the program.
- **The queries share the topic `history`** with the filters. Whether the user was told that a history is full is kept for each of the two.

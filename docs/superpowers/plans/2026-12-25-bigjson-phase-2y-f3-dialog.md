# bigjson phase 2y, package f3: the export dialog — task list

**Goal:** everything of UI reference 19. **Branch:** `claude/p2y-f3-dialog`. **Start:** `ccc9394`.

**Files** (all in `web/`): `src/bulk.ts`, `src/paths.ts`, `src/help.ts`, `src/styles/export.css`, `test/{bulk,paths,help}.test.ts`, one line of `contract/contract.test.ts`. `test/help.test.ts` is the test of a module of this package: it counts the keys.

Each step: write the tests, see them fail, write the code, see them pass, run the four checks, commit.

## Task 1: `feat: export every list, also without a filter`

| Test | Input | Result |
|---|---|---|
| `the name says what it is` (`paths`) | `events.jsonl`, `a.b.json`, `.hidden`, `data`; each format; filtered or not | `events.filtered.csv`, `events.export.jsonl`, `a.b.export.json`, `.hidden.export.tsv` … |
| `every list can be exported` | no filter; a filter with matches; one with none; no file | enabled, enabled, disabled, disabled; title and first line |
| `a stage is a filtered list` | a stage with an empty bar | `Export matching records`, `.filtered`, the count of the view; no `Where` |
| `the ending follows the format` | each format; another ending; a path typed by hand | the ending changes; a name without one of the five endings stays |
| old tests | titles; `the button waits for a match` enabled without a filter; `the format changes the extension` with four formats | pass |

`suggestedName(name, format, isFiltered)`; `contract.test.ts` calls it with `'jsonl', true`. The line for `Ctrl Enter` in `help.ts`.

## Task 2: `feat: add the query and its preview to the export dialog`

| Test | Input | Result |
|---|---|---|
| `a query is sent with its settings` | a query, `csv`, `Write null`, both switches; then all at the default | the fields of `export`; nothing that is at its default |
| `a table shows its switches` | the four formats, with and without a query | the table of UI reference 19 |
| `the value must be JSON` | `Write this value` with `abc`, `"abc"`, empty | the message and a disabled `Export`; sent as JSON text; disabled |
| `the preview follows the typing` | five keys within 300 ms; an answer that comes late | one request; the newest is shown |
| `a wrong query keeps the last preview` | an error in the answer | dimmed; no request; `Export` and `Download` disabled |
| `the preview says what it saw` | each `end`; a moved count; a new profile | the lines; one more request at most every 2 s; none when nothing moved |
| `a refusal of a query goes to the field` | `export` answers `query` with a span | the message at its place; the dialog stays |
| `starting from the fields` | no profile; no field of the record; fields; answers with, without and `null`; a key first; a late answer; a text that is there | as the plan; `insertText`, so the browser's undo works |
| `the draft stays` | text, `Cancel`, open; another file; after an export | the draft; its own; the query |
| `the sentence at the end` | records, skipped, failed, firstFailed | the wordings |
| `enter with a modifier exports` | `Ctrl Enter` in the field, in `Write to`; read only; disabled; with the list open | `Export`; `Download`; nothing |
| `closing takes everything along` | close while a preview runs and a list is open | `cancel`; no list, nothing painted later, no new request |
| `the notes` | `whole`; a table without a query, sample whole and not | the texts |
| `what comes from the file is only text` | a preview with `<img>` | one text node |

## Task 3: `feat: offer the queries that were used`

| Test | Input | Result |
|---|---|---|
| `the queries that were used` | none; three, one with a star; click; `Clear history` | the empty note; starred first; put into the field; the starred one stays |

## Task 4: the look

The dialog in the demo, both themes, 1,400, 900 and 380 px, four formats, by keyboard alone.

## Decisions left to the package

- **Widths from 480 to 640 px:** the dialog is 560 px (`.dialog.wide`, the width that UI reference 1 gives wide dialogs) and never wider than the window less 32 px. The labels stand beside the two selects and wrap under them when they do not fit; at 480 px and less always below.
- **Closing with a preview running:** the preview is stopped. `previewExport` is stopped only by a newer call, so the dialog makes one that fails before it asks: its `format` throws when it is read. A late answer is ignored in any case. Starting an export does the same.
- **The preview and the answer of the field:** a query that is neither answered nor too long to be checked is not previewed yet; the answer starts it. So no preview is asked for a query that is about to be called wrong.
- **A list without a filter** has no count of the view: the amount is the number of records found so far, and of broken ones only the rule is told.

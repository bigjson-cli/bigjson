# bigjson phase 2y, package f1b: task list

**Package:** "Package f1b: Queries in the requests of the demo server" of `2026-12-25-bigjson-phase-2y-queries.md`, with the lines for f1b in `2026-12-25-bigjson-phases-2y-2z-notes-for-later-packages.md`. Branch `claude/p2y-f1b-demo-requests`.

**Goal:** the demo server answers `export`, `export.preview` and `query.analyze` as the program does, and keeps the history of queries.

Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan. Before each commit, in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.

## Decisions

**Left to the package: how the places before the cursor are found in a text that cannot be read.** From the pieces of `lexer.ts` and a stack of open brackets, in one walk from the left. Each open bracket keeps what it is (the call of a step, a method or a function, a list, an object, a position, `( )`, `${`), the names that hold in it, and what is known of the value that ends directly before the next piece. The parser is not asked and not changed. Nothing calls itself, so 256 KiB of `(` are read too.

**Further ones**

- **What is known of a value** is exactly the list of the Queries reference, 15.2. `r.items[0]` and what is behind `.map(r => r.user)` are not in it: all methods and no member.
- **Where the reference is silent, the offers and the messages are those of package a2** (its task list has the reasons): the quote that is typed stays, and the offer brings the one that ends the text; `reduce(` gets `(x, y) => `; `Object.` and the like offer their functions and a pattern `test(s)`; values are filtered as all offers are; a message has at most 300 characters and signs for control characters. So all three offers on an empty text have the kind `query`, and that from the fields is known by its label.
- **A preview ends** at 20 outputs, 64 KiB, or 1,000 records with another one behind them: `limit`; after 2 seconds: `time`; else `all`. The clock is given by the caller (`DemoOptions.previewEnds`), so that a test turns it.
- **A record of which only the start is known** fails with a query and in a table, and counts in `failed`. So does one that the filter cannot test. Without a query both are as before.
- **A query that cannot be read is refused first**, then `missing`, then the target; a table without a query needs the profile, for which an export waits until all records are known.
- **The profile** of a container is that of `handlers/analyze.ts`: an object with up to 1,000 members has no fields.
- **A hint** in `parser.ts` has a distance of its own. That of `query.ts` counts UTF-16 units, belongs to conditions, and is the slow way for long names.

## Task 1: mend the language of the demo

Files: `src/demo/limits.ts`, `src/demo/queries/{lexer,parser,pattern,table,run}.ts`, `test/{demo-queries,limits}.test.ts`.

| Test (added) | Input | Result |
|---|---|---|
| `a slash behind a character that starts no token begins a pattern` | ``$.map(r => `${# /`/}`)`` | `Unexpected "#"`, 14 to 15 |
| `a name with a hyphen goes on through numbers` | `r.a-b-1.5`, `r.a-b-1e+5`, `r.a-b-2.5-c` | `r["a-b-1"]`, `r["a-b-1e"]`, `r["a-b-2"]` |
| `a hint counts characters` | `(ab𝒳, b) => ab`; `$.map(İr => r)` | `ab𝒳`; no hint |
| `a pattern has at most 8 KiB` | 8,192 bytes, one more, in `é`, with a wrong flag, as the seventeenth | read; `This regular expression is too large` before the flag; the number of patterns goes first |
| `the names of the columns have at most 4 MiB` | exactly 4 MiB in `é`, one byte more, together with the other two errors | read; `The names of these columns are too long`; the order number, length, doubled name |
| `a value for what is not there is JSON also without a query` | `missing: {value: "nul"}` without a query | `bad_request` |

Commit: `fix: read queries in the demo server as the program does`

## Task 2: analyse

Files: new `src/demo/queries/analysis.ts`, new `src/demo/handlers/query.ts`, `src/demo/server.ts`, new `test/demo-query-requests.test.ts`.

| Test | Input | Result |
|---|---|---|
| `an analysis has colours, columns and offers` | the examples of the reference, 15 | tokens, `columns`, `whole`, completions |
| `every place has its offers` (added) | each row of 15.1 | labels and `insert` in order |
| `what is known of a value` (added) | each form of 15.2, and what is not in it | the members, or all methods |
| `an offer can be taken` (added) | queries cut at every place, each offer put in | no new error before the place |
| `a query from the fields` (added) | 1, 3 and 4 fields; names that are no words; none; 1,001; names too long | the texts of 12.4; read again, the columns; the three errors |
| `whole records` (added) | the places of 14.3 | as in the program |
| `the error is that of the reader` (added) | all cases, with and without a table | as `parse` and `columnsOf`; 0 to 0 without a place; `null` for no query |
| `a text that is being typed is analysed` (added) | the cases cut at some places; 256 KiB of `(`; a long chain | an answer |
| `a newer analysis ends the older one` (added) | two at once; one of the filter bar beside them | `cancelled` once |

Commit: `feat: analyse queries in the demo server`

## Task 3: export and preview

Files: `src/demo/handlers/{export,cancel}.ts`, `src/demo/server.ts`, `test/{demo-query-requests,demo-filter}.test.ts`.

| Test | Input | Result |
|---|---|---|
| `a preview can be stopped` | `cancel` while a preview runs; after its answer | `cancelled`; no error |
| `a preview is the beginning of the export` | the three samples, all four formats | the same bytes; at most 20 outputs, 1,000 records |
| `an export counts its outputs` | a `flatMap`, a filter, the two broken lines | `records`, `skipped`, `failed` |
| `a query that does not parse is refused` | `export`, `export.preview` | `query` with the span |
| `a table without a query uses the fields` | `events` as CSV | the names of the fields of the record itself; `orders.json` at its root is refused with the sentence of the reference |
| `a preview ends at its limits` (added) | 20 outputs; 64 KiB; exactly 1,000 records and one more; none | `limit`, `limit` with `…`, `all`, `limit`, `all` |
| `a preview does not wait for ever` (added) | a rare match, the pass held; the clock is turned | `time` with what is there |
| `a newer preview ends the older one` (added) | two in one tab, one in another | `cancelled` once |
| `records that fail are counted` (added) | one without an end, one that is known in part | `failed`, `firstFailed` |

The test `an export with a query or as a table is refused for now` goes.

Commit: `feat: export with queries in the demo server`

## Task 4: the history

Files: `src/demo/limits.ts`, `src/demo/handlers/prefs.ts`, `src/demo/{server,sessions}.ts`, `test/{demo-query-requests,demo-filter,demo-panels,demo-sessions}.test.ts`.

| Test | Input | Result |
|---|---|---|
| `queries have a history` | as in d2: the same text as a filter and as a query, a star on one; 201 queries; 2 MiB; 256 KiB and one byte more | two lists, one star; the oldest go; the two messages |
| `neither history can be set as a whole` (added) | `history`, `queries` as keys | `bad_request` |
| `the queries are those of the session` (added, `demo-sessions`) | a new session, another one, a duplicate, none | the starred ones; its own; both; those of the user |
| `a place keeps its query` (added, `demo-sessions`) | `session.save` with `query` | it is there when the session is opened again |

The test `a history of queries is refused for now` goes.

Commit: `feat: keep a history of queries in the demo server`

## Task 5: as in the program

After the packages a2 and d2. Files: `src/demo/queries/analysis.ts`, `src/demo/handlers/prefs.ts`, `test/demo-query-requests.test.ts`.

| Test (added) | Input | Result |
|---|---|---|
| `the offers of the program`: the places, what is known, what is put in, what an offer says, the filter | the tables of `tests/queries_analysis.rs` in the core, on the same profile | the same |
| `a message fits the page` | a name of 200,000 letters, control characters | 299 characters; signs |
| `queries have a history` | `$`, a comment only | not kept, no error |

Commit: `fix: analyse queries in the demo server as the program does`

## At the end

The four checks in `web/`; the build of the program, `npm run contract` and `npm run e2e` with Chromium. Which cases the cases file still lacks, and the slow kind `url` in `evaluate.ts`, go into the report.

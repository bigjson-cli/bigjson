# Package j of phase 2y (joining): task list

Goal: the program, the demo server, a JavaScript engine and an independent reader agree; the page works with the
real program; each acceptance point has a result. The section "Package j: Joining" of the plan binds, with the
notes for later packages and those of the coordinator.

Two follow-ups are in review beside this package (pull requests 119 and 120). Their files are not touched here.
`main` is merged once, before the last checks.

## Task 0: the demo server does as the program

Faults between packages that the coordinator has named. Each is a commit of its own.

**0.1 Steps of a query.** Files: `web/src/demo/queries/{values,run,table}.ts`, `web/test/demo-queries.test.ts`,
`web/contract/queries.test.ts`.

| Test | Input | Result |
|---|---|---|
| `every operation costs what it costs in the program` (`demo-queries`) | the table `OPERATIONS` of `crates/bigjson-core/src/query/run/tests.rs`, on the record of that test | the same steps. Not for patterns, `JSON.parse`, `Number` of a text and the formats of `is`: reference 14.1 lets the demo count these in another way, and it counts at least the least of the table |
| `a record breaks the limit of work in both at once` (`contract`) | for each of some 20 operations, records that need a little more each time, around the limit | the same `failed` and the same `firstFailed` |

**0.2 A record that is too large to test.** Files: `web/src/demo/handlers/export.ts`,
`web/test/demo-query-requests.test.ts`. With a filter, without a query: counted in `failed`, and the first one is
named, as the program does after pull request 119.

**0.3 Documents whose top is an object.** Files: `web/src/demo/{containers,profile}.ts`,
`web/src/demo/handlers/{export,query}.ts`, their tests, `web/contract/queries.test.ts`.

| Test | Input | Result |
|---|---|---|
| `a document whose top is an object is equal` | the top of `orders.json`: tables without a query, `$key`, the long list as one record, through `export`, `export.preview` and `query.analyze` | equal numbers, text, columns, labels |

## Task 1: four that must agree

`web/contract/queries.test.ts`, with the tests of the plan by their names:

`the program and the demo write the same`, `the program writes what JavaScript makes`, `new random queries agree`,
`an analysis of a query is equal`, `a preview is equal`, `tables are read back`, `a name of an export is equal`,
`the history of queries is equal`.

## Task 2: end to end

`web/e2e/queries.spec.ts`: `writes a query with completion`, `exports a table for a spreadsheet`,
`shows where a query is wrong`, `keeps queries in a session`, `stops an export with a query`,
`is used by keyboard alone`, `fits a narrow window`; `web/e2e/safety.spec.ts`: `names in a preview are text`;
`web/e2e/keys.spec.ts`: `Ctrl Enter`. Inputs and results are those of the plan.

Small faults of the page, test first, each its own commit: `forgetRefusal` and `showControls()` in `web/src/bulk.ts` have parts without a test; the scroller test that runs near
its limit; "Start from the fields" is found by its label; the comments on `failed` in
`crates/bigjson/src/protocol/changes.rs`, with `cargo protocol-types`, after `main` was merged.

## Task 3: ten gigabytes

By hand, not a test: the times and the memory of `bigjson export` on 1, 5 and 10 GB, one file and one output at a
time, each deleted at once.

## Task 4: README

`bigjson export` with five examples, the language in 20 lines, what differs from JavaScript, the guard, a table
without a query, and what the command does today in the cases that wait for the owner.

## Decisions

- The outputs of the demo server are compared through `write` of `web/src/demo/queries/run.ts`, on the records of the
  very file that the program reads: the demo server itself writes nothing, and its records have other blanks behind
  them. Its numbers are compared through its requests.
- The reader of CSV is `csv` of Python, started with `python3 -I`. For TSV, whose escapes no reader of the standard
  library knows, the reader is written in the test.
- The steps of the demo are checked against the table of the core, which holds each of them to its exact number: who
  changes a charge there sees at once that the demo has to follow.
- The preview still shows nothing for "For Excel": the mark cannot be seen, and a sentence about it would be a new one
  that the UI reference does not have.
- `every operation costs what it costs in the program` leaves out patterns altogether: the engine of the browser can take
  for ever for one that the program does at once.
- `a record breaks the limit of work in both at once` puts an operation that takes few steps beside one that takes many:
  so there are some 1,000 rounds, and one KiB that is not counted still shows.
- The demo knows `$key` in filters, too, and the fields of a document with an object at its top for the filter bar: the
  program does both, and a view of such a document cannot be compared without them.

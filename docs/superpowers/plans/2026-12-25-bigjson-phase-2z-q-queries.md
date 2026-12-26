# bigjson phase 2z, package q: task list

**Package:** "Package q: Queries on a stage" of `2026-12-25-bigjson-phase-2z-stages.md`. Branch `claude/p2z-q-queries`.

**Goal:** an export with a query, its preview and its formats start from the records of the stage on the screen (design
spec, sections 8b and 11a: "`$` is the stage").

**Files:** new `web/e2e/stages-queries.spec.ts`, this file. No code of the product: what a test shows there goes into the
report, and the test is marked with `test.fixme`.

## Decisions

The section of the plan leaves no decision to the package. These were open all the same:

- **The input is written by the tests.** The plan names `service == "pay"`, and `cargo xtask gen` has no such service and
  only two broken lines in 2,000. The file has 3,000 lines, always the same ones: four services, four levels, and broken
  lines of three kinds, one of which has the word `timeout` in its text. All records of `pay` stand behind the first
  1,000, which is as far as a preview looks: so a preview of the wrong view shows nothing.
- **What must come out** is worked out from the lines of the file: each line is tested against the links of the chain one
  by one, each link being true, false or unknown. The count of the page is compared with it, too.
- **"`skipped`"** is read where the user reads it: in the sentence after the export and in the line below the preview.
- **The command line** gets the text that the page has put on the clipboard and the query as the page has it in its field,
  and has a data folder of its own.
- **The clipboard** is one that keeps what it is given, as in `stages.spec.ts`: WebKit lets no test read the real one. The
  helpers of that file are not exported, and the map gives this package one file, so the few that are needed stand here
  again.

## Task 1: the table of the plan

| Test | Steps | Result |
|---|---|---|
| `a query starts from the stage` | stages `level == "error"`, `service == "pay"`; export `$.map(r => ({service: r.service, level: r.level}))` as JSONL | as many lines as the count, all `pay` and `error` |
| `the preview is that of the stage` | the same in the dialog, with the number of the record | 20 outputs of the stage, which are the first lines of the file |
| `a rest has broken records that a query leaves out` | the rest of `level == "info"`, in it `"timeout"` and its rest | without a query the broken lines are written; with one, `skipped` is the number of broken ones, in the preview and at the end |
| `the copied chain gives the same from the command line` | "Copy as one filter" of a chain with two rests, then `bigjson export --filter <text> --query <text>`, as JSONL and as CSV | the same bytes as the page wrote |

## Task 2: what the goal says beside the table

| Test | Steps | Result |
|---|---|---|
| `every format starts from the stage` | away from the stage and back; it as JSON, CSV and TSV to a path, and as a download | the outputs of the stage in each |
| `a query goes from stage to stage` | export in a stage; then its parent; then a filter in the bar; then the stage again | the query is still in the field, as spec 11a says of a list; its preview and its file are those of what is on the screen |
| `a query starts from the stage of a list inside a file` | `orders` of a document, a stage and its rest, a query; the copy with `--in orders` | the orders of the stage, the same bytes from the command line |

Commit for both: `test: export with a query from a stage`

## That the tests can fail

The product is built with one fault at a time, outside of the repository, and the tests run against it:

| Fault | Tests that must fail |
|---|---|
| a view keeps only the last link above the bar | those that open a stage by its chain: all but the first two, for which "Next stage" keeps the view of the bar |
| the export and the preview take every record | all |
| only the preview takes every record | those that look at the preview |
| the rest is the `not` of the language | those with broken lines in a rest |
| the copy as one filter forgets the broken records | that of the command line |

## Load

The file runs 5 times, twice of them beside four busy loops. No test takes more than half of its 90 seconds.

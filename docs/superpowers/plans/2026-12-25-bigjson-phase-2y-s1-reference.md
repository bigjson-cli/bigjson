# bigjson phase 2y, package s1: task list

**Package:** "Package s1: Queries reference and cases" of `2026-12-25-bigjson-phase-2y-queries.md`. Branch `claude/p2y-s1-reference`.

**Goal:** the language of queries stands in a reference of its own, with a cases file that both implementations load.

Tests marked "added" are not in the phase plan.

Checks before each commit: for Rust `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; in `web/` `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.

## Decisions left to the package

The plan leaves the examples to this package.

- **Examples of the reference** are cases too for the overview and the design document. The tables of examples in the sections repeat what the cases say, on small records of their own; a throwaway checker, which is not in the repository, compares each with the rules.
- **How a case names a difference:** its note holds `difference N`, where N is the number of the row in the table of the reference, 16. A test reads the numbers of the rows from the reference itself.
- **Order of the file:** as the table of the phase plan, "Task 3". The one very long case, a query above 256 KiB, is the last line.

## Task 1: the reference

File: new `docs/superpowers/specs/2026-12-25-bigjson-queries-reference.md`, with the 17 sections of the phase plan. Every rule of L1 to L15 stands in it. Where a rule of the plan needs one more word before two implementations can agree on it, the literal reading is written down and the report names it.

No test of its own: the tests of task 3 read its tables.

Commit: `docs: add the Queries reference`

## Task 2: the UI reference

File: `docs/superpowers/specs/2026-12-23-bigjson-ui-reference.md`: section 19 "Export with a query" at the end, the line `Export` in section 7 points to it, the line "Contents" names it. It says itself that it goes before the condition in section 3. Section 20 stays free for phase 2z.

Commit: `docs: describe the export dialog in the UI reference`

## Task 3: the cases

Files: new `docs/superpowers/specs/2026-12-25-bigjson-queries-cases.json` and its copy `crates/bigjson-core/tests/queries/cases.json`, new `crates/bigjson-core/tests/queries_files.rs`, new `web/test/queries/{cases,engine}.ts`, new `web/test/query-files.test.ts`, `.github/workflows/ci.yml`.

The tests are written first and fail without the file.

| Test (`crates/bigjson-core/tests/queries_files.rs`) | Input | Result |
|---|---|---|
| `the_copy_of_the_query_cases_is_the_same` | both files | equal, byte for byte |
| `every_query_case_has_the_fields_of_the_reference` | each case | only the fields of the reference, 17, each of its type; `expect` or `error`, never both; places inside the text; a case for JavaScript is JSONL with the defaults |
| `the_number_of_query_cases_is_that_of_the_reference` | the kinds of cases, and the table in the reference, 17 | equal |

| Test (`web/test/query-files.test.ts`) | Input | Result |
|---|---|---|
| `every case for JavaScript gives its result there` | all with `js: true`, through `runInEngine` | equal; at least 180 cases |
| `the other cases say why` | each with `js: false` and without `error` that runs in Node | another result there, or its note names a row of the table of differences |
| `no case for JavaScript names a difference` (added) | each with `js: true` | its note names no row |
| `every difference has a case` | the rows of the table in the reference, 16 | each is named by at least one note, and no note names a row that is not there |

The numbers of cases are at least those of the table in the phase plan. Each expected result is written from the rules, and then

1. Node answers for all with `js: true`;
2. fresh readers, who get the reference and the cases without their results, work out every result by themselves;
3. every difference is looked at, and the report says what it was.

Commit: `test: add the cases of the query language`

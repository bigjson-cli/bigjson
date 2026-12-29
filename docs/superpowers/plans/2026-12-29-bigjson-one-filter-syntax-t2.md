# One filter syntax: package t2 (conditions inside of a query, in the demo)

Plan: [one filter syntax](2026-12-29-bigjson-one-filter-syntax.md), sections 2.2, 2.3 and 6. Design: D 3 and D 4.

## Tasks

- [x] 1. `lexer.ts`: a condition is one piece, cut by `cut`; its colours; its patterns by the rules of a query; the leftmost bad token; the old form.
- [x] 2. `parser.ts`, `table.ts`: `filter`, `some`, `every`, `find` hold a condition; the names around it; one level for the call.
- [x] 3. `run.ts`: a condition in a step and in a method; what is not there in `==` and `!=`.
- [x] 4. `analysis.ts`: `whole`, what is known behind a condition, the offers inside of one.
- [x] 5. `web/test/queries/generate.ts`: conditions as trees with two writers; `generated.json` anew.
- [x] 6. Random conditions: the filter, the step and the method agree.
- [x] 7. The new messages of package r1, and the cases of package ref, when they arrive.

## Decisions

- In a query a pattern of a condition is read by `queries/pattern.ts`, as every other pattern there: the limits and messages of Queries hold, and it finds what the crate finds. The filter bar of the demo keeps the patterns of the browser (difference 11 of `query.ts`).
- A value goes into a condition as JSON. That of the record and of a name is read once for all items of a list.
- The generated conditions run in Node on one record at a time, so that `$record`, `$line`, `$bytes` and `$raw` can be judged too. The file keeps 40 records and 400 queries.
- The JavaScript of a condition calls small helpers, written from the Conditions reference, in `web/test/queries/helpers.ts`. The check gives the same helpers a way to refuse what the program and JavaScript do otherwise, such as numbers from 2^53 on.

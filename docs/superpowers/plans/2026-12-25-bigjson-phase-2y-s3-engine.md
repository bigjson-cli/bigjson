# bigjson phase 2y, package s3: task list

**Package:** "Package s3: Outputs of a JavaScript engine" of `2026-12-25-bigjson-phase-2y-queries.md`. Branch `claude/p2y-s3-engine`.

**Goal:** 400 queries and what Node makes of them lie in the repository, so that both implementations can be compared with a JavaScript engine and not only with each other.

Work is test-first. Tests marked "added" are not in the phase plan. Before each commit, in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.

Files: new `web/test/queries/engine.ts` (the bytes of "Seams"), new `web/test/queries/generate.ts`, new `web/test/query-generated.test.ts`, new `crates/bigjson-core/tests/queries/generated.json`.

## Decisions

**Left to the package**

- **How the random queries are typed.** Each expression is made for a type: whole number, number, text, truth value, `null`, list of a type, object with known names, object with unknown names. The generator knows the type of each field of the records and of each name of a function, and takes only what gives the wanted type. What can be missing is a mark beside the type; such a value is followed by `??`, or stands where a missing value is allowed.
- **The names of the fields.** `id`, `qty`, `delta`, `big` (whole numbers), `price`, `rate` (fractions, also `1e-7`), `active`, `deleted`, `none` (always `null`), `name`, `city`, `text` (escapes, other scripts), `code`, `count` (the text of a number), `json` (the text of a JSON value), `ts`, `user-agent`, `größe`, `tags`, `scores`, `items`, `user`, `counts`, and `note`, `rank`, `extra`, which are only sometimes there.
- **The command that writes the file** is `node test/queries/generate.ts` in `web/`. Node takes the types away by itself.

**Further ones**

- **Types alone are not enough.** They cannot tell that a sum is above 2^53, that a list is empty, or that a text ends in a sigma. So each query, those written by hand too, is also run by a check in `generate.ts`: it reads the query with the parser that Vite brings, takes only what the grammar of L2 has, works it out on each record, and says where a row of L13 begins, or L7 and L8 leave something open. A query with such a place is made again, as one for which Node throws. The check is no third implementation: it does what JavaScript does, and refuses whatever could be something else.
- **What the check gives is compared with what the engine gives.** Otherwise the check could look at another query than Node runs.
- **A part counts when it was worked out**, and not when it only stands in the text. To reach each part, each random query is made for one of them.
- **Random queries give at least two different lines and at most 6,000 bytes**, so that each one tests something and the file stays small.
- **The records in the file are texts**, as in the cases (L14), because that is what the engine and both implementations get.
- **The numbers stay below 2^53, small fractions such as `1e-7` are in.** The pitfall of the plan also names `1e21`; L15 and two named tests exclude it. The coordinator was asked and agrees; `1e21` becomes a case of s1.

## Task 1: the generator

Files: `web/test/queries/{engine,generate}.ts`, `web/test/query-generated.test.ts`.

| Test | Input | Result |
|---|---|---|
| `the generator uses every part of the language` | the 400 queries, their literals blanked | each operator, method and function of L5 to L8 in at least 5 of them, except `is`, `$line`, `$key`, `$bytes` |
| `a seed gives the same queries` | one seed twice, another one | equal; different |
| `the queries have no difference in them` | the text of each query | none of the words `__proto__`, `constructor`, `toString`; no literal above 2^53; no character above U+FFFF; the check finds nothing |
| `the check finds each difference from JavaScript` (added) | for each row of L13 at least one query with a record | the check names a difference |
| `the check refuses what the grammar does not have` (added) | statements, `{[x]: 1}`, `a < b < c`, a wrong number of arguments, a pattern without `.test`, … | the check refuses it |
| `the records are of known types` (added) | the records of several seeds | 40; three names only sometimes there, the others always |
| `the queries written by hand fit the records of every seed` (added) | several seeds | the first 40 are the same, and none is refused |

Commit: `test: generate queries for a JavaScript engine`

## Task 2: the file

Files: `crates/bigjson-core/tests/queries/generated.json`, `web/test/query-generated.test.ts`.

| Test | Input | Result |
|---|---|---|
| `the generated outputs are those of the engine` | the file, made anew in memory | equal, byte for byte |
| `no generated output rests on a difference` | records and outputs | no number with a fraction that is written otherwise in the records, none above 2^53, no name twice, no character above U+FFFF, no output `null` where a calculation could have given `NaN` (looked for in the values of the engine itself) |

Commit: `test: add outputs of a JavaScript engine for generated queries`

## Task 3: the reading

A fresh agent gets L3 to L9 and 100 of the queries with their outputs, and one question: does any rule give something else than the file says? Each find is mended in the generator or in the check, and not in the query alone.

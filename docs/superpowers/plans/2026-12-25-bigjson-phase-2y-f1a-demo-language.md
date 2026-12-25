# bigjson phase 2y, package f1a: task list

**Package:** "Package f1a: The language in the demo server" of `2026-12-25-bigjson-phase-2y-queries.md`. Branch `claude/p2y-f1a-demo-language`.

**Goal:** the language runs in TypeScript, and gives the same outputs, errors and columns as the program, from the same cases.

Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan. Before each commit, in `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.

Files, all in `web/`: new `src/demo/queries/{lexer,parser,number,values,run,table}.ts`, `src/demo/query.ts` (`hint` is exported, nothing else), new `test/demo-queries.test.ts`.

## Decisions

**Left to the package**

- **The shape of the tree.** The nodes of "The tree" in "Seams", as a union of objects with a `type`. `a + b - c`, `&&`, `||`, `??` and `r.a[0].trim()` are lists. A function has the place of its first name among the names that hold there, so a name is one place in one array while a query runs. Parentheses leave no node.
- **Steps of work are counted for the same parts as in Rust**, with two differences: the length of a text is taken in UTF-16 units and not in bytes, and a search with a pattern counts one for each KiB.

**Further ones**

- **What `lexer.ts` gives.** `read` gives the pieces of a text and the first thing that cannot be read. It goes on behind that, also inside of a template that is never closed: a text that is being typed has one, and package f1b looks for the place of the cursor there. `tokensOf` gives the tokens for the colours, in which such a template is one error.
- **The leftmost start decides** between two things that cannot be read. So `"a\qb` is `Missing closing quote`, and an open template wins over everything in it.
- **A list or an object knows whether it is written so in the record.** Then it is handed on as that text, and otherwise written anew. A method sees no difference.
- **The JSON of a made value is worked out once.** The same list can stand in a value 2^40 times (`[a, a]`, again and again). Each list keeps its text and its size while a record is written, so the limit is met after 25 levels and not after 64 MiB of pieces.
- **`write` is made of `openExport`**, which gives the texts of one record at a time. The preview of package f1b needs it.
- **The kinds `date`, `date-time` and `ipv4` are not those of `evaluate.ts`**: these are the kinds of the preview, and queries have those of the product (Conditions reference, 14.7 and 14.8).
- **Patterns** are read by a reader of their own, `src/demo/queries/pattern.ts`, as the crate `regex` reads them, and written anew for the browser (after the review; the map does not name this file). What cannot be the same is "not valid"; the list stands at `readPattern`.

## Task 1: read

Files: `src/demo/queries/{lexer,parser,table}.ts`, `src/demo/query.ts`, `test/demo-queries.test.ts`.

| Test | Input | Result |
|---|---|---|
| `every error case has its message and its place` | all cases with `error` | the message, `start`, `end` |
| `every other case is read` | all cases without `error` | a tree, or no query |
| `the columns of the cases` | all cases with `columns` | the names |
| `a long chain is flat` | 10,000 links of `+`, `&&`, `??`, `.a` and `.trim()` | read, asked for its columns, and run (task 2) |
| `tokens have their colours` (added) | one text for each row of the table in 2.2 of the reference | the kinds |
| `a text that is being typed has tokens` (added) | each beginning of some queries | in order, without overlap; an open template is one error |
| `errors that the cases do not have` (added) | the order of 11.1, the rows of section 11 without a case | the message and the place |
| `patterns are read as the program reads them` (added) | `\-`, the flag `x`, `(?P<a>…)`, look-around in a class | found, or the message |

Commit: `feat: read queries in the demo server`

## Task 2: run and write

Files: `src/demo/queries/{number,values,run,table}.ts`, `test/demo-queries.test.ts`.

| Test | Input | Result |
|---|---|---|
| `every case gives its result` | all cases without `error` | `text`, `skipped`, `failed` |
| `the generated outputs are given` | `generated.json` | equal, byte for byte |
| `the examples of the reference are given` (added) | the tables of 4.3, 5, 6.3, 7, 8.2 and 9.1, read from the reference | the column "Gives" |
| `whole numbers are exact` | the borders of 64 bits | as the reference |
| `a query that never ends is stopped` | the cases of the limits | `failed`, under a second each |
| `an export names the first record that failed` (added) | a record that fails, in the middle | `firstFailed` is its number |
| `the name of a record is there` (added) | a record with a key | `$key` |
| `a query that cannot be read is refused` (added) | `write` with an error | a `QueryError` with `code: 'query'` and the place |
| `a record above 64 MiB fails` (added) | one record of that size | `failed` |
| `deep records are handed on and compared` (added) | 100,000 lists around each other in the file | written as they are; equal to themselves |

Commit: `feat: run queries in the demo server`

## Task 3: after the review

Files: `src/demo/queries/`, new `src/demo/queries/pattern.ts`, `test/demo-queries.test.ts`. `main` was merged for the repaired reference and its 917 cases, as the coordinator said.

| Test | Input | Result |
|---|---|---|
| `what grows without an end is stopped` | one test for each query | `failed`, by the steps |
| `only what is looked at takes steps` | `find`, `some`, `every`, `includes` for each of 4,000 items | `4000` |
| `many different items are unique` | 20,000 objects | `true`; with one twice `false` |
| `work is not done again and again` | long numbers, `$bytes`, characters by their place | the result |
| `texts are ordered by their characters` | texts that differ at their end | in order |
| `a search without room fails for its record alone` | `/^(a\|b)*$/` on 10 million characters | `failed`; the next record is there |
| `many names are read at once` | a function with 30,000 names | the message |
| `patterns`: three tests | what the crate refuses; searches where the browser alone differs; what cannot be the same | as the crate, tried out with it |

Commit: `fix: bound the work of queries and read patterns as the program does in the demo server`

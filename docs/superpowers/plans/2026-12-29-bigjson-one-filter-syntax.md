# bigjson: one filter syntax (plan)

Date: 2026-12-29. The design is [2026-12-29-bigjson-one-filter-syntax-design.md](../specs/2026-12-29-bigjson-one-filter-syntax-design.md), approved by the owner; "D" and a number below is a section of it. The [rules for sessions](2026-12-29-bigjson-rules-for-sessions.md) hold for every package. Release 0.2 waits for this.

## 1. Packages

| Id | What | Model | Begins when | Files |
|---|---|---|---|---|
| `ref` | both references and both files of cases | Opus | at once | `docs/superpowers/specs/` |
| `r1` | what Conditions learn, in the program | Opus | at once | `crates/bigjson-core/src/cond.rs`, `src/cond/`, `crates/bigjson-text/texts/{filters,queries}.toml`, the users of `cond` where a match has a new arm |
| `r2` | conditions inside of a query, in the program | Opus | `r1` has pushed its seam | `crates/bigjson-core/src/query.rs`, `src/query/`, `tests/queries*.rs` |
| `t1` | what Conditions learn, in the demo | Sonnet | at once | `web/src/demo/{query,evaluate}.ts` and their tests |
| `t2` | conditions inside of a query, in the demo | Opus | `t1` has pushed its seam | `web/src/demo/queries/`, its tests, `web/test/queries/` |
| `page` | the texts of page, terminal and README | Sonnet | `ref`, and the two packages that change the README for the release | `README.md`, `npm/launcher/README.md`, texts with an example of a query, the help dialog, end-to-end tests |
| `join` | everything together: the shared cases, random conditions, speed, fuzzing | Opus | all others are joined | tests, benches, `fuzz/` |

**Branches.** All packages meet on `claude/one-syntax`, which starts from `main`. Each package starts from it and pushes `claude/syn-<id>`; the coordinator joins them there. `main` gets the whole at the end, in one pull request, so that it is whole at every moment. So "merge `origin/main` before the push" means `origin/claude/one-syntax` in this plan.

**What may be red meanwhile.** The cases of `ref` ask for more than one package has built. A package names in its report the cases that wait for another one; every other test passes. After `join` none waits.

**Reviews.** Two on Opus, before the pull request to `main`: one for `r1`, `r2` and the Rust part of `join`; one for `t1`, `t2`, `page` and the rest. `ref` is read by both.

## 2. The seams

### 2.1 In the program (`r1`, its first push, for `r2`)

`query` has to be able to cut the text of a condition, to read it, and to test one value with it. The form is that of `r1`; what it must give:

1. **Cut:** from a place in the text up to the `)` that closes the call, or to the end of the text: the tokens for the colours, the place of the `)`, and the first token that cannot be read, apart from the errors of the grammar. The reader of the query needs that to find the leftmost bad token of the whole text (D 3.2).
2. **Read:** those tokens, with the names of the functions around the condition, the innermost first, and whether it belongs to a step or to a method (`$index`). It gives the condition, which of the names it uses, and what it reads of the record (`$line`, a name alone). Places count from the start of the query, in UTF-16 units.
3. **Test:** a condition on a value (`Val`, or missing) with its position, the values of the names, the record of the file (`Subject`), and a `Watch` whose units the caller counts. Whether text search looks at the record or at the item is said by the caller (D 3.3).

A path of the tree gets a beginning: the item, the record, a name, or the result of `json`. `r1` builds that once for all four. In the first push the new functions can still be missing; the seam, its tests, and the new texts of both references are in it.

### 2.2 In the demo (`t1`, its first push, for `t2`)

The same three, in the words of TypeScript: `query.ts` cuts and reads from a place on, `evaluate.ts` tests a value with its position, the names and the record.

### 2.3 Texts

`r1` puts the new messages of both references into the catalogue with its seam, those for queries too, so that nobody writes one twice. `t1`, `r2` and `t2` take them from there: they join `claude/syn-r1` when the coordinator says that it is pushed. The words are those of the design. If the dictionary refuses one, the rules for sessions say what to do.

## 3. `ref`

1. **Conditions reference:** D 2 goes to its places (2.2, 2.7, 3, 7, 8, 12, 13, 14), as product rules, with a line for each in the table of section 15. Appendix 16.1: what an object can now say (`propertyNames`, `patternProperties` and `additionalProperties` with `all(…)` and `$name`), and what it still cannot.
2. **Queries reference:** D 3 goes to its places (1, 2, 3, 6, 8, 11, 14, 15, 16). Every example with `r => …` in `filter`, `some`, `every` and `find` is written anew. Section 6.2 becomes the rule of D 3.1. Section 16, row 1, says that these four take a condition, and no function; row 2 has the rule of D 3.4.
3. **Design document, 11a:** the decision "Beside the filter bar" and the example at its beginning; the note that the owner changed it on 2026-12-29.
4. **Conditions cases:** new ones, at least 5 for each heading of D 2, borders and errors among them, each worked out by hand from the rules. The one old case that rests on "an object is no array" stays right or is changed with a note.
5. **Queries cases:** the 61 with an arrow in these places are written anew (D 4, point 6); new ones for each row of D 3.1 to 3.5: names around, hidden names, `.r`, a keyword as a name, positions, made values, values that are not there, text search before and behind a `map`, a table behind a filter, every error of 3.2 with its place, the leftmost of two bad tokens.
6. D 4 becomes a part of section 17 of both references, with the exact rule for the place of an error and for what is left out.
7. Where the design says two things, or nothing, about a point: decide in its spirit, mark the line **[filled in]**, and list it in the report.

**Done when:** both files load in the tests that exist; the old cases that did not change pass; a list in the report names each case that waits, by package.

## 4. `r1`

1. The seam (2.1), pushed first: `r1 SEAM <hash>` to the coordinator.
2. The reader: `$record`, `$index`, `$name`, `.[…]`, the four functions, steps behind `json(…)`; errors, hints, the depth of 200 as before.
3. The test of a record: objects in `any`, `all`, `count`, `sum`; `sum` by the rules of `+`, exact in 64 bits, over a fan; `number`, `text`, `json` with the `Watch`, so that a record of 64 MiB with a text of JSON inside can be stopped, and memory stays below the limits of today: the text of one value and no second record beside it for each level.
4. **What looks at a condition without testing it:** `needs`, `facts`, `columns`, `figures`, `chain`, `outside`, `stand_in`, the highlights, and in the program `files/indexes.rs`, `files/guess.rs` and the like. Each new node is thought through in each of them. `any(items, owner == $record.user)` must read `user` of the record, and no answer may come from an index that cannot know it. The report has a table: file, new form, what happens, the test.
5. The slow evaluator `cond/plain.rs` learns the new forms from the reference and not from the code, and the generator makes them.
6. Completion and colours (D 2.7).

**Done when:** the cases of Conditions pass; the random tests pass with 20 times the usual count once; the benches `cond`, `columns` and `stages` are within 2 % of the start commit for every filter that uses nothing new; `any(items, owner == $record.user)` is at most 1.5 times as slow as `any(items, owner == "x")`; every guard has its test.

## 5. `r2`

1. The cut (`lexer.rs`) and the reader (`parser.rs`, `tree.rs`) by D 3.1 and 3.2. The old form and its message. The leftmost bad token of query and conditions together.
2. The run (`run/`): a condition in a step and in a method. A value of the file goes in as it is; a made value is written as JSON once, counted as made text, and dropped afterwards. The names around only when the condition uses them.
3. `==` and `!=` (D 3.4).
4. `whole`, `needs_number`, the limits (D 3.5).
5. The analysis: structure, colours, what is known, completion (D 3.6).
6. The columns of a table behind and in front of a filter stay as they are.

**Done when:** the cases of Queries pass; the random tests of queries pass, among them D 4, point 4; `$.filter(level == "error" and latency_ms > 500)` over the file of the benches is not slower than the old form with `r => …` on the start commit; no text of 256 KiB takes longer to read than today, measured with 60,000 brackets and with 10,000 filters behind each other.

## 6. `t1` and `t2`

As `r1` and `r2`, in the demo, with the same cases. Besides:

- `t1`: the demo finds what `web/src/demo/passes.ts`, `fieldindexes.ts`, `overlay.ts` and `stages.ts` need to know of a condition; each new form is thought through there as in 4.4.
- `t2`: the generator of `web/test/queries/generate.ts` makes conditions in the four places and writes each a second time as JavaScript for Node (D 4, point 5). `generated.json` is made anew, with at least 200 queries that hold a condition, and at least five with each new form that Node can judge. The two texts of a condition are made from one tree and never from each other.

## 7. `page`

- Every text and every document that shows a query with `filter(r => …)`: README, the page of the launcher, `--help`, the example in the query field, the help dialog. `cargo texts`, and the style guide.
- README: the filter is explained once, with the new abilities, and the query part refers to it. What a condition cannot say stands there with the way around it (D 5).
- The query field: completion and colours inside of a condition, tried in Chromium in both themes; end-to-end tests: one filter typed into the bar and into `$.filter(…)` of an export writes the same records; the message for the old form; completion of a field, an operator and a value inside of `$.filter(`.

## 8. `join`

1. The shared run of D 4, points 1 to 3, in both engines, and random conditions, point 4, in both.
2. Program against demo: the contract tests send the same queries and conditions with the new forms, completion included.
3. The fuzz targets `conditions`, `queries` and `query_run` know the new words; ten minutes each on this machine without a finding.
4. Speed: the goals of sections 4 and 5 once more on the joined tree, and the export of 1 million records with and without a filter against `main`.
5. `docs/HANDOFF.md`, and the line in the design document that this is built.

**Done when:** no case waits, all checks of the rules pass, and the report has the numbers.

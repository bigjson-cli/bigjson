# bigjson phase 4, package a2: Checking a record — Task list

**Goal:** `Schema::check` and `Schema::explain` say what the [Schema reference](../specs/2026-12-26-bigjson-schema-reference.md) says, for any schema and any record, in bounded time and memory.

**Plan:** "Package a2" in the [plan of phase 4](2026-12-26-bigjson-phase-4-schema.md). The package is taken forward: it starts from `claude/p4-a1-reading`, and is not merged before the release. Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit.

## Files

| File | What it is |
|---|---|
| core `src/schema/check.rs` | One record against the tree of a1 |
| core `src/schema/check/marks.rs` | What schemas have looked at, for `unevaluated…` |
| core `src/schema/check/found.rs` | What is noted of a violation: its kind, its path, its message |
| core `src/schema/check/tests.rs` | What can only be seen from inside: steps, asked signals, the kept room |
| core `src/schema/kinds.rs` | `KindTable`, as a1 left it, with the test with 8 threads |
| core `src/schema.rs` | The allowances for dead code go |
| core `src/cond.rs`, `src/cond/watch.rs` | `is_unique(array, watch)` and `Watch::units_left()`, nothing else |
| core `src/limits.rs` | The constants of the seam "Limits" that are used here, word for word, and the one for a `regex` |
| core `tests/{schema,schema_property,schema_limits}.rs`, `benches/schema.rs` | The tests from outside, and the speed |
| `bigjson-text/texts/schema_reasons.toml`, `units.toml` and what `cargo texts` writes | The messages of section 8 |
| the root `Cargo.toml`, core `Cargo.toml`, `Cargo.lock` | `jsonschema` 0.67.0, for tests alone |

## Decisions

**Left to the package: whether a node that a record has asked about already is remembered.** No. Its answer depends on the resources on the way (`$dynamicRef`), and a table for each record costs every record something, to help only schemas that multiply. The limit of steps stops those.

**Further ones**

- **A check ends at once when it is over a limit.** Every function that asks gives back `Result<bool, Stop>`. So nothing goes on with an answer that is no answer.
- **What was looked at is noted while the record is checked**, for `unevaluatedItems` and `unevaluatedProperties`, and taken back when a joined schema does not fit. The trial asked all joined schemas once more afterwards: with `allOf` inside `allOf`, each with such a keyword, that doubles the work at each level.
- **`uniqueItems` counts its 20 steps for each item before it begins**, and beside them each KiB of the list. An array that is too long takes no table then.
- **A text that is gone through is at least one step**, also a name. The reference says "1 KiB of text". With parts rounded down, 100,000 schemas could go through an object with a million short names and count nothing.
- **Three walks that the reference does not count** are counted thinly, because a schema can repeat them without end: the items of an array that are counted for `minItems` and `maxItems` (one step for 8), the resources that a `$dynamicRef` goes through (one step for 8), and the values of a schema that are compared inside `enum` and `const` (one each).
- **A format counts by what it takes**, beside the text itself: a step for 64 bytes. The four formats of addresses ask `is_match` first, which made them 25 times as fast.
- **Searches have an allowance of their own**, 100,000,000 units for each record (review, M1 and M2). The first 65,536 units are counted by the most that a search can take, and `regex` does them. Behind that the work is counted as it is done, in an automaton that is emptied before the first search of each record. So the same record takes the same each time. Filters search as before.
- **A record above 64 MiB is untested here too**, though who calls does not hand one over.
- **The room of a record is kept by the thread** when it had at most 16,384 values, which is less than 1 MiB.

## Task 1: the cases

- [x] Texts: `schema_reasons.toml`, the units
- [x] `every_case_of_the_reference`, `a_schema_is_used_by_many_threads`, `no_more_violations_than_asked_for`
- [x] added: more cases of `$dynamicRef`, written by hand from section 3.5 of the reference
- [x] The check; commit `feat: check a record against a schema`

## Task 2: against another opinion

- [x] `random_schemas_agree_with_the_oracle`, `random_schemas_refuse_alike`
- [x] `kinds_do_not_depend_on_most`, `a_check_is_the_same_on_any_spacing`
- [x] Once by hand with 100,000 schemas; each difference explained by the reference
- [x] Commit `test: compare the schema check with another program`

## Task 3: the limits

- [x] The tests of the plan's table, and one for the format `regex`
- [x] added: `a_step_is_what_the_reference_says`, `every_keyword_can_be_nested`, `work_that_is_given_up_says_nothing`, `formats_are_counted_by_what_they_take`, `walks_are_counted` and others
- [x] Each limit taken out once, and its test seen to fail
- [x] Commit `test: bound the work of a schema check`

## Task 4: the speed

- [x] `benches/schema.rs`, the table for the report
- [x] The table for c1 and c2: what they may count on

## After the review

- [x] M1, M2: the counted search; M3: `not` and what is left; S1: 64 bytes of a number and 8 powers of ten are a step; S2: the formats of addresses
- [x] Section 10 of the reference says what counts
- [x] added: `random_schemas_agree_with_a_plain_reader`, with numbers, half pairs and doubled keys that the oracle cannot read
- [x] Second review: `searches_that_are_given_up_say_nothing`; the units of texts, of new states and of the list of states are held by tests; a cache that was ever above 256 KiB in a record is not kept for the next one

## Then

- [x] `cargo tree -p bigjson -e normal` as before, `fuzz/Cargo.lock`
- [x] Join `claude/p4-a1-reading`, look at `claude/one-syntax`, all checks, one push, the report

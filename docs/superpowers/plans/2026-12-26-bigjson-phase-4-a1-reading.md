# bigjson phase 4, package a1: Reading a schema — Task list

**Goal:** `Schema::read` takes every schema of the [Schema reference](../specs/2026-12-26-bigjson-schema-reference.md) and refuses every other text with its sentence, in bounded time and memory, and opens nothing.

**Plan:** "Package a1" in the [plan of phase 4](2026-12-26-bigjson-phase-4-schema.md). The package is taken forward: it is built before s2, and is not merged before the release. Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit.

## Files

| File | What it is |
|---|---|
| core `src/schema.rs` | The interface of the seam "Core: the engine" |
| core `src/schema/tape.rs` | A JSON text cut into its values |
| core `src/schema/read.rs` | The reader, and the tree that a2 checks with |
| core `src/schema/names.rs` | Names of resources: `$id` and addresses (reference, 3.1 and 3.2) |
| core `src/schema/decimal.rs` | The step of `multipleOf`, worked out once (reference, 6) |
| core `src/schema/formats.rs` | The 17 formats (reference, 5) |
| core `src/schema/{check,kinds}.rs` | Stubs for a2; `KindTable` stands as the plan gives it |
| core `tests/{schema_read,schema_outside}.rs` | The tests from outside |
| core `src/limits.rs` | Only the constants of the seam "Limits" that are used here, word for word |
| `bigjson-text/texts/schema.toml` and what `cargo texts` writes | The sentences of section 11 |

## Decisions

**Left to the package: how a refused regular expression is worded.** The reference has decided it: four reasons behind the place, and nothing of the expression is quoted. Which one it is, is seen by which message of the catalogue `Pattern::new` gives back; the words are not read.

**Further ones**

- **The reason in `SchemaError::NotASchema` is a `Text`**, not a `String`: it is a sentence of the catalogue. `SchemaError::text()` gives the whole sentence, as `Error` does.
- **The tree keeps the text and the list of its values.** An entry of an `enum` is a place in that list, so a2 compares two values of the same form, and nothing is copied. Numbers in `enum` and `const`, also deep inside, are worked out once.
- **Names of resources are not kept as texts.** 40,000 schemas with an `$id` below one of 500 KB would take 20 GB. A name is a chain of SHA-256 hashes, one for each part of its path, and shares the chain of the resource around it.
- **Names of dynamic anchors get numbers**, so a2 looks up two numbers and no text.
- **An object or a list that a reference goes through** is gone through when it has at most 8 values, and gets a table otherwise. A table for each small object would take more memory than the guess allows.
- **`$id: "."` and the like**, which resolve to nothing, start a resource that no address finds.
- **A text above 4 GiB** is refused as too long, because places are kept in 32 bits. The server asks for 1 MiB long before.
- **An outline names every text that stands under a key `pattern`**, also in data, because it does not follow references. So it can name more than the schema compiles, never less.

## Task 1: what is read and what is refused

- [ ] `texts/schema.toml`, `cargo texts`
- [ ] `every_refusal_of_the_reference`, `every_other_case_is_read`
- [ ] `a_place_is_named`, `a_reference_finds_its_way`, `a_schema_that_leads_back_to_itself`
- [ ] `the_formats_have_their_rules`, with all texts of section 5
- [ ] added: names against a plain model of section 3.2 on texts, at random; what the tree holds for each keyword; the tape against the scanner; the digits of `multipleOf`
- [ ] Commit `feat: read a JSON Schema`

## Task 2: nothing is opened

- [ ] `a_schema_opens_nothing`
- [ ] Commit `test: open nothing for a JSON Schema`

## Task 3: the limits

- [ ] `patterns_are_bounded`, `a_pattern_is_not_built_before_its_length_is_known`
- [ ] `a_schema_is_read_without_recursion`, `many_references_are_read_in_bounded_time`
- [ ] `an_outline_is_above_the_memory`, `an_outline_compiles_nothing`
- [ ] added: long names of resources are read in bounded time and memory
- [ ] Each guard taken out once, and its test seen to fail
- [ ] Measured: 1 MB, the worst schema within the limits, `SCHEMA_VALUE_BYTES`
- [ ] Commit `test: bound the work of reading a JSON Schema`

## Then

- [ ] Join `main`, all checks, one push, the report

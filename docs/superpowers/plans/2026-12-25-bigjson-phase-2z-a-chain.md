# bigjson phase 2z, package a: task list

**Package:** "Package a: A chain as one condition" of `2026-12-25-bigjson-phase-2z-stages.md`. Branch `claude/p2z-a-chain`.

**Goal:** it is proven that a chain has the right records, with and without field indexes, and a chain can be written as one text.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan. All files are in `crates/bigjson-core/`.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Decisions left to the package

- **Parentheses that are not needed** stay. The text is exactly the one under "A chain as one text", because the demo server builds it byte for byte the same. Fewer parentheses would need a second rule in both places.
- **The generators.** The words of random links stand in `src/cond/chain/words.rs`: paths, values, operators, kinds, functions, `$` fields, and up to three levels of `and`, `or` and `not`. The caller gives the values, so links ask for what the records have. `tests/stages_property.rs` takes the same file in with `#[path]`, as `tests/cond_property.rs` does with `plain.rs`. Chunks come from `columns::property_tests::cases`: its condition is one link, and the others are made of the values of its records.

## Decisions of this package

- **Which tests are answered** is taken from `Uses` of the compiled condition and not found again on the tokens. The tokens only say where each test stands. Both list the tests in the order of the text.
- **The text is cut on `tokens_without_patterns`**, after it has compiled. It cuts a text that compiles in the same way, and it compiles no regular expression a second time.
- **A link is trimmed** of the white space of the language (`is_space`), which is that of `trim` in JavaScript. Rust's own `trim` leaves U+FEFF.
- **The number of cases** of the property tests is set with `BIGJSON_STAGE_CASES`; there is one file for `a_pass_finds_the_chain` for each 150 of them, because each has 10 MiB.
- **"60 patterns and a text search"** has its patterns on `$key`: what can be answered of a record that is too large stands in the text twice, and the text search cannot. Patterns on a path are replaced there, so they do not count twice.

## Task 1: the text of a chain

Files: `src/cond/chain/{text,tests}.rs`, new `tests/usage_stages.rs`.

| Test (`src/cond/chain/tests.rs`) | Input | Result |
|---|---|---|
| `a_chain_as_text` | the table of cases of the phase plan | as there |
| `one_link_is_its_own_text` | ` a == 1 `, also with other white space around it | `a == 1` |
| `parts_are_found` | a field named `."and"`, `a.or`, a text with ` and ` in it, a pattern with `(`, `a not in [1, 2]`, `not not a`, `((a))`, `any(a, b and c)` | the tests, and nothing inside `any` |
| `the_text_can_be_too_much_for_one_filter` | a rest nested 199 deep; one with 60 patterns and a text search | a text that `compile` refuses; no panic |
| `what_a_test_is_replaced_with_fits` (added) | tests that touch `or`, `and`, `!` and parentheses | a text that compiles and has the same records |
| `the_text_has_the_records_of_the_chain` (added) | all chains of two of the 20 texts of s1, each link also as a rest | the same records |
| `a_chain_that_does_not_compile_has_no_text` (added) | the wrong chains of s1's tests | the error of `compile_chain` |
| `a_long_chain_is_written_quickly` (added) | 150,000 tests; 50,000 pairs of parentheses side by side; 100,000 tests inside 190 pairs | no square of the length |

`tests/usage_stages.rs`: `sort_records_by_stages` (added): a stage, its rest, and the copy as one filter, as a caller uses them.

`the_text_of_a_chain_is_refused_for_now` goes.

Commit: `feat: write a chain as one condition`

## Task 2: the property

Files: new `src/cond/chain/{words,property_tests}.rs`, new `tests/stages_property.rs`; a `mod` line for each of the first two in `src/cond/chain.rs`.

In `tests/stages_property.rs`, with public functions only: `a_chain_is_its_links`, `a_chain_is_its_text`, `a_stage_and_its_rest_make_up_the_parent`, `what_is_skipped_does_not_match`, `a_pass_finds_the_chain`. In `src/cond/chain/property_tests.rs`: `columns_never_change_a_chain`. Inputs and results as in the phase plan. Added:

| Test | Input | Result |
|---|---|---|
| `a_chain_that_is_stopped_is_never_wrong` | the signal comes at the first, second, … question to the columns | `Cancelled`, or the same result as without a signal |
| `a_pass_counts_what_is_too_large` | a file with a line above 64 MiB; chains whose rest has it, and does not | matches, count, `broken`, `too_large`, density as without an index and as the links say |
| `the_chains_are_hard_enough`, in both files | 1,000 cases | a fair part of the records match, are broken, too large, open, and decided |

By hand, each seen to fail: `Sets::rest` without the unknown ones, `Logic::Rest` as `not`, the polarity of the replaced tests, the words for too large records. Then both files once with 100,000 cases.

Commit: `test: compare chains with their links, their text and columns`

## Task 3: measure

File: `benches/stages.rs`. 400 MiB of `events`: a chain of 5 links against the same as one text; the same with a rest in the middle; `level == "error"` as the first link before 4 slow ones. Goal: within 3 in 100 of the one text.

Commit: `test: measure a chain against one filter`

Measured on 4 virtual cores (Intel Xeon, 2.10 GHz) with 15 GiB of memory, in a release build, 419,430,640 bytes of `events` with 1,238,551 records in the memory of the system. The medians of 31 runs of each, in turns:

| Chain | Threads | Matches | Chain | One text | Chain / text |
|---|---|---|---|---|---|
| 5 stages | 1 | 872,510 | 1,391 ms | 1,364 ms | 1.020 |
| 5 stages | 3 | 872,510 | 467 ms | 466 ms | 1.002 |
| 5 stages, a rest in the middle | 1 | 765,166 | 1,371 ms | 1,417 ms | 0.968 |
| 5 stages, a rest in the middle | 3 | 765,166 | 473 ms | 479 ms | 0.987 |
| `level == "error"`, then 4 slow stages | 1 | 25,764 | 215 ms | 218 ms | 0.986 |
| `level == "error"`, then 4 slow stages | 3 | 25,764 | 76 ms | 78 ms | 0.977 |
| the 4 slow stages alone | 1 | 573,366 | 2,061 ms | 2,101 ms | 0.981 |
| the 4 slow stages alone | 3 | 573,366 | 797 ms | 807 ms | 0.987 |

With 9 runs the ratios went from 0.928 to 1.031: that is noise of a virtual machine, because the first row compares nearly the same program.

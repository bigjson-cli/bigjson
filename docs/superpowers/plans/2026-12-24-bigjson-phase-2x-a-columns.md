# bigjson phase 2x, package a: task list

**Package:** "Package a: Columns, and conditions on them" of `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`. Branch `claude/p2x-a-columns`.

**Goal:** a column holds the values of a field in one chunk, and a condition says from columns alone which records surely match, which surely do not, and which must be read. What it says is always what `test_within` says.

Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan. All files are in `crates/bigjson-core/`.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Decisions left to the package

- **The bytes of a column:** the width of a record's number (one byte: 0, 1, 2 or 4), how many texts (4 bytes), the length of each text (2 bytes), the texts one behind the other, and for each record its number. The numbers 0, 1 and 2 say "missing", "unknown" and "too long to say"; `n + 3` is text `n`. So one byte is enough for up to 253 texts. Width 0 says that record `n` has text `n`, when each has a new one. The type of a value is not written: its first byte tells it.
- **The bytes of the records part:** how many (4 bytes); the gaps before the records, their sizes and their states, each as one list whose numbers have the smallest width that holds all of them (1, 2, 4 or 8 bytes). A list in which all numbers are equal is written once, but never the sizes: so a few bytes cannot claim billions of records. Fixed widths and not one width for each number, because reading them is a loop without a branch.
- **The bytes of the summary:** the types that occur (one bit each), marks for "missing", "too long" and "a text that is no moment", the number of records, so that a summary of another chunk is not believed, the smallest and largest number and moment when there are any, how many words the Bloom filter has, and these.
- **How `Summary` hashes:** a value has a key of 64 bits, FNV-1a over a mark for its type and its content, mixed at the end. It is written out here and not taken from the standard library, whose hash may change with a version while the bytes lie on a disk. A number is hashed as the double that it rounds to, a text after decoding. 7 bits are set for each value. Lists and objects are not in the filter: no literal equals one.
- **From how many different values on a test is asked record by record:** never. A chunk has at most as many different values as records, so asking once for each is never more work.
- **The sets of possible results** are three bitmaps: can be true, can be false, can be unknown. Joining them costs a few operations for 64 records.
- **The summary also decides ranges of numbers that hold all values**, by the same function as for moments: only with `<` and `>` between doubles. Spec 8a names only dates for "true for the whole chunk"; numbers are added here. It is sound: the kept ends are the nearest doubles, rounding never reverses an order, equality at the border decides nothing, and it is asked only when all values are numbers and none is missing or too long to keep.
- **The evaluator** gets the values themselves (a new `Found::Values`), not a text put together for each record.
- **What a test reads** is found by a walk over the finished program when a plan is made. So `Uses` and everything that is decided for records that are too large stay untouched.

## Task 1: the column

Files: `src/column.rs`, new `src/column/{records,values,packed}.rs`, new `src/column/tests.rs`, new `tests/usage_columns.rs`.

| Test (`tests/usage_columns.rs`) | Input | Result |
|---|---|---|
| `a_column_comes_back_as_it_was` | no record; 1; 70,000 records with 3, 300 and 70,000 different texts; missing, unknown and too long ones among them | `read(to_bytes())` is equal |
| `a_records_part_comes_back_as_it_was` | sizes 0, 1, 127, 128, 5 GB, in all three states, with gaps of 0 to 300 bytes | equal |
| `bytes_of_something_else_are_refused` (proptest) | random bytes; sound bytes with one byte changed, cut at every length, or with one byte more | `None`, or a column that is whole: it is written and read back equal; never a panic |
| `a_text_above_the_limit_is_not_kept` | texts of 1,024 and 1,025 bytes | kept; not kept, and the bytes differ from those of a missing value |

| Test (`src/column/tests.rs`) | Input | Result |
|---|---|---|
| `what_is_read_takes_little_memory` (added, proptest) | the bytes of the test above | at most 64 times the bytes and the records; every number leads to a text |
| `a_number_is_as_wide_as_it_must_be` (added) | 253, 254, 65,533 and 65,534 different texts, one of them twice; the same without a repetition | 1, 2, 2 and 4 bytes for each record; none |

Commit: `feat: keep the values of a field as a column`

## Task 2: the summary

Files: new `src/column/summary.rs`, new `src/cond/figures.rs`, `src/column/tests.rs`.

| Test (`src/column/tests.rs`) | Input | Result |
|---|---|---|
| `numbers_that_are_equal_have_one_key` | the pairs of the plan | equal by `==` gives an equal key |
| `texts_have_the_key_of_what_they_say` | `"a"`, `"\u0061"`; `"\ud800"`, `"\ufffd"` | one key each |
| `the_filter_forgets_nothing` (proptest) | up to 70,000 random values | each is found; of 10,000 others at most 3 in 100 |
| `the_smallest_and_the_largest` | mixed numbers, dates and other texts | as a naive search; `"2026-02-30"` is no date |
| `a_summary_comes_back_as_it_was` (added) | each of these; cut at every length, and one byte more | equal; `None` |

Commit: `feat: say what is known of a column without reading it`

## Task 3: the plan of a condition

Files: `src/cond/columns.rs`, new `src/cond/columns/{plan,tests}.rs`, `src/cond.rs`.

The tests `what_an_index_serves`, `what_no_index_serves`, `a_part_is_enough`, `two_fields_in_one_test` and `a_path_is_read_as_the_field_list_writes_it`, with the inputs and results of the phase plan, and:

| Test | Input | Result |
|---|---|---|
| `the_longest_field_wins` (added) | `user.id == 1` with `user`, `user.id`, `user.i` in any order | `user.id` alone |

Commit: together with task 4, because a plan that nobody reads is dead code to the compiler.

## Task 4: deciding

Files: `src/cond/columns.rs`, new `src/cond/columns/{decide,sets,known}.rs`, `chunks.rs` there for the tests, `src/cond/{eval,fan}.rs`, `src/column/`.

The eleven tests of the phase plan by their names, with its inputs and results: `a_broken_record_is_unknown_and_not_missing`, `an_unread_record_is_open`, `false_is_not_unknown`, `line_numbers_when_they_are_known`, `a_summary_speaks_only_of_the_field_itself`, `a_value_too_long_to_keep_is_never_decided`, `any_on_an_indexed_list_opens_nothing`, `a_field_without_the_chunk_opens_only_itself`, `a_summary_saves_the_column`, `borders`, `it_can_be_stopped`. Each answer is compared with `test_within` on the records themselves, beside what the plan asks for. And:

| Test | Input | Result |
|---|---|---|
| `sets_join_as_the_tables_say` (added) | every pair of sets of results under `and`, `or`, `not` | the results of all pairs of their members |
| `a_plan_of_another_condition_is_a_fault` (added) | a plan of `a == 1 and b == 1` for `a == 1` | `Error::Fault`, no panic |
| `a_condition_as_deep_as_the_limit_is_decided` (added) | conditions nested up to 200 levels, on half of `STACK_BYTES` | decided |
| `a_column_of_another_chunk_is_not_used` (added) | a column with fewer records than the chunk | the records are open |

Commit: `feat: decide a condition from columns`

## Task 5: the property

Files: new `src/cond/columns/property_tests.rs`.

`columns_never_change_a_result`: chunks and conditions by the rules of the phase plan; for every record: in `matches` when `test_within` is true and it is not open; in neither when it is not true. 2,000 cases; `BIGJSON_COLUMN_CASES` sets another number. Added: `the_cases_are_hard_enough`, which counts over the generated cases that the shares of the plan are met (few values, the parent indexed, a function or a calculation around the field, literals of the chunk), and that the summary decides and records are decided in a fair part of them.

By hand, before the report: break each border of the summary, each condition under "When the summary is asked" and the early end of `and`, one after the other, and count the cases until the test fails. Run it once with 100,000 cases.

Commit: `test: compare columns with the full test on random chunks`

## Task 6: measure

Files: new `benches/columns.rs`, `Cargo.toml` (`[[bench]]`).

12,000 records in one chunk, with 4 and with 12,000 different values, under `==`, `!=`, a range, `matches`, `any`, and two fields with `and`; decided alone, and with reading the parts from their bytes.

Commit: `test: measure conditions on columns`

## Task 7: after the review

Added tests: `the_bytes_on_the_disk_stay_the_same` (`src/column/tests.rs`: written-out keys and bytes), `many_different_values_are_decided` (numbers of one, two and four bytes), `texts_that_are_no_json_do_not_panic` (`src/cond/columns/tests.rs`). More rows in `false_is_not_unknown`, `a_value_too_long_to_keep_is_never_decided`, `a_summary_saves_the_column` and `a_column_of_another_chunk_is_not_used`.

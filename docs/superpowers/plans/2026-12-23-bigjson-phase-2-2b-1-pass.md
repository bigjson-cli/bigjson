# bigjson phase 2, package 2b-1: The pass — Task list

**Goal:** `bigjson-core` tests every record of a container on several threads, keeps which ones match, and answers windows, counts, density and an export from it, also while the index is being built and while the file grows.

**Plan:** section "Package 2b-1" of [2026-12-23-bigjson-phase-2-filter.md](2026-12-23-bigjson-phase-2-filter.md), with "Core: going through the chunks" and "Core: the pass" under its "Seams". **Spec:** sections 6, 8 and 18 of the [design](../specs/2026-12-23-bigjson-design.md).

Every test named in the plan keeps its name. Tests marked "added" are not in the plan. Each task: write the tests, see them fail, write the code, see them pass, run the checks, commit.

## Files

All in `crates/bigjson-core/`.

| File | What changes | Task |
|---|---|---|
| `src/doc.rs`, `src/doc/{stream,show,value}.rs` | `document_until`; no read behind the end of a record | 1 |
| `src/jsonl.rs`, `src/jsonl/index.rs`, `src/jsonl/search.rs` | The five methods about chunks | 2 |
| `src/jsonl/walk.rs` (new), `src/jsonl/walk_tests.rs` (new) | A walk over the lines of a chunk; picking lines | 2 |
| `src/doc/chunks.rs` (new), `src/doc/{marks,value}.rs` | The chunks of a document; a walk over one; picking records | 3 |
| `src/container.rs` | The default bodies go away | 3 |
| `src/pass/matches.rs` (new) | The result of a chunk | 4 |
| `src/pass.rs`, `src/pass/{chunk,search,state}.rs` (new) | The pass | 5 |
| `src/pass/density.rs` (new) | The density | 6 |
| `src/pass/{tests,test_support,property_tests}.rs` (new) | Tests with small chunks and gates | 5, 6, 7 |
| `tests/usage_pass.rs`, `tests/pass_property.rs`, `tests/pass_support/mod.rs` (new) | How a caller uses it; against a plain filter | 5, 7 |
| `tests/{interfaces,container,doc_property}.rs`, `src/lib.rs` | What threads share; the table of modules | 1, 3, 5 |
| `benches/pass.rs` (new), `Cargo.toml` | The benchmark | 8 |

## Task 1: Findings of phase 1 in `doc`

- [x] `opening_over_white_space_can_be_stopped` (`tests/doc_property.rs`): a source with 1 GiB of blanks sets the signal at its third read; `Error::Cancelled` after at most 6 reads.
- [x] `a_broken_line_ends_where_it_ends` (`tests/doc_property.rs`): the lines `{"a":` and `1}`; `draw` and `read_value` of the first give its text and `Incomplete` at 5; no read goes behind its end.
- [x] Added: `an_outline_reads_only_its_record` (`tests/doc_property.rs`): a line above 1 MiB before another one; opening it, and a value in it, reads nothing behind its end.
- [x] Commit.

## Task 2: Chunks of lines

- [x] `walks_give_every_record_once` (`src/jsonl/walk_tests.rs`, property): lines of random length, longer than a chunk, empty, `\r\n`, without a last line end; chunks of 16 to 80 bytes, reads of 1 to 100 bytes, walked in random order; the records of a plain split, positions from 0 without a gap, and the text of each.
- [x] `a_walk_hands_back_the_index`: all chunks walked; `progress().done`, exact numbers, `index` reads nothing.
- [x] `a_walk_and_the_index_share_the_work`: `index` on one thread, walks on three; all end; the records of a plain split.
- [x] `the_first_number_is_known_when_all_before_are_indexed`: chunks 0, 2, 1; `first` of chunk 2 is `None`, `None`, then its number.
- [x] `a_very_large_line_is_not_read`: a line of 65 MiB; `text` is `None`, its end is right, and the walk never asks for more than one read at once.
- [x] `large_lines_are_held_one_at_a_time`: four lines of 17 MiB on four threads; `alone` is held in each call, never two texts at once.
- [x] Added: `the_limits_count_the_text_alone`: lines of exactly 64 MiB and one byte more, ended by `\r\n`.
- [x] Added: `picked_lines_are_those_walked` (property): random positions, with and without an index.
- [x] Added: `a_walk_can_be_stopped`, also while it waits for `alone`; `a_file_that_became_shorter_ends_the_walk` (`Changed`); `a_walk_notices_another_number_of_lines` (`Changed`); `an_error_gives_the_chunk_back`.
- [x] Added: `a_chunk_of_a_growing_file` (property): walks before and after `grow`.
- [x] Commit.

## Task 3: Chunks of a document

- [x] `chunks_of_a_document_appear_while_it_is_indexed` (`tests/doc_property.rs`): a gate in the middle; `known` grows, `complete` is false, then true.
- [x] `members_have_their_names`: names with escapes; `key` decoded, `text` only the value.
- [x] `a_document_that_breaks_ends_its_chunks`: a fault after 100 records; 100 records, `complete`.
- [x] `walks_equal_records` (`tests/doc_property.rs`, property): random documents.
- [x] Added: `small_chunks_equal_records` (`src/doc/chunks.rs`, property): the same with chunks and reads of a few bytes, whole and broken documents, and `pick`.
- [x] Added: `a_large_record_of_a_document`: items of 17 and 65 MiB: `alone`, and no text. `blanks_between_records_are_not_kept`, `a_window_never_grows_with_the_blanks`, `a_member_with_a_very_long_name_is_not_read`.
- [x] Added (`tests/doc_property.rs`): `a_walk_over_a_document_can_be_stopped`, `a_walk_over_a_document_that_changed_ends`; the chunks of a list that was indexed on the way, in `a_large_inner_list_is_indexed_on_the_way`.
- [x] `src/container.rs` loses the default bodies; `TestLines` and `TestRecord` write the five methods out.
- [x] Commit.

## Task 4: The result of a chunk

- [x] `a_result_gives_back_its_positions` (`src/pass/matches.rs`, property): random sets among 0 to 100,000 records; the same positions; at most `records / 8` + 32 bytes.
- [x] Added: `parts_of_a_result` (property): the first ones from a position on, the last ones before one, and how many there are.
- [x] Commit.

## Task 5: The pass

- [x] `tests/usage_pass.rs`: `count_the_matches`, `find_the_matches_around_a_place`, `go_through_all_matches`.
- [x] `src/pass/tests.rs`: the tests of the plan's second table, each under its name.
- [x] Added: `a_long_last_line_that_goes_on_is_tested_again`: the last line starts some chunks before the end and has no line end; the file grows.
- [x] Added: `a_chunk_in_work_while_the_file_grows_is_tested_again`.
- [x] Added: `a_test_that_fails_ends_the_pass`, `a_test_that_panics_ends_the_pass`, `a_file_that_became_shorter_ends_the_pass`, `opening_again_after_a_fault_starts_anew`.
- [x] Added: `a_dropped_search_does_not_repeat_its_chunk`, `an_export_goes_on_without_its_view`, `searches_take_turns`, `a_record_that_cannot_match_is_never_a_match`.
- [x] Added: `a_line_condition_needs_no_other_index`, `a_kept_result_holds_no_file_open`, `the_result_that_was_used_last_stays`, `a_kept_result_grows_with_its_file`, `a_search_goes_on_into_the_new_part`, `a_place_in_a_chunk_divides_what_was_checked`, `a_document_waits_for_its_index`, `the_end_of_an_index_is_news`, `an_empty_file_is_done`, `numbers_of_matches_become_exact`, `an_export_can_be_stopped`, `an_unknown_result_is_no_match`, `a_chunk_that_ends_after_the_failure_does_not_count`, `a_failure_stops_the_other_threads`, `threads_work_together_for_a_search`, `only_the_time_of_work_counts`.
- [x] `tests/interfaces.rs`: `Passes`, `Filtered`, `dyn RecordTest` are `Send + Sync`; `Search` and `InOrder` are `Send`.
- [x] Commit.

## Task 6: Density

- [x] `density_is_of_the_bytes`: matches only in the second half of the bytes; the first 512 numbers are 0.
- [x] `density_keeps_its_sum` (property): random files, random growth.
- [x] Added: `a_coarse_grid_stays_near` (property): every match is drawn in its own part or in the one before it. `few_matches_are_drawn_where_they_are`, `many_matches_take_little_memory`.
- [x] Commit.

## Task 7: Against a plain filter

- [x] `a_pass_equals_a_plain_filter` (`tests/pass_property.rs`): random files of lines and documents, conditions of the cases file, random calls of `focus`, `search`, `stop_counting`, `grown`, 1 to 4 threads.
- [x] Added: `a_pass_over_small_chunks_equals_a_plain_filter` (`src/pass/property_tests.rs`): the same with chunks of a few bytes, so that borders fall into records, strings, escapes and characters; the result read back position by position.
- [x] Commit.

## Task 8: Measure

- [x] `benches/pass.rs`: the table of the plan, the conditions of `benches/cond.rs`, 1, 2 and 4 threads, and the highest resident memory.
- [x] Commit.

## Task 9: End

- [ ] The tests 100 times in a row in a release build, also with `RUST_TEST_THREADS=1`; each new test seen to fail once; the full checks.

## Decisions left to the package

- **The fine grid of the density.** Each chunk keeps, for each cell of a grid that holds a match, the offset of the first match there and how many there are. Cells are equal parts of the file whose size is a power of two. They start small; when a pass has more than 16,384 entries, its cells double and entries of one cell become one. So the grid needs no end of the container, and a cell is always at most an eighth of one of the 1,024 parts. The first match of a cell is always drawn where it is.
- **How a wish names its chunk.** By a chunk number and a position in it, both of which stay when the file grows. As long as the container does not know the chunk, by the offset. A search wishes for the next chunk in its direction that is not tested, until the tested ones hold as many matches as the last call asked for. Several threads can work for one search, on neighbouring chunks.
- **Which wish goes first.** The search for which the fewest chunks were tested so far, and of those the oldest. With "the oldest" alone, a long search or an export in one tab would let the windows of all others wait until it ends.
- **How `broken` is found.** When the test did not need to know, the text of a match is checked. A match above 64 MiB is not read, so it never counts as broken.
- **How often `checked` moves inside a chunk.** Not at all: it moves when a chunk is done. A chunk with one very long record takes as long as finding the end of it.

**Other decisions**

- **What is tested again after growth.** Not only the last old chunk, but each one whose last record ended with the old file, without a line end: a long last line can start many chunks before the end. A chunk that growth cannot have changed stays.
- A `Search` and an `InOrder` keep their pass going for what they need, also after the last `Filtered` was dropped. Otherwise they would wait for ever.
- A pass that failed is never used again: opening the same filter starts a new one.
- A walk reads 256 KiB at a time and keeps only the line it is in, so a thread needs little memory for short records.
- Members whose name is above 16 MiB are not read: no name and no text.
- All state of all passes is behind one lock. It is taken a few times for each chunk, and never while the file is read, a record is tested or `News` is called.

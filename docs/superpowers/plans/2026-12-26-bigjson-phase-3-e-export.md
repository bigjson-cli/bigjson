# bigjson phase 3, package e: task list

**Package:** "Package e: Exports and the profile in the core" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-e-export`.

**Goal:** every export, query, preview and profile sees the records as they look now, and the bytes of a file without changes do not differ from today.

**Files:** `CORE/src/save/ordered.rs`, `CORE/src/save/ordered/{work,preview,tests}.rs` and a new `ordered/now.rs` (a record as an export reads it), `CORE/src/save/records.rs`, `CORE/src/profile.rs`, `CORE/src/profile/members.rs` and a new `profile/now_tests.rs`, `CORE/tests/{usage_ordered,usage_profile}.rs`, `CORE/tests/ordered_support/` (a new `rows.rs`), `CORE/benches/{export,query}.rs`. `profile/suggest.rs` stays as it is.

## Decision left to the package

- **New records are made by the thread of the chunk in which the record lies that they follow.** So their outputs stand at their places without a word from the desk, and 100,000 new ones are shared among the threads. Those before all records are a chunk of their own that belongs to no bytes: an empty list has no chunk, and can have new records.

## Further decisions

- **Where a new record goes in.** Before a record that starts at `s`, all new ones come that follow a record before `s`; behind the last one the rest of the chunk. So nobody has to see the record that they follow: it can be deleted, or not match.
- **A new record is tested by the export itself**, with the test of the choice, on the thread that makes it. `Filtered::new_rows` would say the same, and would do all of them on one thread. `cannot_match` is asked for no text that a change has brought.
- **A changed record that is long in the file, above 2 MiB, is read when the walk is over**, as in the pass: a walk has a place among the long records while it shows one, and whoever has a place must not ask for another. The outputs have to stay in order, so the walk ends there, and the rest of the chunk is read one by one with `Container::records`. A walk that began anew behind each such record would read a chunk of 64 long items 64 times.
- **The place comes before the question how a record looks now**: a bulk change reads the whole record for that, into memory of its own. When the text of now needs more than the text in the file, the place goes back first.
- **So does the question what is touched in a chunk.** With bulk changes `Laid::marks` reads the whole chunk, into a room of its own for each call. Without a place 15 threads had 15 long records in memory, and 3 threads 3 of 64 MiB. So a chunk that can have a long record is asked with a place in the room of the export. `Container::records` tells where the last line of the chunk ends at most.
- **More than 1,000,000 places of changes in a record.** With a maker, and in a preview, it counts as failed, as a record that is too large does. An export without a query has no such number: it ends with `too_large`, and says nothing wrong.
- **`first_failed` is a number**, and a new record has none. So it is the number of the first record of the file that failed.
- **`export_rows` and `first_of_rows` leave out rows that are only kept or marked deleted**, although `RowsInOrder` promises to give none.
- **The preview has one way**, that of rows: `first_outputs` hands its records on as rows without changes. The two loops of an export without a query share all that reads and writes; the one for records of the file makes no rows.
- **Threads.** An export does not ask for `edits`, which is for the writer of a save: it reads each record through `Laid`, on its own threads. So the peak stays `threads` and the thread that called.
- **The profile.** `profile_over_within` takes the changes and the room, over the same private function as the three others. New records are read when the sample holds every record of the file and, with them, no more than `SAMPLE_MAX_RECORDS`; they come last. `members` are those of now too.
- **No new text for a user.**

## Tasks

### 1. Records with their changes (`save/records.rs`, `save/ordered.rs`)

- [x] `an_untouched_file_gives_the_same_bytes`: the property test of exports without a query, and the cases of `queries.rs`, through the new functions: the same bytes and counts
- [x] `deleted_records_are_left_out`, `kept_records_are_left_out`, `new_records_stand_at_their_places`, `an_edited_broken_record`: inputs and results as in the plan, for `export_rows` and `export_made`
- [x] added: `a_large_changed_record_is_written_in_pieces`: above 1 MiB and above 64 MiB; to a file and to a stream; a broken one is taken back
- [x] added: `a_record_with_too_many_changes`: an export of rows ends with `too_large`, a maker counts it as failed
- [x] added: `an_export_of_rows_can_be_stopped`, `a_large_changed_row_is_not_read_at_once`
- [x] Commit `feat: export records with their changes, and run a query over them`: one for tasks 1 and 2, because both build on the same look at a record, and half of it does not compile without warnings

### 2. A query over pending changes (`save/ordered/{work,now,preview}.rs`)

- [x] `a_query_reads_the_text_of_now`, `outputs_are_the_same_on_every_number_of_threads`, `the_preview_is_the_start_of_the_export`: as in the plan
- [x] added: `every_choice_sees_the_changes`: random files, changes, filters, chunks, threads, a pass that knows all, half or nothing, and a test that answers for whole chunks, against a plain loop
- [x] added: `an_empty_list_has_new_records`, `what_a_test_passes_over_is_tested_when_it_changed`, `a_renamed_member_has_its_new_name`
- [x] added in `ordered/tests.rs`: `a_long_changed_record_has_a_place`, `threads_that_wait_before_a_changed_record_have_no_place`, `a_chunk_of_long_changed_records_is_read_once`, `the_last_line_of_a_file_can_be_long`, `growth_behind_a_long_changed_record`, `a_changed_record_never_waits_for_a_second_place`, `a_record_that_is_not_read_has_no_place`, `nothing_is_asked_without_changes`
- [x] added: `long_changed_records_stand_in_their_order`, `the_rest_of_a_chunk_is_found_by_its_records`, `a_changed_member_with_a_long_name`, `memory_stays_bounded_with_changes`

### 3. The profile (`profile.rs`, `profile/members.rs`)

- [x] `the_profile_counts_what_is_there`: as in the plan, with the real list of changes
- [x] added: `the_profile_is_that_of_the_saved_file`: random changes, against the profile of the file as it would be saved
- [x] added: `the_members_are_those_of_now`, `a_changed_record_of_a_profile_has_a_place`, `a_changed_record_of_a_profile_waits_for_no_second_place`, `more_new_records_than_a_sample_has`, `long_records_are_sampled_as_they_look`, `a_text_above_the_limit_is_only_counted`, `no_more_members_than_are_listed`, `a_member_with_too_many_changes`
- [x] Commit `feat: take the profile of records with their changes`

### 4. Memory and speed

- [x] `memory_stays_within_its_limit`: records of 64 MiB, touched and not, in a process of its own
- [x] `benches/{export,query}.rs` and `benches/profile.rs`, before and after, in turns; new lines in the first two for a file with changes

## End

- [x] c1's tests unchanged; the guard of each new wait, walk and read taken out once
- [x] Each other guard out once, and a test that fails
- [x] All checks, the merge of `origin/main`, all checks again, one push, the report

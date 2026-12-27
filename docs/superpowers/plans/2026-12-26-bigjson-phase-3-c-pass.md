# bigjson phase 3, package c: task list

**Package:** "Package c: The pass with changes" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-c-pass`.

**Goal:** counts, matches, density and frozen sets are those of the records as they look now, after each step, without testing the file again.

**Files:** `CORE/src/pass.rs`, in `CORE/src/pass/` the files that are there and four new ones: `past.rs` (what a pass knows of earlier moments), `board.rs` (the findings of a chunk while they are made or changed), `new.rs` (the records that are not in the file), `changes_tests.rs` (tests that need the inside). `CORE/tests/{pass_changes,pass_property,usage_pass}.rs`, `CORE/tests/pass_support/`, `CORE/benches/pass.rs`.

## Decisions left to the package

- **The places of broken and too large records.** Too large ones: a list of positions; more than one in a chunk needs large changes. Broken matches: "all matches", or a list of at most 8 positions, or only their number. In the last case the old text of a changed record tells whether it was broken. So a kept result stays within the bound of spec 8 (1 bit for each record).
- **When an old pass is given up.** At once, when its last holder goes: no new rule. The new pass has its own references to the finished chunks, and `clean` drops an unused pass of an older `rev` already. A chunk that the old pass has in work then is stopped, and the new one does it.

## Further decisions

- **A finished chunk is shared** (`Arc`) between the old and the new pass. A chunk that is not tested again yet is *late*: its numbers stay in the sums, `done` is false, `share` leaves its bytes out, and a search waits for it.
- **One job catches up.** It asks `Differs` for every late chunk and tests what is named, and commits once, so that one edit is one piece of news and the first count after it is done. When more than 64 records are named it stops there; from then on each late chunk is a job of its own, so that all threads work on a bulk change. The catching up goes before all other work, and it is done for a stopped count too, because it is about numbers that are known already.
- **Moments.** A pass has the `Laid` of each earlier moment that a chunk still needs, and the `Differs` of the steps since the oldest of them. Both go as soon as no chunk needs them.
- **Two moments for each chunk that is not done:** the one at which it was counted, and the one since which records are kept. They differ only after a discard.
- **`kept` is a matter of the view**, so a pass is known by its container, name, `rev` and the `rev` at which its filter was applied. A view that is opened on a filter that another one has got shares its finished chunks, without what is kept, and tests nothing again.
- **What was never counted:** for a chunk that no pass has tested, the text of each changed record from the moment at which the filter was applied is tested too, when the record does not match now. A state between two steps that no pass has looked at is not looked at later either.
- **The density counts cells.** A spot is drawn where its cell starts and no longer at its first match: when the first match goes, nobody knows the next one. With cells of one byte, which is each pass with at most 16,384 matches, nothing is another one.
- **A record with more than 1,000,000 places of changes** is one that is too large to test, and does not end the pass.
- **Records of a walk that are long** (above 2 MiB) and changed are tested after the walk, because the walk has a place among the long records while it shows one. A changed text above 1 MiB is read into such a place, so no thread gets a larger buffer.

## Tasks

### 1. A pass over changes (`pass_changes.rs`)

- [x] `touched_records_are_tested_as_they_look`, `skipping_never_hides_an_edit`, `an_index_answers_for_the_rest`, `every_record_is_asked_in_one_place`, `the_old_text_is_the_one_that_was_counted`, `a_deleted_match_is_listed_and_not_counted`: inputs and results as in the plan
- [x] added: `the_number_of_a_changed_line_is_known`, `a_renamed_member_has_its_new_name`, `a_record_with_too_many_changes_is_too_large`, `long_changed_records_have_a_place`, `long_changed_members_have_a_place`, `a_chunk_with_many_changes_is_walked`, `a_member_with_a_long_name_is_not_read`, `a_new_record_above_the_limit_is_too_large`, `a_change_that_cannot_be_read_ends_the_pass`

### 2. After a change

- [x] `one_edit_reads_one_record`, `one_edit_after_a_large_one`, `an_edit_while_counting`, `a_bulk_change_reads_its_set`, `what_was_listed_stays`, `kept_ends`, `a_deleted_record_is_never_kept`, `an_export_goes_on_over_the_old_state`, `growth_and_an_edit`, `a_hundred_steps_in_a_row`
- [x] added: `two_views_share_a_pass`, `what_is_kept_belongs_to_the_view`, `a_stopped_count_stays_stopped`, `the_moments_go`, `new_records_are_not_tested_twice`, `what_is_kept_begins_with_the_discard`, `no_more_is_checked_than_there_is`, `growth_while_an_edit_is_looked_at`, `an_edit_does_not_wait_for_an_export`, `a_bulk_change_is_work_for_all_threads`, `the_list_of_changes_leads_a_view` (with the list of b1)
- [x] added in `src/pass/changes_tests.rs`: `a_chunk_that_is_found_later_knows_what_is_kept`, `what_was_stopped_goes_on_later`, `new_records_are_kept_from_when_the_filter_was_applied`, `growth_during_a_walk_to_the_changes`, `marks_get_coarser_in_one_pass_alone`, `a_panic_after_a_change_ends_one_pass`. `a_hundred_steps_in_a_row`, `the_moments_go` and `a_set_is_what_is_counted` are there too, because they look inside
- [x] Commit `feat: test records with their changes, and take over what a pass has found`: the state of a chunk is one form for all of tasks 1 to 3, and none of them compiles without it

### 3. Frozen sets

- [x] `a_set_is_what_is_counted`, `a_set_of_any_test`, `a_set_waits_for_the_count`, `a_set_is_small`
- [x] added: `a_set_is_of_the_file_that_was_counted`

### 4. Properties

- [x] `pass_property.rs`: `adjusted_counts_equal_counts_from_scratch`: random files, filters and steps, with and without an index, 1 and 4 threads; after each step the count, the marks, the listed records in both directions and `kept`. `adjusted_counts_equal_a_loop` in `src/pass` does the same with chunks of a few bytes, growth, two views, `new_rows` and steps that nobody waits for
- [x] Commit `test: compare adjusted counts with new ones`

## End

- [x] `benches/pass.rs` before and after
- [x] Take each guard out once and see a test fail
- [x] All checks, the merge of `origin/main`, all checks again, one push, the report

## Measured

Linux, 4 virtual cores, 15 GiB, optimized builds before (`e178eff`) and after in turns, files in memory.

- **Views without changes** (`benches/pass.rs`, 256 MiB, 8 conditions, 1 to 4 threads, with and without an index, 7 rounds): 0.3 in 100 faster in the mean of all 64 numbers. Single ones differ by up to 10 in 100 both ways. The worst one was measured again and was 2.6 in 100 faster.
- **From a change to a count that is done** (1 GiB, 1,104,486 lines, 3 threads, new in the bench): one edit 0.65 ms; one in 1,000 lines 26 ms; one in 10 lines 108 ms.
- **Peak with 15 threads**, 20 lines of 15 to 60 MiB, 10 filters in a row, 7 runs each: 213 to 281 MB before and 213 to 277 MB after. Then all lines marked deleted, by a pass that goes on and by a new one: not more. 200 lines of 3.6 MiB: 112 to 128 MB before, 105 to 111 MB after.

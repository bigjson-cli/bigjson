# bigjson phase 3, package b2: task list

**Package:** "Package b2: Bulk changes and the whole file" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-b2-bulk`.

**Goal:** bulk changes in the list, all changes in the order of the file for the writer, the ways to containers before and after a save, and a model that proves the overlay as a whole.

**Files:** `CORE/src/overlay/changes.rs` and its folder: `bulk.rs` (what a bulk change is, and the step that adds one), `edits.rs` (the file for the writer), `paths.rs` (ways before and after a save), and a new one, `settle.rs` (bulk changes worked out for a part of the file). Changes in `join.rs`, `single.rs`, `steps.rs`, `laid.rs`, `sorted.rs`. Tests: `CORE/tests/{usage_bulk,overlay_property}.rs`, with what both share in `CORE/tests/overlay_support/`; the model of b1, `CORE/tests/usage_overlay/model.rs`, learns bulk changes. `CORE/benches/overlay.rs`.

## The design

- **A bulk change is an entry of the state** beside the three sets of b1: its container, its frozen set, its action, its `seq`. Nothing is worked out when it is made, except for new records in its set: these are in memory, so their text changes at once.
- **Settling.** For a part of the file (a record, a chunk) the bulk changes that touch it are worked out, in the order of `seq`, into a state of its own that only holds this part. Everything of b1 that reads a state reads that one, so there is one way to look at a record.
- **Fixing.** A single change inside of a record that a bulk change has in its set comes on top of it. Then the settled entries of this record become entries of the list's state, and a mark (`Fixed`) says up to which `seq` that was done. A bulk change with a lower `seq` is not worked out there again.
- **Who brought which bytes.** A bulk change brings one text to many places, so the number of the change and the offset in its text do not name a value. The part also carries the *anchor*: a hash of the identity of the object that got the member, or of the value that was replaced. So a later change finds its value after a revert, wherever it is by then.
- **All names of a value.** A value that takes the place of another one goes on being that one, and is also that of each change that has put its text there. A change keeps all these names, and is made again on the value with the newest one that is left. So it stays with its value when an earlier change is taken back and the text is a new member, or in another place. There are at most 32: the newest, and that of the beginning.
- **Revert** works out anew the parts of the file in which the reverted change can be noticed: records of the set that later single changes lie in, and what they overlap with. Each part is made anew on its own, so the cost is that of these parts.
- **A member that is taken out** by a bulk change is a deleted record for the container it lies in, whoever looks: so one rule says which comma goes with it. A member that is added is only text behind the last one, with its comma, and no record of the container before Save.
- **`edits`** goes through the file in its order. Chunks in which a bulk change has records are settled ahead by the threads; the rest comes from the sets. Which commas or line ends go is decided in one place, in order, so it does not matter where a chunk ends.

## Decisions left to the package

- **The size of the cache:** one settled part for each `Laid`: that of the record around the container, when a bulk change of a container further out has that record in its set. Such a record has at most 64 MiB. A record of a container that lies in no such record is worked out by itself each time, which costs one read.
- **How `edits` shares its threads with a pass that runs:** it does not. It starts `threads` threads of its own, and with one it works in the thread that asks. Whoever saves decides the number. The order of the system does the rest.

## Further decisions

- **The text of a bulk set** is one for all records. One with a line end in it is written compact, on one line; any other stays as typed, without the white space around it. The demo server does the same.
- **What is too large.** Set, remove and rename leave a record alone that is above 64 MiB as single changes have left it, or as earlier bulk changes have, one that would be above 64 MiB afterwards, and one in which more than 1,000,000 places would change. Delete works on all.
- **Too many records in one record.** Bulk changes over a list that lies in a record are worked out together with those over that record, in memory. So with more than 1,000,000 records in such lists, set, remove and rename leave the record around them alone. When these came first, a bulk change over the list that would be too much is refused with `TooLarge`.
- **An empty set** makes no change: `is_changed` is `false`.
- **A set is kept as it was given**, but for a delete the records that are marked deleted already are left out: they cannot be deleted twice, and `deleted` counts each once.
- **The only value of a document can be deleted.** What is left is a file without a value: the white space around it stays. The same goes for the only line of a file of lines. The user has asked for it, and undo is there until Save.
- **Lines:** a deleted line goes with its line end; the last one, when it has none, with that of the line before it. A new line takes the line end of the line before it; where that has none, that of the line before that one; else `\n`. At the start it takes that of the first line.
- **`size_after`** is exact without bulk changes. With them it adds what some records out of the set gain on average, times their number.
- **`path_after`** and **`path_in_file`** go down level by level, through the names and positions of the file.
- **`Frozen::from_positions`** (hidden from the documentation) makes a set for tests and benchmarks: until package c nothing else can, and its fields are private to the crate.

## Task 1: bulk changes (`usage_bulk.rs`)

The tests of the plan by their names: `a_bulk_change_applies_to_its_set`, `the_thousandth_bulk_change`, `later_changes_see_a_bulk_change`, `broken_and_too_large_records_stay`, `a_set_outlives_growth`, `reverting_a_bulk_change_brings_its_records_back`. Added:

| Test | Input | Result |
|---|---|---|
| `a_bulk_change_shows_in_nested_lists` | set, remove, rename, delete over lines; look at a list and an object in them; a bulk change over the list, looked at from the line | the same text from both sides; a member that was taken out is deleted, and cannot be edited |
| `a_change_stays_with_a_value_that_a_bulk_change_brought` | `items[].v` set to an object in three items; an edit in the second one; revert of what stood before | the edit stays with the second item, also when it is the first by then |
| `new_records_are_in_a_set_too` | new records with set and delete; revert of either | the text; gone; back |
| `one_bulk_change_is_one_step` | undo, redo, revert, discard; what `Applied` says; the entry in the list | `is_bulk`; the action, label and count |
| `a_bulk_change_that_cannot_be_made` | no JSON; 1 MiB and one byte more; a container that is gone; an empty set | the reason; nothing has changed |
| `a_bulk_change_takes_little_memory` | 1,000,000 records | below 1 MiB, measured; `bytes` says it |
| `many_changes_on_a_bulk_change_are_reverted` | 20,000 single changes on top of a bulk change, then its revert | right, and the work grows with their number and not with its square (counted reads) |
| `new_records_cannot_take_all_memory` | a set of 1 MiB over new records, at the limit and above | taken; `NoRoom` |
| `a_text_is_put_in_as_it_was_typed` | spaces, line ends | as typed; on one line |
| `a_record_around_a_list_is_read_once` | 2,000 items, four threads | one reading |
| `a_record_with_a_million_places`, `a_list_with_a_million_changed_items`, `a_member_among_a_million_deleted_ones_is_renamed`, `a_look_ends_at_the_limit` | 1,000,000 places in one record, and one more | changed; left alone, or `TooLarge` for the record around |
| `a_million_items_in_a_changed_record` | a bulk change over the record around such a list, before and after the one over the list | worked out; with one more left alone, or `TooLarge` |
| `a_record_above_the_limit_is_left_alone`, `a_set_has_its_positions` (`bulk.rs`) | a record of 64 MiB, and one byte more; sets made of positions | changed, left alone; the numbers of the chunks |
| `a_list_in_a_large_record_is_changed`, `a_large_record_costs_little` | bulk changes over a record above 64 MiB and over a list in it | only the list; little is read and kept |
| `a_record_that_grows_is_not_read` | 400 items get 1 MB each | the text is held once, measured |
| `so_many_records_are_named` | `touched_since` at its limit, and one below | named; `None`, without a read |
| `a_change_behind_an_earlier_bulk_change_comes_back` | a change that rests, and the revert of what hides it | it is there again |
| `a_doubled_name_that_comes_back_is_renamed`, `deleted_records_count_once`, `a_rename_stays_with_its_member`, `what_comes_and_goes_is_not_marked`, `a_bulk_change_in_a_deleted_list_rests`, `a_bulk_change_in_a_list_that_goes_earlier_rests` | what the random model has found, mostly after a revert | as if the list of changes was played from its start |
| six tests `an_edit_stays_...` | an edit on a value, or inside of one, that a bulk change has brought; an earlier change is taken back | the edit is on that value |
| `a_value_has_so_many_names` (`join.rs`) | 1,000 bulk changes on one value | 32 names; the first of all is there |
| `a_change_on_top_does_not_hide_what_others_did` | the bytes under a bulk change are others when a single change comes on top | `Changed` |
| `a_record_that_is_itself_again_has_no_mark`, `items_with_two_bulk_changes_count_once` | a member that came and went; two bulk changes over 600,000 items in a record | no mark; worked out |
| `a_record_whose_end_is_not_known_shows_bulk_changes` | the index is still in the record | the change shows |
| the limit of the list (in `the_list_has_a_limit` of b1) | a bulk change as number 100,001 | `NoRoom` |

- [x] Commit `feat: apply bulk changes when a record is read`

## Task 2: the writer's side (`usage_bulk.rs`)

`every_edit_comes_once_in_order`, `an_item_goes_with_one_comma`, `a_line_is_new_like_its_neighbour`, `edits_need_little_memory`, `places_are_found_after_a_save`. Added:

| Test | Input | Result |
|---|---|---|
| `edits_know_what_was_seen` | a single change, one under a bulk change; the bytes change before the save | `Seen` for the first; `Changed` for both |
| `edits_can_be_stopped` | cancel, and a drop, while threads work | `Cancelled`; no thread is left |
| `edits_of_many_items_need_little_memory` | 3,000,000 items in a record that another bulk change has in its set | at most 128 MiB, measured |
| `long_records_do_not_stop_the_edits` | threads with long records, and one before them that needs a place | all edits come |
| `a_list_that_is_gone_has_no_ways` | the list was replaced, or its record deleted | no way; there again after undo |
| `threads_do_not_run_ahead` | a writer that is slower than the threads | at most two chunks for each thread are read ahead |
| `a_writer_that_waits_can_be_stopped` | the threads wait for the disk; cancel | `Cancelled` while they still wait |
| `the_size_after_a_save` | single changes; bulk changes | exact; about right |
| `the_only_value_can_be_deleted` | `7`; one line | white space; nothing |
| `edits_of_short_lines_need_little_memory` | 3,000,000 lines `{}` | at most 64 MiB, measured |
| `a_fault_stays_in_the_saved_file` | a document with a syntax error | what stands behind its last good record is copied |
| `changes_do_not_depend_on_the_chunks` (`edits.rs`) | random files with chunks of 1 to 60 bytes, sets with and without the numbers of their chunks | as with one chunk |
| `a_thread_that_fails_ends_the_edits` (`edits.rs`) | a thread panics | `Fault`, and nobody waits |

- [x] Commit `feat: hand all changes to the writer in order`

## Task 3: the model (`overlay_property.rs`)

- [x] `random_steps_with_bulk_changes_do_what_a_model_does`: random lines and documents, 1 to 40 steps of all kinds, bulk changes over every container among them. The model keeps a tree of texts in which each value has an identity, and plays the list from its start. A bulk change goes by its records and its path, a single one by the identity of its value. Compared after each step: every record of every container, `marks`, `inserted`, `deleted`, `touched_since`, the text through `edits`, `path_after`; `differs_from` between any two moments
- [x] Commit `test: compare the overlay with a model`

## Two points of the review of b1

- [x] `parts_are_counted` (`steps.rs`): the memory of `parts` in `difference_bytes`
- [x] A rename in a line that breaks again: `name_before` looks past a fault behind the member, so the sentence of b1 holds. Test beside `a_change_stays_in_a_line_that_breaks_again`, in `usage_bulk.rs`

## End

- [x] `benches/overlay.rs`: `marks` and `now` on a chunk without touched records; a set of 1,000,000; `edits` over 1 GB; the known costs of b1
- [x] Each guard taken out once, and its test fails
- [x] All checks, the merge of `origin/main`, all checks again, one push, the report

# bigjson phase 3, package b1: task list

**Package:** "Package b1: Single changes and steps" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-b1-changes`.

**Goal:** a list of single changes with undo, redo, revert and discard, and the overlay that it makes, right in every order and nesting.

**Files:** `CORE/src/overlay/changes.rs` (the interface), and in `CORE/src/overlay/changes/`: `join.rs` (the splices of a part of the file, and how new ones join them), `steps.rs` (the list, its steps, undo, redo, revert, discard), and four that the map does not name: `sorted.rs` (the sorted sets), `read.rs` (finds values and neighbours in a text of any size), `single.rs` (what one change does), `laid.rs` (`Laid` and `Differs`). `bulk.rs`, `edits.rs` and `paths.rs` are the stubs for b2. Tests: `CORE/tests/usage_overlay.rs`, and unit tests beside what cannot be seen from outside.

## Decisions left to the package

- **The form of the sorted sets:** chunks of `Arc`. A set is a list of blocks of at most 256 entries. A step copies the list of blocks and the block that it changes, some tens of KB for 100,000 entries, and gives the old ones back when no reader holds them. A persistent tree would keep a path of nodes for each step.
- **How far a revert folds again:** only the changes whose records overlap with that of the reverted one, and those that overlap with these, and so on, from the oldest of them on. Records nest and never overlap in another way, so what lies outside does not notice. A rename of a member on the screen depends on all names of its object, so its reach is the whole object.
- **"Is this name taken" above 64 MiB:** a scanner answers, for objects of every size. It reads the names of the object as it looks now, in pieces. `act` is called for objects up to `NESTED_INDEX_ABOVE_BYTES`; above it the places of the names come from the same scanner, so all members with the old name are renamed there, too.

## Further decisions

- **Three sets.** Splices of values and names; records marked deleted; new records in groups, one group for each record that they follow. Commas are worked out when a record around them is read, from what stood beside each record in the file when it was changed. So the order in which neighbours are deleted does not matter.
- **A change stays with its value, not with the way to it** (spec 10: "A change belongs to the bytes it touches"). When it is made, the change notes which value its path leads to: the one that starts at an offset of the file, or at an offset in the text that another change has brought. Each new text knows which part of it came with which change, so the value is found again wherever it is by then. A new value goes on being the one whose place it took. If the value is not there, the change rests. If the line is broken again, the change stays all the same.
- **A rename that is made again** gives its new name to the member that it was about, and to all with the name that this one has now.
- **A text that is brought again** is put in also when it differs from the one before only in spacing: later changes can belong to it.
- **What a change swallows.** A new value takes away the splices, deleted marks and new records inside the old one. The step keeps them, so undo brings them back.
- **An edit of a new record from the record around it** changes the text of the new record.
- **A new record that is deleted** is gone from the list of new ones; `deleted()` counts records of the file. Undo or revert brings it back to its place.
- **A record that was inserted after a new one stays** when that one is reverted: it is no edit of it. A duplicate keeps the text that it had when it was made. A broken record is not duplicated (decision 14; UI reference, the menu of a record).
- **Doubled names.** A rename of a member on the screen renames all members with its name, as a rename through a path does (spec 10). Set, replace and delete of a record on the screen change that record.
- **A container whose record or value is gone** says that all of its records are deleted. An edit in it is refused: `IsDeleted` under a record marked deleted, `ContainerGone` under a replaced value.
- **A value above 64 MiB** can be replaced. A record above it is looked at up to the end of the value only, so a fault behind it does not refuse the change.
- **Spacing.** The style is that of the record. When it tells nothing (a number, an empty list), that of the list around it.
- **`needs_last_record`** is `true` only when the file has no line end at its end. With one, growth never touches a change.
- **`Seen`.** Every entry has the hash of the bytes around it. A change that swallows older ones, and a revert, compare these first; when they differ, the answer is `Changed`.
- **The way to one of several members with the same name** in `changed` is that to all of them: a path cannot say which it means.

## Task 1: single changes and splices (`usage_overlay.rs`)

- [x] `an_edit_shows_from_both_sides`: set in a zoomed list, look at the record around it; the other way round; both edited, `changed` with the path of each
- [x] `edits_of_edits_join`: set `a` to an object, set a value in it, rename a key in it, remove it; the text of a plain model after each
- [x] `a_deleted_owner_closes_what_is_inside`: a container in a value that is replaced, deleted; `path_after` is `None`, all is deleted, no panic
- [x] `an_edit_of_a_deleted_record_is_refused`: the record; a value in it through a zoomed list; `IsDeleted`
- [x] `a_new_record_stands_at_its_place`: after a record, at the start, after a new one, in an empty container, twice at one place; the order; the ids; no number twice, also after undo
- [x] `a_duplicate_is_a_copy_of_now`: of an edited record; of a new one; 16 MiB, one byte more
- [x] `objects_take_no_new_record`: `IsObject`; `IsOneValue`
- [x] `a_member_can_be_renamed_and_deleted`: rename, a name that is there, delete, set
- [x] `a_broken_record_is_replaced_or_deleted`: `IsBroken` for set, rename and duplicate; done; done
- [x] `the_first_mebibyte`: 1 MiB, one byte more; for a text and a name
- [x] added, `doubled_names_follow_the_rule`: set, rename, from both sides
- [x] added, `a_new_text_is_spaced_like_its_place`: lines, a pretty document, a number in a list, the start, an empty list
- [x] added, `commas_go_with_deleted_items`: first, middle, last, only, runs in every order, with new ones between; the text of the record around them
- [x] added, `an_object_above_64_mib_can_be_renamed`: the first of doubled names is set, all are renamed, a name that is there
- [x] added, `white_space_is_not_copied_without_end`, `a_fault_stays_as_it_is`: 4 KiB between two records and one byte more; a list and an object with a syntax error behind their last good record
- [x] added, `a_place_that_does_not_fit_is_refused`: hostile ids, paths, containers
- [x] Commit `feat: join edits into splices, and undo, redo and revert them`: the three sets and the steps need each other to compile

## Task 2: steps

- [x] `undo_and_redo_walk_the_states`, `a_new_step_ends_redo`, `reverting_an_insert_takes_its_edits`, `a_change_without_its_target_rests`, `a_step_costs_what_it_changes`, `the_list_has_a_limit`, `what_differs_is_what_was_changed`, `a_change_remembers_its_place` (in `steps.rs`: only b2's `edits` shows a `Seen`), `prepare_changes_nothing`: inputs and results as in the plan
- [x] added, `the_list_says_what_was_done`: every kind of entry; texts of 400 characters and one more
- [x] added, `growth_keeps_what_it_does_not_touch`: `needs_last_record` with and without a line end; marks of a chunk that has grown
- [x] added, `a_file_that_changes_is_noticed`: cut, or changed in place, between two steps
- [x] added, `a_step_can_be_stopped_while_it_reads`, `a_record_whose_end_is_not_known_can_be_changed`: the signal comes in the middle of a record of 24 MiB; a list that the index is still in
- [x] added, `a_long_past_is_let_go`: a reader that held the first moment of very many lets go

## Task 3: a model

- [x] added, `random_steps_do_what_a_model_does`: random lines and documents, random steps of all kinds with undo, redo, revert and discard. The model keeps a tree of plain texts and applies the list from the start. After each step every record of every container, `marks`, `inserted`, `deleted`, `touched_since` and `differs_from` are compared
- [x] added, `joined_edits_are_those_of_a_string` (in `join.rs`): splices of splices against a plain string
- [x] added, in `laid.rs`: `marks_do_not_depend_on_the_chunks` (chunks of 1 to 40 bytes, with an index, with a part of it, without), `a_record_with_too_many_changes_is_a_row` (1,000,000 places and one more)
- [x] Commit `test: compare single changes with a model`

## After the review

- [x] `a_large_record_behind_an_edit_hides_nothing`: the holder of a place is found also when the record behind it is above 4 MiB; half of the random cases use a container that answers with one record at a time
- [x] `a_read_ends_only_with_the_text` (`overlay.rs`, by the word of the coordinator): `Current::read_at` fills the buffer
- [x] `a_change_stays_with_its_value`, `a_change_stays_with_the_text_that_brought_its_value`, `a_change_stays_in_a_line_that_breaks_again`; the model finds values by what they are, and not by paths
- [x] `a_list_from_before_the_growth_can_be_changed`: the bytes around a change are read through the container of the file
- [x] The guards without a test: `a_revert_that_cannot_read_changes_nothing`, `shared_memory_counts_once`, `a_change_is_not_made_again_in_a_list_that_is_gone`, `doubled_names_change_their_meaning_above_64_mib`, `a_name_in_its_longest_form_is_found`, and more in `a_new_step_ends_redo`, `growth_keeps_what_it_does_not_touch`, `what_differs_is_what_was_changed`

## End

- [x] Each guard taken out once, and its test fails
- [x] All checks, the merge of `origin/main`, all checks again, one push, the report

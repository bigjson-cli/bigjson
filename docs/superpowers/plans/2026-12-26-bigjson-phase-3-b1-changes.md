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
- **What a change swallows.** A new value takes away the splices, deleted marks and new records inside the old one. The step keeps them, so undo brings them back.
- **An edit of a new record from the record around it** changes the text of the new record.
- **A new record that is deleted** is gone from the list of new ones; `deleted()` counts records of the file. Undo or revert brings it back to its place.
- **A record that was inserted after a new one stays** when that one is reverted: it is no edit of it. A duplicate keeps the text that it had when it was made. A broken record is not duplicated (decision 14; UI reference, the menu of a record).
- **Doubled names.** A rename of a member on the screen renames all members with its name, as a rename through a path does (spec 10). Set, replace and delete of a record on the screen change that record.
- **A container whose record or value is gone** says that all of its records are deleted. An edit in it is refused: `IsDeleted` under a record marked deleted, `ContainerGone` under a replaced value.
- **A value above 64 MiB** can be replaced. A record above it is looked at up to the end of the value only, so a fault behind it does not refuse the change.
- **Spacing.** The style is that of the record. When it tells nothing (a number, an empty list), that of the list around it.
- **`needs_last_record`** is `true` only when the file has no line end at its end. With one, growth never touches a change.
- **`Seen`.** Every entry has the hash of the bytes around it, from the change that first touched them. A change that swallows older ones, and a revert, compare these first; when they differ, the answer is `Changed`.

## Task 1: single changes and splices (`usage_overlay.rs`)

- [ ] `an_edit_shows_from_both_sides`: set in a zoomed list, look at the record around it; the other way round; both edited, `changed` with the path of each
- [ ] `edits_of_edits_join`: set `a` to an object, set a value in it, rename a key in it, remove it; the text of a plain model after each
- [ ] `a_deleted_owner_closes_what_is_inside`: a container in a value that is replaced, deleted; `path_after` is `None`, all is deleted, no panic
- [ ] `an_edit_of_a_deleted_record_is_refused`: the record; a value in it through a zoomed list; `IsDeleted`
- [ ] `a_new_record_stands_at_its_place`: after a record, at the start, after a new one, in an empty container, twice at one place; the order; the ids; no number twice, also after undo
- [ ] `a_duplicate_is_a_copy_of_now`: of an edited record; of a new one; 16 MiB, one byte more
- [ ] `objects_take_no_new_record`: `IsObject`; `IsOneValue`
- [ ] `a_member_can_be_renamed_and_deleted`: rename, a name that is there, delete, set
- [ ] `a_broken_record_is_replaced_or_deleted`: `IsBroken` for set, rename and duplicate; done; done
- [ ] `the_first_mebibyte`: 1 MiB, one byte more; for a text and a name
- [ ] added, `doubled_names_follow_the_rule`: set, rename, from both sides
- [ ] added, `a_new_text_is_spaced_like_its_place`: lines, a pretty document, a number in a list, the start, an empty list
- [ ] added, `commas_go_with_deleted_items`: first, middle, last, only, runs in every order, with new ones between; the text of the record around them
- [ ] added, `an_object_above_64_mib_can_be_renamed`: the first of doubled names is set, all are renamed, a name that is there
- [ ] added, `a_place_that_does_not_fit_is_refused`: hostile ids, paths, containers
- [ ] Commits `feat: join edits into splices`, `feat: insert, duplicate and delete records`

## Task 2: steps

- [ ] `undo_and_redo_walk_the_states`, `a_new_step_ends_redo`, `reverting_an_insert_takes_its_edits`, `a_change_without_its_target_rests`, `a_step_costs_what_it_changes`, `the_list_has_a_limit`, `what_differs_is_what_was_changed`, `a_change_remembers_its_place` (in `steps.rs`: only b2's `edits` shows a `Seen`), `prepare_changes_nothing`: inputs and results as in the plan
- [ ] added, `the_list_says_what_was_done`: every kind of entry; texts of 400 characters and one more
- [ ] added, `growth_keeps_what_it_does_not_touch`: `needs_last_record` with and without a line end; marks of a chunk that has grown
- [ ] added, `a_file_that_changes_is_noticed`: cut, or changed in place, between two steps
- [ ] added, `a_long_past_is_let_go`: a reader that held the first moment of very many lets go
- [ ] Commit `feat: undo, redo and revert changes`

## Task 3: a model

- [ ] added, `random_steps_do_what_a_model_does`: random lines and documents, random steps of all kinds with undo, redo, revert and discard. The model keeps a tree of plain texts and applies the list from the start. After each step every record of every container, `marks`, `inserted`, `deleted`, `touched_since` and `differs_from` are compared
- [ ] added, `joined_edits_are_those_of_a_string` (in `join.rs`): splices of splices against a plain string
- [ ] Commit `test: compare single changes with a model`

## End

- [ ] Each guard taken out once, and its test fails
- [ ] All checks, the merge of `origin/main`, all checks again, one push, the report

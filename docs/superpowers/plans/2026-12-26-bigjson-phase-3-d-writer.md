# bigjson phase 3, package d: task list

**Package:** "Package d: The writer" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-d-writer`.

**Goal:** Save and Save as write a complete, right file or change nothing.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan. Each guard is taken out once by hand at the end, and a test has to fail. `CORE` is `crates/bigjson-core`.

## Decisions left to the package

- **The size of a part** is 1 MiB. The old file is read in parts of that size from its start, also where records are deleted, and the new bytes are collected up to that size. So the number of calls does not depend on the number of changes.
- **Neither `clone_file` nor `copy_file_range`.** Every byte is needed here: the lines are counted, each part gets a hash, and the watch is told each part. A document could do without the counting, but not without the hash.

## Decisions on the way

- **The hash of a part** is SipHash with a random key (`RandomState`), 4 GB a second here. It is only compared within one save, and nobody outside knows the key. SHA-256 would cost more than the copy. It is made only when a look can find growth or a new name and call it no change: for a save in place with `may_grow`, and for Save as.
- **What a look is** stands in one place, `save/replace/look.rs`: the handle, the path, the handle again, then `compare`. Save and Save as ask the same questions in another way: Save as never uses the path of the old file.
- **What was done before the copying began** needs no second reading: the bytes were copied after it. So the state that counts is the one after the opening for appending.
- **The second reading tells `progress` the same numbers again.** It can take long, and `cancel` is asked in it.
- **When the last record had no line end and a change touches it**, growth is `Changed` here, too (decision 37), whatever `may_grow` says. Otherwise the new bytes would continue another record.
- **Save as takes the bytes that the file had when it was opened**, never appended ones. When only the entry of the old file has changed meanwhile (it was deleted or renamed), the copied part is read once more.
- **A new file of Save as** is no more open to others than the old one: its bits are those of every new file, less what the old file does not give.
- **A second name of our own**: a crash of an export or a Save as between "has its name" and "lost its temporary name" leaves a complete file with two names. Such a name is deleted in `Clear` and does not count in `Allow`.
- **The error of a step**: for the looks at the old file `read_failed`, for all others `write_failed` or `no_space`.
- **What a test lets fail** beside the steps (the lock, the owner, the opening for appending, the flush, the pause, the number in a name) are functions in a `System`, private to `save`.
- **`cancel` is asked right after each step was told**, and in the second reading. So a cancel in `before` begins nothing more.
- **400 saves of a growing log** run in an optimized build; without optimization 20, and `a_time_that_moves_before_the_size` does on purpose what they meet by chance.
- **A quiet change before the first look** cannot be found by it, so `a_change_in_place_is_found` tries it from `Allow` on.

## Task 1: what is written

Files: `CORE/src/save/replace.rs`, `CORE/src/save/replace/`, `CORE/src/save/target.rs`, `CORE/src/source.rs`, `CORE/src/jsonl.rs`, `CORE/src/jsonl/{counted,index}.rs`, `CORE/tests/usage_replace.rs`.

- [x] `one_value_changes_and_every_other_byte_stays`: 5 MB of odd lines; no line end at the end; a record of 70 MiB; a pretty document; a document with a syntax error at its end; one splice in each; every other byte is the same
- [x] `no_change_is_the_same_file`: no edits; the same bytes
- [x] `edits_at_the_borders`: at 0, at the end, two empty ones at one place, one over a border of the parts; the model
- [x] `a_file_without_a_last_line_end`: insert after the last, delete the last; still none
- [x] `places_are_translated`: `wanted` before, in, at the end of and behind splices, new records, 100,000 of them; the model
- [x] `the_lines_are_counted_on_the_way`: random lines, blank ones, `\r\n`, no last end, lines of 3 MiB; the same index as a new `Lines`
- [x] added, `counted_lines_of_another_file_are_not_used`: another start, another size; the lines are read
- [x] added, `a_count_does_not_depend_on_the_parts` (unit): small chunks, every cut of the bytes; the same index
- [x] `the_progress_adds_up`: 10 MiB; goes up, ends with the size
- [x] added, `edits_that_cannot_be`: not in order, behind the end; `internal`, nothing changes
- [x] Commits `feat: count lines while they are written`, `feat: write a file with its changes`

## Task 2: every step fails

Files: as task 1.

- [x] `a_fault_at_any_step_changes_nothing`: an I/O error at each of `SaveStep::ALL` up to `Rename`, `Write` at the first, a middle and the last part; same bytes, inode, time, mode; no other entry; the code
- [x] `a_fault_after_the_rename_is_no_fault`: at `SyncFolder`, at `LookBack`; the new file
- [x] `a_cancel_at_any_step_changes_nothing`: up to `CompareAgain` `Cancelled`; from `LastLook` on saved
- [x] `a_refusal_at_the_last_moment`: the error of `last_moment`; nothing has changed
- [x] `a_real_full_disk`: a `tmpfs` of 8 MB; `NoSpace`, nothing has changed
- [x] `too_little_room_is_told_before`: one byte below; at the size; `TooLittleSpace` with both numbers; saved
- [x] added, `the_steps_come_in_their_order`: a save without growth; each step once, in the order of `ALL`

## Task 3: the file changes while it is saved

- [x] `a_change_in_place_is_found`, `a_change_while_the_last_moment_waits`, `the_last_moment_comes_once`, `a_quiet_change_before_the_save`, `another_file_takes_the_name`, `a_change_and_a_line_during_the_save`, `a_line_and_later_a_quiet_change`, `a_rewrite_and_a_line_at_the_last_look`, `a_log_that_grows_is_not_changed`, `a_changed_right_is_no_change`, `what_is_written_too_late_is_told`, `the_file_is_cut`, `the_file_grows`, `the_name_is_taken_away`, `somebody_takes_the_temporary_name`: input and result as in the phase plan
- [x] added, `a_last_record_that_goes_on`: no line end at the end, a change in the last record, growth; `Changed`. A change before it: saved
- [x] added, `a_file_of_a_lower_layer`: an overlay file system, when the test may mount one

## Task 4: a kill at every step

Files: `CORE/tests/replace_kill.rs`, `CORE/src/save/target.rs`.

- [x] `a_kill_at_any_step_leaves_the_old_or_the_new_file`, `the_next_save_clears_up`, `a_leftover_does_not_block_a_save`, `nobody_takes_a_new_temporary_file` (unit), `a_lock_that_cannot_be_had` (unit), `a_running_export_keeps_its_file`, `a_temporary_file_in_use_stays`, `only_our_leftovers_go`: as in the phase plan
- [x] added, `a_second_name_of_a_crash_goes`: a leftover that is a second name of the file itself; saved
- [x] Commits `feat: name each step of a save`, `test: fail, change and kill at every step of a save`

## Task 5: links, rights, Save as

- [x] `a_link_stays_a_link`, `two_names_are_refused`, `the_bits_stay`, `a_protected_file_is_refused`, `the_owner_stays`, `save_as_leaves_the_old_file`, `save_as_of_a_lost_file`: as in the phase plan
- [x] added, `a_closed_folder_is_refused`: mode 0555; `CannotReplace`
- [x] added, `a_new_file_is_no_more_open_than_the_old_one`
- [x] Commit `feat: save under another name`

## Task 6: the points of the review of pull request 125

- [x] S1: a name that is given is known as given until the last call to the disk has returned
- [x] S2: `Clear` takes every leftover for the same target, also one of an export; an export itself clears nothing. So the leftover of an export goes with the next save under that name, and otherwise stays
- [x] S3: the five were the reason "it is a folder", the bits of a file that takes the place of a link, `create_new`, the next try after a name that is taken, and the folder of a path without one. Each has a test in `target.rs`
- [x] N1, N2: a link that leads on through `/proc`, or lies in `/dev` itself, is never replaced: `a_link_through_the_system_is_not_replaced`
- [x] N3: read 11a against `target.rs`; the finding is in the report

## At the end

- [x] `CORE/benches/save.rs`: 1 GB, one change, a change in every record, a plain copy with the same flush, the time of each step
- [x] Take each guard out once, see its test fail, put it back
- [x] The table "step × fault"
- [x] All checks, one push, the report

## After the review

- [x] Must 1: after the rename only device and inode are compared: `a_line_that_comes_right_after_the_rename`. Such a line is in the new file, so it is not late
- [x] Must 2: a save waits until the tick of the file's last change is over, before it reads and before a second reading; 2 s for a time in whole seconds, else 20 ms. `SaveWatch::wait` is told each part of it. `a_change_in_the_same_tick_is_found`, `the_wait_for_the_clock`; and all of `usage_replace` on an ext4 with whole seconds
- [x] Must 3: the words of `saving.own_name`
- [x] Must 4: a mix of two states in Save as, in `save_as_of_a_lost_file`
- [x] Should 1: a change that came with a line at the last moment is looked for after the rename: `a_change_and_a_line_at_the_last_moment`
- [x] Should 3: `a_leftover_that_can_only_be_read_goes`
- [x] Should 5: the group stays, or it and all others get only what both had: `the_group_stays_or_loses_its_rights`, `the_bits_without_the_group`. The same for a new file of Save as
- [x] Should 7: a byte-order mark in `a_last_record_that_goes_on`

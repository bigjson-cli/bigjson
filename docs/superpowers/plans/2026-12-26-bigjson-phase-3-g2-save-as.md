# bigjson phase 3, package g2: task list

**Package:** "Package g2: Save as, copies and sessions" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-g2-save-as`, on top of `claude/p3-g1-save`.

**Goal:** Save as, no save into a file that bigjson will delete, and a session that follows its file.

**Files:** `PROG/src/files/{save_as,restore,save}.rs`, `PROG/src/session/save_as.rs`, `PROG/src/server/testing.rs`, `PROG/src/session/requests.rs` (`Context::stub` goes), `PROG/tests/save_as.rs`, `texts/saving.toml`. **Places outside of them,** each a few lines: `PROG/src/files/hub.rs` and `PROG/src/files.rs` (a path that a save is just giving a file is opened by nobody), `PROG/src/files/watch.rs` (whether the bytes of a file are still those that were opened), `PROG/src/saved_sessions.rs` (whether a path lies in the folder of a session), `PROG/src/session/save.rs` (what both requests do), `PROG/tests/requests.rs` (the stub goes).

## Decisions left to the package

- **The sentences for each kind of copy.** One for each reason why bigjson deletes the copy, so that the user knows what would be lost:

| Copy | Sentence |
|---|---|
| Piped data that still arrives | `This is a copy of piped data that is still arriving. Use Save as.` |
| Piped data in no session | `This is a copy of piped data, and it is deleted when bigjson ends. Use Save as.` |
| A dropped file in no session | `This is a copy of a dropped file, and it is deleted after 7 days. Use Save as.` |
| A dropped file in a session | `This is a copy of a dropped file, and it is deleted when you close the file. Use Save as.` |
| A file of which the session has a copy of its own | `This copy will be deleted, because the session has a copy of its own. Use Save as.` |
| A file in another folder of bigjson, such as the copy of a session that is not open | `This file is in a folder of bigjson. Use Save as.` |

## Further decisions

- **One way for both.** Save as goes through the same steps as Save, with another goal. What differs: what may refuse it, the path of the new file, and the place in the session.
- **What the target may not be,** asked before a byte is written and once more at the last moment: the file itself (`cannot_replace`), another file that is open here, by device and inode (`write_failed`), one that another program has locked (`locked`), a folder, and anything in a folder of bigjson: its copies, its indexes, its settings, the folder of a session.
- **Between the last moment and the hub** the path is noted in the hub. Whoever opens it meanwhile waits until the new file is there, and a second Save as to the same path is refused. So no two open files ever have one path.
- **The own path** may be the target when no file is there any more (decision 11 of the owner). The new file takes the name only if it is still free: `overwrite` does not count there.
- **Never `busy`.** The request has no `force`. Lines that were appended before the save began are saved, too; later ones stay in the old file.
- **Piped data that still arrives.** The new file has what had come when the save began. The old file is closed, and as with every close that ends the reading and deletes the copy. So all tabs get `save.late`: what comes later is in no file. No other Save as sends it, because the old file is still there with all of it.
- **Undo** is empty after Save as, as after Save (spec, section 10). What is changed from then on can be undone in the new file.
- **In the session** the entry gets the new path, a new key and the origin of a file that the user has named. With a new key nothing that is kept of the old file is touched before the state with the new one is on the disk: a kill in between leaves the session with the old file and all of its indexes. A missing file of the session that had the path of the target goes out of it: its file was replaced.
- **When nobody can read the new file** after the rename, the old one is closed, as after Save, and the session has the new path as a missing file with the reason. The path is free in the same step as the answer, so it can be opened at once.
- **The kind** goes into the session when the new name speaks for another one, such as `a.jsonl` saved as `a.json`.
- **The new path** comes first in the list of recent files, as after opening it.

## Task 1: Save as

Tests in `tests/save_as.rs`, inputs and results as in the phase plan unless said here.

- [x] `save_as_moves_the_file`: also the bytes and the time of the old file, places, undo and a second tab; the events in their order
- [x] `a_target_that_is_opened_meanwhile`
- [x] `save_as_with_nothing_pending`
- [x] added: `every_fault_keeps_both_files`: each step up to the rename fails; both files, the changes and undo are as before
- [x] added: `a_save_as_can_be_stopped`; `nothing_changes_during_a_save_as`; `two_files_to_one_path`; `a_target_that_is_opened_at_the_rename`
- [x] added: `odd_targets`: a link to a file, to nothing, to a folder; 255 bytes and one more; another file system; a folder; a second name of the file itself; a file that another program has locked; no name at the end
- [x] added: `a_file_that_is_gone_or_changed`: deleted (also onto the own path), replaced, changed in place; a file that grows
- [x] added: `the_new_file_is_watched`; `a_new_file_that_nobody_can_read`
- [x] added on the way: `some_targets_are_refused`, `a_target_that_was_just_read`, `nothing_of_the_old_file_stays`, and beside the code `a_path_is_taken_once`
- [x] Commit `feat: save under another name`

## Task 2: copies

- [x] `piped_data_is_saved_elsewhere`, `a_dropped_copy_is_saved_elsewhere`, `a_file_with_a_copy_in_the_session`, `a_session_is_made_while_a_save_writes`
- [x] added: `a_target_in_a_folder_of_bigjson`: the folder of copies, a session, also through a link; `a_link_to_a_copy`
- [x] added on the way: `piped_data_that_arrives_during_the_save`, `a_copy_becomes_an_old_one_while_a_save_writes`
- [x] Commit `feat: never save into a copy that goes away`

## Task 3: sessions

- [x] `a_session_follows_a_save`, `a_kill_after_the_rename`
- [x] added: `a_target_that_is_missing_in_the_session`; `a_kill_at_any_step_of_a_save_as`
- [x] added on the way: `a_session_takes_the_new_file`, `the_kind_stays`, and beside the code `a_full_session_keeps_all_when_a_file_moves`
- [x] Commit `feat: follow a saved file in the session`

## Measured

With the release program on 4 processors, a file of about 45 MB with one changed value, saved over a file that is there in about 75 ms.

- **430 times `SIGKILL`** at a random moment of a Save as or up to 2.4 s after it began: the old file had the same bytes and the same time each time, the target was the one of before or the whole new one, at most one temporary file was left, and the session named the old file, or the new one when that was there.
- **25 times Save as of piped data that never stops:** the new file was the exact start of what had come, and all tabs were told that the rest is in no file.

## At the end

- [x] The real program: `SIGKILL` at random moments of a Save as, many times; the borders by hand
- [x] Take each guard out once and see a test fail
- [x] Join `claude/p3-g1-save`; all checks; one push; the report

## After the review

- [x] A file that is closed right after Save as does not come back into the session: `a_file_that_is_closed_right_after`
- [x] A save that is still ending gives only its own path back: `a_second_save_as_keeps_its_path`
- [x] The secret of the user, in the data folder, is no target: `a_target_in_a_folder_of_bigjson`
- [x] A folder that is moved away during the save is told as the system tells it (one line in `CORE/src/save/target.rs`): `a_folder_that_goes_away_during_the_save`, `a_new_file_that_is_gone`
- [x] Guards that had no test: `a_target_that_becomes_a_link`, `no_folder_of_ours_is_for_the_user`, `nothing_more_is_kept_of_a_file_that_has_moved`
- [x] Join `claude/p3-g1-save` with `main` in it; all checks; one push
- [x] A missing file that was replaced goes, too, when the new one is closed at once: `a_missing_file_that_was_replaced_goes`
- [x] Join `claude/p3-q-quitting` and `main`, with a test for both packages: `leaving_asks_for_a_save_as_without_changes`

## Over f2 and p

`tests/save_seams.rs`: what runs while the new file takes the place of the old one, each for Save and for Save as.

- [x] Every tab shows the saved file with the right count and an empty list of changes, also one that was counting: `a_view_that_counts_while_the_file_is_swapped`
- [x] An export keeps the state that it began with, also the changes that were undone before the save, and the columns of its table: `an_export_with_changes_goes_on_over_a_save`
- [x] The previews are of one state, or say that their list is gone: `a_preview_over_a_save_is_refused`, `a_preview_beside_a_save_is_of_one_state` (Save only)
- [x] The fields and the columns are those of the saved file: `the_fields_after_a_save_are_those_of_the_saved_file`
- [x] A sample of the old file holds no save up, and ends with that file: `a_sample_of_the_old_file_holds_no_save_up`. After Save the old file is held for 10 s, for the look at late lines
- [x] A yes stops an export with changes: `a_yes_stops_an_export_with_changes` in `tests/switching.rs`, `an_export_with_changes_ends_with_it` in `tests/quitting.rs`
- [x] Join `main` with f2 and p; all checks; one push

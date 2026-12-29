# bigjson phase 3, package g2: task list

**Package:** "Package g2: Save as, copies and sessions" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-g2-save-as`, on top of `claude/p3-g1-save`.

**Goal:** Save as, no save into a file that bigjson will delete, and a session that follows its file.

**Files:** `PROG/src/files/{save_as,restore,save}.rs`, `PROG/src/session/save_as.rs`, `PROG/src/server/testing.rs`, `PROG/src/session/requests.rs` (`Context::stub` goes), `PROG/tests/save_as.rs`, `texts/saving.toml`. **Places outside of them,** each a few lines: `PROG/src/files/hub.rs` and `PROG/src/files.rs` (a path that a save is just giving a file is opened by nobody), `PROG/src/files/watch.rs` (whether the bytes of a file are still those that were opened), `PROG/src/session/save.rs` (what both requests do), `PROG/tests/requests.rs` (the stub goes).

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
- **When nobody can read the new file** after the rename, the old one is closed, as after Save, and the session has the new path as a missing file with the reason.
- **The new path** comes first in the list of recent files, as after opening it.

## Task 1: Save as

Tests in `tests/save_as.rs`, inputs and results as in the phase plan unless said here.

- [ ] `save_as_moves_the_file`: also the bytes and the time of the old file, places, undo and a second tab; the events in their order
- [ ] `a_target_that_is_opened_meanwhile`
- [ ] `save_as_with_nothing_pending`
- [ ] added: `every_fault_keeps_both_files`: each step up to the rename fails; both files, the changes and undo are as before
- [ ] added: `a_save_as_can_be_stopped`; `nothing_changes_during_a_save_as`; `two_files_to_one_path`; `a_target_that_is_opened_at_the_rename`
- [ ] added: `odd_targets`: a link to a file, to nothing, to a folder; 255 bytes and one more; another file system; a folder; a second name of the file itself; a file that another program has locked; no name at the end
- [ ] added: `a_file_that_is_gone_or_changed`: deleted (also onto the own path), replaced, changed in place; a file that grows
- [ ] added: `the_new_file_is_watched`; `a_new_file_that_nobody_can_read`
- [ ] Commit `feat: save under another name`

## Task 2: copies

- [ ] `piped_data_is_saved_elsewhere`, `a_dropped_copy_is_saved_elsewhere`, `a_file_with_a_copy_in_the_session`, `a_session_is_made_while_a_save_writes`
- [ ] added: `a_target_in_a_folder_of_bigjson`: the folder of copies, a session, also through a link; `a_link_to_a_copy`
- [ ] Commit `feat: never save into a copy that goes away`

## Task 3: sessions

- [ ] `a_session_follows_a_save`, `a_kill_after_the_rename`
- [ ] added: `a_target_that_is_missing_in_the_session`; `a_kill_at_any_step_of_a_save_as`
- [ ] Commit `feat: follow a saved file in the session`

## At the end

- [ ] The real program: `SIGKILL` at random moments of a Save as, many times; the borders by hand
- [ ] Take each guard out once and see a test fail
- [ ] Join `claude/p3-g1-save`; all checks; one push; the report

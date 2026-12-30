# bigjson phase 3, package g1: task list

**Package:** "Package g1: Save in the server" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-g1-save`.

**Goal:** Save from the page: refused when it must be, safe at every step, and afterwards every tab is where it was.

**Files:** `PROG/src/files/{save,watch}.rs`, a new `PROG/src/files/save/`, `PROG/src/session/save.rs`, `PROG/src/server/{work,testing}.rs`, `PROG/tests/{saving,watch}.rs`. **Places outside of them,** each a few lines: `CORE/src/save/replace.rs` and `CORE/src/source.rs` (the lock on a file with a temporary name), `CORE/src/jsonl.rs` (an index that was counted while writing takes the place of the kept one), `PROG/src/stages.rs` (the lists that have stages), `PROG/tests/requests.rs` and `PROG/tests/support/server.rs` (the real save where a stand-in was, and a folder that outlives a killed server), `PROG/src/files/hub.rs` (an event for each tab, the end of the views of a file that stays), `PROG/src/files/restore.rs` (where the lists are after a save), `PROG/src/files/switch.rs` (a session that waits for its turn holds nobody up), `PROG/src/session/tab.rs` (the progress of a save is joined for a tab that reads nothing).

## Decisions left to the package

- **How the old state's handles go when a slow reader holds them.** The old `File` lives as long as somebody has it: an export, a window that is being read, a request. The save keeps it for 10 seconds and then lets go. Nothing is closed by force: the last one who has it closes it, and until then it reads the old bytes.
- **Whether `save.progress` is sent before `done` for a small file.** Yes, one, as soon as the save is about to write. The other tabs tell on it what they show (`view.hint`), and the tab that hears `saving` knows by it that another tab was faster.

## Further decisions

- **Where the records are.** The writer translates offsets that are known before it begins. But the other tabs name their places only when they hear of the save. So the server notes each change that goes to the writer (a few bytes for each) and translates at the end what the views say then.
- **A deleted anchor** leads to the record below it that is left, a new one included, else to the one above.
- **At the last moment** the save takes the session that is open then, and holds `in_one_step` and `steps` until the new file is in the hub. Whoever changes the session waits for `in_one_step` without a place in the line, so a disk that hangs at the rename holds up only that change, and no close or opening of another file.
- **A look at the disk while a save runs** holds `steps`. So it never compares the new file with the old state, and our own save is no change.
- **A refusal `changed`** comes after `file.changed`: the look that finds it tells the tabs first.
- **`busy` for a file that has grown** goes by all growth since this state of the file was opened, as the protocol says, also when it rests now.
- **After the rename nothing is a failure of the save.** When the new file cannot be taken in, it is read again from its path. When that fails, too, the file is closed, and in a session it is missing with the reason: its changes are in the file and must not come back.
- **A save with nothing pending** writes nothing, ends the views, answers, and tells `done` in all tabs.
- **At most 4 saves run at once.** The others wait and can be stopped.

- **A file that a save has found to be changed**, although its size and time say no, stays changed until it is read again, and Save as is not offered for it: a look at the disk would call it the same.

## Task 1: save

Tests in `tests/saving.rs`, inputs and results as in the phase plan unless said here.

- [x] `a_saved_value_is_in_the_file`, `every_fault_keeps_the_changes`, `a_save_can_be_stopped`, `nothing_changes_while_saving`, `progress_is_told_ten_times_a_second`, `after_a_save_all_is_one_file`, `a_failed_look_after_the_rename`, `a_save_goes_on_without_its_tab`, `a_save_of_nothing`, `a_disk_that_hangs` (also with a switch of the session and closes), `the_real_edits_are_written`, `windows_says_no`
- [x] added: `a_panic_ends_a_save`: a panic before the rename and after it; `done` in all tabs, and the next save goes through
- [x] added: `the_state_after_a_save_begins_one_higher`: `rev` and the numbers of the changes over saves, reloads and steps
- [x] added: `a_leftover_that_was_saved_stays`: a leftover is saved in place, then an export onto its target; it stays
- [x] added: `an_index_of_the_old_file_is_not_believed`: the same size, time and ends, other lines between
- [x] added: `what_is_asked_during_a_save`: `record.get`, `profile.get`, `container.find`, `change.list` during a save and after it
- [x] Commit `feat: save a file in its place`
- [x] `anchors_find_the_same_record`, `a_million_records_are_saved`
- [x] added: `places_after_a_save_are_those_of_a_model`: random changes and hints, against the new file
- [x] added: `stages_follow_a_save`: the stages of lists, with and without a session
- [x] added: `a_hint_during_a_save_counts`
- [x] Commit `feat: lead each tab back to its place after a save`

## Task 2: the disk

- [x] `a_changed_file_is_not_saved`, `a_change_that_nobody_noticed`, `a_file_that_grows_is_asked_about`, `the_watcher_knows_our_own_save`, `changes_on_a_changed_file`, `a_change_while_a_step_is_prepared`
- [x] Commit `feat: tell a save about a file that has changed`
- [x] `what_comes_too_late_is_told`
- [x] Commit `feat: tell what another program writes too late`

## Task 3: a kill

- [x] The real program, `SIGKILL` at each step of a save, many times; the file is the old or the new one, whole, and the next save clears up

## Added on the way

- [x] `a_fault_behind_the_rename_is_none`, `a_save_that_waits_can_be_stopped`, `without_a_handle_nothing_is_written`, `growth_that_does_not_fit_the_changes`, `what_the_disk_does_not_take`
- [x] `a_session_is_made_behind_the_rename`, `a_lost_file_stays_in_its_session`, `a_file_that_is_closed_while_it_is_saved`
- [x] `an_export_goes_on_over_two_saves`, `many_saves_at_once`, `nothing_hangs`, `a_kill_at_any_step`
- [x] `a_panic_before_the_new_file_is_shown`, `a_panic_when_the_new_file_is_shown`, `a_panic_in_the_answer`, `a_tab_that_never_rests`
- [x] beside the code: `a_save_of_a_state_that_is_gone`, `a_change_of_the_session_stands_in_no_line`, `a_slow_look_does_not_find_our_own_save`, `the_progress_of_a_save_is_one_event_in_line`; the notes of places in `files/save/places.rs`

## After the review

Each test was seen failing first.

- [x] An empty line is a record without a byte: `empty_lines_keep_their_places`, `a_tab_at_the_end_comes_to_what_is_above`, `an_empty_line_stays_before_what_is_put_behind_it`; the model of the places has files with empty lines
- [x] The step that closes a file looks at the old one first, for at most 50 ms, and `save.late` comes before the file goes: `what_comes_too_late_is_told_before_the_file_goes`, `a_look_that_hangs_holds_up_no_end`, `a_late_write_is_told_once`; `a_lost_file_stays_in_its_session` has a late line. What comes after that, or from a disk that answers later, is only in the log: no tab has the file
- [x] `growth_is_no_proof_of_another_change`, `a_save_that_never_began_is_not_told`
- [x] Second look: `the_shared_thread_does_not_close_a_file_that_was_just_saved`, and two more cases of `a_tab_at_the_end_comes_to_what_is_above`: new records further up, and those of the change before
- [x] The gap that stays is in the comment of `save` in the core: a file that another program renames into place between the last look and our rename vanishes, and nobody is told

## Measured

On 4 processors, with the release program, the file in memory.

- **A bulk change in all records:** 1,000,000 records (82 MB) are saved in 0.38 s with at most 58 MiB of memory; 5,000,000 (415 MB) in 1.76 s with 75 MiB. Each line was read again by another program.
- **One changed value** in 70 MB: 0.07 to 0.11 s.
- **300 times `SIGKILL`** at a random moment of a save: the old file 190 times, with one temporary file beside it in 176 of them, and the new one 110 times. Never anything else, and the next save cleared up.
- **The places after a save** against a model: 330 seeds of 7 kinds of files, up to three saves each.

## At the end

- [x] Take each guard out once and see a test fail
- [x] Join `main`, or the head of `claude/p3-f2-views`; all checks; one push; the report

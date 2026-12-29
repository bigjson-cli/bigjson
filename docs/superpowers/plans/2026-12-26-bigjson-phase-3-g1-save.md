# bigjson phase 3, package g1: task list

**Package:** "Package g1: Save in the server" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-g1-save`.

**Goal:** Save from the page: refused when it must be, safe at every step, and afterwards every tab is where it was.

**Files:** `PROG/src/files/{save,watch}.rs`, a new `PROG/src/files/save/`, `PROG/src/session/save.rs`, `PROG/src/server/{work,testing}.rs`, `PROG/tests/{saving,watch}.rs`. **Places outside of them,** each a few lines: `CORE/src/save/replace.rs` and `CORE/src/source.rs` (the lock on a file with a temporary name), `PROG/src/files.rs` (an index that was counted while writing goes into the cache anew), `PROG/src/files/hub.rs` (an event for each tab, the end of the views of a file that stays), `PROG/src/files/restore.rs` (where the lists are after a save), `PROG/src/files/switch.rs` (a session that waits for its turn holds nobody up), `PROG/src/session/tab.rs` (the progress of a save is joined for a tab that reads nothing).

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

## Task 1: save

Tests in `tests/saving.rs`, inputs and results as in the phase plan unless said here.

- [ ] `a_saved_value_is_in_the_file`, `every_fault_keeps_the_changes`, `a_save_can_be_stopped`, `nothing_changes_while_saving`, `progress_is_told_ten_times_a_second`, `after_a_save_all_is_one_file`, `a_failed_look_after_the_rename`, `a_save_goes_on_without_its_tab`, `a_save_of_nothing`, `a_disk_that_hangs` (also with a switch of the session and closes), `the_real_edits_are_written`, `windows_says_no`
- [ ] added: `a_panic_ends_a_save`: a panic before the rename and after it; `done` in all tabs, and the next save goes through
- [ ] added: `the_state_after_a_save_begins_one_higher`: `rev` and the numbers of the changes over saves, reloads and steps
- [ ] added: `a_leftover_that_was_saved_stays`: a leftover is saved in place, then an export onto its target; it stays
- [ ] added: `an_index_of_the_old_file_is_not_believed`: the same size, time and ends, other lines between
- [ ] added: `what_is_asked_during_a_save`: `record.get`, `profile.get`, `container.find`, `change.list` during a save and after it
- [ ] Commit `feat: save a file in its place`
- [ ] `anchors_find_the_same_record`, `a_million_records_are_saved`
- [ ] added: `places_after_a_save_are_those_of_a_model`: random changes and hints, against the new file
- [ ] added: `stages_follow_a_save`: the stages of lists, with and without a session
- [ ] added: `a_hint_during_a_save_counts`
- [ ] Commit `feat: lead each tab back to its place after a save`

## Task 2: the disk

- [ ] `a_changed_file_is_not_saved`, `a_change_that_nobody_noticed`, `a_file_that_grows_is_asked_about`, `the_watcher_knows_our_own_save`, `changes_on_a_changed_file`, `a_change_while_a_step_is_prepared`
- [ ] Commit `feat: tell a save about a file that has changed`
- [ ] `what_comes_too_late_is_told`
- [ ] Commit `feat: tell what another program writes too late`

## Task 3: a kill

- [ ] The real program, `SIGKILL` at each step of a save, many times; the file is the old or the new one, whole, and the next save clears up

## At the end

- [ ] Take each guard out once and see a test fail
- [ ] Join `main`, or the head of `claude/p3-f2-views`; all checks; one push; the report

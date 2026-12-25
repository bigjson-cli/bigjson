# bigjson phase 2x, package e2: Switching, sessions from open files, storage — Task list

**Goal:** the page lists, opens, makes, renames, duplicates, deletes and leaves sessions without a new start of bigjson; a session made from open files has their indexes; storage is counted and cleared.

**Spec:** sections 12 ("Sessions, indexes and storage") and 14a of the [design](../specs/2026-12-23-bigjson-design.md). Seams and rules: the [plan](2026-12-24-bigjson-phase-2x-sessions-and-indexes.md). Binding as well: the notes from [wave 2](2026-12-24-bigjson-phase-2x-notes-from-wave-2.md) and [wave 3](2026-12-24-bigjson-phase-2x-notes-from-wave-3.md).

Each task: write the tests, see them fail, write the code, see them pass, run the checks, commit. A rule that the code keeps already is broken once by hand. Tests marked "added" are not in the phase plan.

## Files

In `crates/bigjson/`:

| File | What changes | Task |
|---|---|---|
| `src/server.rs` | `App` keeps the folder of sessions | 1 |
| `src/server/work.rs` | Classes of work for the list of sessions and for storage | 1, 4 |
| `src/session/switch.rs` (new) | `session.{list,open,create,rename,duplicate,delete}`, the reasons for `busy` | 1 to 3 |
| `src/files/switch.rs` (new) | Closing all files for a switch, `Files::keep_in`, copies for a new session | 2, 3 |
| `src/files.rs`, `src/files/{hub,restore}.rs` | Which session a file is opened for; the mends of the notes | 2, 3 |
| `src/session/{requests,saved,tab}.rs`, `src/session.rs` | The new requests; stopping exports; paths of open copies | 1 to 3 |
| `src/pipe.rs`, `src/browse.rs`, `src/browse/{access,upload}.rs` | Copies in the session that is open now | 2, 3 |
| `src/session/storage.rs` (new) | `storage.*` | 4 |
| `src/server/testing.rs`, `tests/support/` | Hooks and helpers | 1 to 4 |
| `tests/{switching,storage}.rs` (new), `tests/{security,requests,upload,sessions}.rs` | The tests | 1 to 4 |

Beyond the map, as the brief of this package allows, each in a commit of its own: `src/protocol/sessions.rs`, `tests/protocol/sessions.rs`, `tests/typescript/usage.ts`, `web/src/protocol/` (generated), `web/src/session.ts`, `web/src/demo/`, their tests, and one function of `src/saved_sessions/project.rs`.

## Task 0: the seams that the notes add

| Test | Input | Result |
|---|---|---|
| `a_view_names_its_session` (`tests/protocol/sessions.rs`) | `session.save` with and without `session` | both ways; left out when there is none |
| `a_session_names_the_files_that_changed` (`tests/protocol/sessions.rs`) | `OpenSession` with and without `changed` | both ways; left out when empty |
| `a_view_of_another_session_is_ignored` (`tests/sessions.rs`) | `session.save` with the id of another session, with the right one, without one | an answer three times; the state changes twice |
| `the_files_that_changed_are_named` (`tests/sessions.rs`) | three files: the same, grown, another one; then a missing one that is back with another content, a `file.reload`, a `file.close` | only the changed ones in `changed`, also after `mend`; those that were read again or closed are not |
| in `web/test/saved-session.test.ts` | what the page sends; `changed` in the state; an `index.updated` for a file that is not on the screen; a view that is dropped | `session` is there; it is kept; the topic `index`; no indexes any more |
| in `web/test/demo-sessions.test.ts` | a view of another session; one that does not name an open file; a session with `changed` | ignored; its places stay; it is told |

Commits: `feat: say in session.save which session is meant`, `feat: name the files that changed since the session was used`, `fix: tell the rows of files about their indexes`, `fix: keep the places of files that a view does not name in the demo`.

## Task 1: the simple requests

| Test | Input | Result |
|---|---|---|
| `a_page_manages_sessions` | list, rename, duplicate and delete, on the open one, on a closed one, on one open elsewhere, on a damaged one | the answers and codes of spec 12; `state` of each in the list |
| `an_id_is_a_folder_name` (`tests/security.rs`) | `../..`, an absolute path, `a/b-12345678`, `C:x`, an empty text, to `open`, `rename`, `duplicate`, `delete` | `not_found` each time; nothing on the disk has changed |
| `a_rename_reaches_every_tab` | rename the open one | `session.updated` in two tabs, no `files.updated` |

Commit: `feat: list, rename, duplicate and delete sessions from the page`

## Task 2: switching

| Test | Input | Result |
|---|---|---|
| `switching_moves_every_tab` | two tabs; one opens another session | the answer, `files.updated`, `session.updated`, in this order for both; the old views answer `not_open` |
| `a_refused_switch_changes_nothing` | busy elsewhere, damaged, no such id | the failure; files, views and counts go on |
| `standard_input_is_a_reason_to_ask` | `session.open` while it arrives, in a session and in none; after its end, in none and in a session; each with `force` | `busy` three times, not the fourth; the copy in the session stays, the other is deleted |
| `an_export_is_a_reason_to_ask` | an export held at a gate | `busy`; with `force` it ends with `cancelled` and leaves no file |
| `leaving_opens_nothing` | `session: null` | no files; the user's own history again; the state has all files |
| `a_close_just_before_a_switch` | `file.close` and `session.open` within 20 ms | no list with a file of the old session after `session.updated`; the state of the old session does not have the closed file |
| `the_same_session_again_does_nothing` | `open` with the id of the open one | the answer; no event; the views stay |
| `two_switches_at_once` | two tabs ask for two sessions | one after the other; the last one is open; no lock is left behind |
| `a_new_session_can_be_empty` (added) | `create` with `none`, with files and with a running export | `busy` before anything is made; then no files, the starred filters only |
| `a_file_that_is_being_opened_stays_out_of_the_other_session` (added) | `file.open` held at a gate during a switch | an error; it is in neither session |
| `a_new_tab_during_a_switch_sees_no_mixture` (added) | `hello` while the files of the other session are held at a gate | neither files nor a session; both events follow |
| `an_end_during_a_switch_loses_nothing` (added) | the end of the server while the files of the other session are held at a gate | both states are whole, and no lock is left |
| `a_list_during_a_switch_is_not_told` (added) | the list after a `file.close` falls into the middle of a switch | one `files.updated`, that of the switch |
| `a_session_that_is_still_held_can_be_opened_again` (added) | a `file.open` that is held at a gate still has the session that was left; it is opened again | it is `free` in the list, and opens; never `session_busy` |
| `an_end_during_the_last_writing_loses_nothing` (added) | the end while the state of the session that is left is being written | the state is on the disk |
| `back_and_forth` (added) | from one session to another and back, many times | each time the right files; never `session_busy` |

Commit: `feat: switch between sessions in the page`

## Task 3: a session from open files

| Test | Input | Result |
|---|---|---|
| `a_session_from_open_files_opens_indexed` | 20 MiB of lines and a document with `orders`, both indexed; `create` with `current`; stop; start with a gate before every index | `records` is known in `hello`, and `orders` is indexed when it is opened |
| `an_index_that_runs_is_saved_too` | the same while the index is held at a gate | the views stay open; the index is on the disk when it is done |
| `a_copy_goes_into_the_session` | a dropped copy; stop; delete the cache; start | the view stays open at first; then the file opens from the session, under its name, with `records` in `hello` |
| `a_view_of_a_copy_is_remembered` | the same, with a filter and a place | they are restored |
| `a_pipe_that_still_runs` | standard input that is `arriving`; `create`, then with `force`; the same after it has ended | `busy`; the file stays open and is not in the session; copied, and there after a new start with `input: "ended"` and the same kind |
| `a_pipe_that_has_ended_goes_into_the_session` (the second half of the row above) | the four kinds of input of `a_pipe_goes_into_the_session`; the program is killed after the answer | as above |
| `a_pipe_that_still_runs_stays_in_the_earlier_session` (added) | another session has the copy that arrives; `create` with `force`; the end of the input; leaving | the earlier session keeps it, with all that arrives; nobody is asked |
| `a_copy_of_an_earlier_session_stays_there` | a session with a copy, `create` with `current` | both have it; the view stays open; "Reload" reads the new one |
| `a_session_from_a_session` | another session is open | the old one has its files and is free; the new one has the same files, filters and places, the names of the indexed fields, no index of a field, the starred filters only |
| `a_refused_name_makes_nothing`, `a_session_that_cannot_be_written_makes_nothing` (Unix) | `a/b`; a name that is taken; a folder that cannot be written, as another user than root | `bad_name`, `exists`, `write_failed`; the old session is still open and no half one is left |
| `a_dropped_file_lands_in_the_session` (`tests/upload.rs`) | `POST /upload` with a session open, and after leaving it | in its `copies`, allowed under a `--root`; in the cache again; after a new start the first one opens from the session |
| `a_copying_that_is_cut_off_leaves_nothing` (added) | the tab goes while a copy is copied; then the file that is copied is closed, and another one opened | the old state and no new session; then the session has what is open at the end |
| `a_copy_ends_with_its_session` (added, `tests/upload.rs`) | a dropped file that is still being sent when the session changes | the upload fails, and nothing is left in the old session |

Commits: `feat: make a session from the open files`, `feat: put dropped files into the open session`

## Task 4: storage

| Test (`tests/storage.rs`) | Input | Result |
|---|---|---|
| `sizes_are_those_on_the_disk` | known files in all places | the sums |
| `clearing_spares_what_is_open` | a dropped copy that is open, one that is not, the copy of standard input of another running bigjson | the second is gone; `freed` is its size; the third was not in the sizes |
| `unused_is_old_or_orphaned` | sessions used 29 and 31 days ago; an index folder that no file names; one session open elsewhere | the indexes of the second, and the orphan; nothing of the one that is open elsewhere |

Commit: `feat: count and clear what bigjson keeps on the disk`

## Task 5: the other mends of the notes

| Test | Input | Result |
|---|---|---|
| `a_late_state_does_not_reach_a_newer_file` (`src/files/restore.rs`) | a writing that has taken a file, which is then read again | the folder of the new one does not get the state of the old one |
| `the_state_is_written_before_the_indexes` (`src/files/restore.rs`) | the end, with a file that has grown and a disk that is held | the state is written first |
| `a_search_that_is_unsure_is_told` (`tests/sessions.rs`) | nothing is known of the old state, and no time for the search | a sentence; the places stay |
| `not_every_folder_is_a_project` (moved to `src/saved_sessions/project.rs`) | as before | as before, for the one function that is left |

## Decisions left to the package

- **A long copying** is stopped as the opening of a file is: by the end of the tab that asked, and by the end of bigjson. Then nothing has changed, and no new session is left. The `cancel` request does not stop it, as it does not stop `file.open`. The page tells the copying by the request that is not answered yet, as package f does.

Further decisions:

- **One change of sessions at a time.** `session.open`, `create` and `mend` wait for each other, for all tabs.
- **While the files of the other session are opened, the server says that no file and no session is open**, and refuses `file.open`. No list is told then, so that no page gets a part of one.
- **A file that was being opened when the session changed** is refused with `cancelled`. When a session was made from the open files meanwhile, it is opened again, for that one.
- **`session: null` without a session** does nothing, as in the demo: there is nothing to leave.
- **The new files** `src/session/switch.rs` and `src/files/switch.rs` are not in the map. The files beside them have between 800 and 1,400 lines already.
- **Which reason comes first.** A session that is not there, damaged or open elsewhere, and a name that cannot be used, are told before the user is asked about an export or the pipe. Nothing was locked or made then.
- **A session that was just left** can still be held by a request that has not noticed. Who opens, renames, duplicates or deletes it waits for that, at most 5 seconds.
- **`changed`** does not name a file that was read again: the user knows it. It is unknown for a session that was made from open files.
- **A copy in `view`, `changed` and `session.save`** is named by the path that is open, as the page knows it, and in the state by the one of the session.
- **A file that is open, but not in the session** (standard input that still arrives, a path that is not UTF-8) is a file like any other. The copy of standard input is a reason for `busy` when no session has it.
- **What `storage.get` counts.** `copies` has the copy of its own standard input, and none of another bigjson. A copy that is just being sent counts, and is not cleared. `unused` counts the indexes; the few bytes that say for which state they were made go with them. Clearing takes the lock of a closed session for a moment, and is no use of it. A damaged session is left alone: nobody can tell what belongs to it.
- **Orphans of the open session** are cleared too, but not the folder of a file that is being opened, or that was closed a moment ago.
- **The files of the view are opened before all others**, and not only begun before them. With few handles another file could take the last one: `too_few_handles_leave_files_out` failed in 7 of 150 runs on a busy machine, before this package as well.

## A changed seam

`Files::keep_in(Option<Arc<Locked>>)` has no way to say which copy stands for which open file, and nobody calls it with `None`: leaving closes the files. It is private now, and part of `Files::make_from_open(&Arc<Current>, …)` in `src/files/switch.rs`. What it does is what the plan says. `Files::saved` and `File::{key, index_folder, identity}` are as in the plan. The containers that are open are held until their indexes are saved.

## For package h

- `Files::switch_to` ends all work on the closed files: `File::close`, `Passes::forget`, and it waits up to 2 seconds for the threads that index (`File::is_being_indexed`), so that nothing is written after the lock was given back. A build of a field index has to be waited for in the same place.
- `Files::make_from_open` keeps the files and gives each a new folder (`File::index_folder`). Builds and readers with the old one have to end before `Files::leave`.
- `File::identity` is that of the open file. Of a copy that the session has for itself, the folder has another one (`StandIn`).
- `unused_of` in `src/session/storage.rs` finds the folders that nobody needs; `Room::freed` belongs beside their `clear`.
- `busy` has a fourth reason beside an export, a pipe that still runs and a pipe that no session has: the open session cannot be written. The page knows it by the words " cannot be saved: " (`Files::unsaved` in `src/files/switch.rs`, `isUnsaved` in `web/src/sessionspanel.ts`). Never reword one side only. When there is another reason, too, one sentence names both.
- `read_failed` from `session.open` can mean that the session is still held here, and that the user can try again.
- A file that is opened from the recent files while a session is open can get a new path inside the session. The page has to use the path of the answer.

## How the rules were tried

31 rules were broken by hand, one at a time, in a copy of the repository. 29 were seen by a test. Two cannot be seen here:

- That the folder of a copied file gets the state of the copy and not that of the open file. They differ only on a file system that rounds times.
- That the hub names no file to a new tab during a switch. The files are in it only for a moment before the end; the test sees the session, which is the longer part.

Three tests came from this: `a_list_during_a_switch_is_not_told`, `the_end_waits_for_a_switch` (`src/files/restore.rs`) and `a_list_that_is_closed_at_once_is_saved_too`.

In Chromium, with two tabs on the release program: a session was made from open files, a new empty one made, the first one opened again (filter and place were as before), renamed, duplicated, one deleted in the dialog, the storage dialog opened, the session left, and the copy opened from the empty screen. The other tab followed each time, with its message. No error in the console.

## After the review

| What was wrong | Now | Test |
|---|---|---|
| A file that was read again while a session was made from the open files was read for the one before. The request ended with `cancelled`, and its indexes went into a session that was let go. The parts of one session were also read one after the other. | What belongs together is read in one step. When the session is gone after a failure, the file is read again for the new one. The opening of a file had the same fault. | `a_file_that_is_being_read_again_goes_on_in_the_new_session`, `a_file_that_is_being_opened_goes_on_in_the_new_session` |
| When the open session could not be written, a switch lost what had changed. | Without `force`, the state is written while everything is still open. When that fails, the answer is `busy` with the reason and the question, and nothing has changed. The same for leaving, for an empty session and for one from the open files. With `force` it is told as before. | `what_cannot_be_saved_is_not_left_without_a_question`, `what_cannot_be_saved_is_left_by_force`; in the page `a session that cannot be saved is left only after a question` |
| A copy in the cache that was opened in a session stayed in the cache, and went when that was cleared. | It is copied into the session. A new session gets a copy of what the one before names there. | `a_copy_in_the_cache_is_copied_into_the_open_session`, `a_new_session_gets_a_copy_of_what_lies_in_the_cache` |
| When the clean-up after a failed `session.create` failed, too, its reason was told. | It is logged, and the first reason is told. | `the_first_reason_is_told` |
| Whether the copy of standard input stays was decided after it was open. | In the step that puts it into the session. | `a_copy_stays_in_the_session_that_was_open_then` (`src/pipe.rs`) |
| A session that is held here for more than 5 seconds was "open in another bigjson". | `read_failed`, with a sentence of its own. | `a_session_is_kept_until_its_indexes_have_ended` |
| After 2 seconds, the lock of a session was given back although a thread could still save an index there. | The switch goes on after 2 seconds, and the lock is kept until the thread has ended. | the same |
| A late writing of the session before could take indexes back into its folder. | It cannot write while the files are handed over. | `nothing_is_written_while_the_files_are_handed_over` (`src/files/restore.rs`) |
| Found while mending, and older than this package: with a disk that hangs, the end of bigjson could wait for ever, when the thread that writes had not begun before the time was over. | Only that thread closes the files. | `a_disk_that_hangs_does_not_stop_the_end` (`tests/sessions.rs`): 17 of 400 runs hung on a busy machine, and none of 1,200 since |
| No test failed reliably without the order in which files are opened. | One does. | `no_other_file_takes_the_handle_of_the_view` (`tests/sessions.rs`) |

Each of these rules was broken by hand, and a test saw it. That the parts of one session are read in one step has no test that fails each time without it: a stress run (three tabs reload a dropped copy while a fourth makes 60 sessions) saw it once in 48 runs.

The page knows the question about a session that cannot be saved by the words "cannot be saved" in the server's sentence. The protocol has no other way to tell it from an export.

The second review asked for three more things:

| What was wrong | Now | Test |
|---|---|---|
| A long copying into the session went on after that session was left, so going back to it failed. | It ends with the session. | `a_copying_ends_with_its_session` |
| `force` for an export or a pipe also gave up a state that could not be written, without a word before. | One sentence names both reasons. The page says that all is saved only after a switch without `force`. | `both_reasons_are_told_at_once`, `a_pipe_and_an_unsaved_session_are_told_at_once`; in the page as above |
| A file that could not be copied into the session was told as a session that cannot be saved. | It has a sentence of its own. | `a_copy_that_cannot_be_copied_is_told_as_that` |

## Found, and not mended

- **A crash during a long copying** in `session.create` with `current` leaves an empty session with the new name. The spec builds a session under `.new-…` until its state is on the disk. `SavedSessions::create` does that, but with the state it is given, and the copies are made after it: they need the folder of the session, its lock and its place among the allowed folders. What is missing is a session in `src/saved_sessions/` that is locked and filled as `.new-…` and gets its name at the end. Its paths change then (`Locked::copies`, `Locked::indexes_of`, the copies in `StandIn`), and Windows does not rename a folder with an open lock file in it. The empty session can be deleted in the list, and nothing of the session before is lost.
- **A copy from the cache that is opened twice** from the list of recent files is copied twice into the session.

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
| `a_copy_of_an_earlier_session_stays_there` | a session with a copy, `create` with `current` | both have it; the view stays open; "Reload" reads the new one |
| `a_session_from_a_session` | another session is open | the old one has its files and is free; the new one has the same files, filters and places, the names of the indexed fields, no index of a field, the starred filters only |
| `a_refused_name_makes_nothing` | `a/b`; a name that is taken; a folder that cannot be written | `bad_name`, `exists`, `write_failed`; the old session is still open and no half one is left |
| `a_dropped_file_lands_in_the_session` (`tests/upload.rs`) | `POST /upload` with a session open, and after leaving it | in its `copies`, allowed under a `--root`; in the cache again; after a new start the first one opens from the session |
| `a_copying_that_is_cut_off_leaves_nothing` (added) | the tab goes while a copy is copied | the old state; no new session |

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

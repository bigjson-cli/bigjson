# bigjson phase 2x, package e1: Sessions from the command line — Task list

**Goal:** a session is opened from the command line, holds the files with their saved record indexes, comes back as it was left, and is written at the right moments.

**Spec:** sections 12, 13, 14 and 14a of the [design](../specs/2026-12-23-bigjson-design.md). Seams and rules: the [plan](2026-12-24-bigjson-phase-2x-sessions-and-indexes.md). Binding as well: the [notes from wave 2](2026-12-24-bigjson-phase-2x-notes-from-wave-2.md).

Each task: write the tests, see them fail, write the code, see them pass, run the checks, commit. A rule that the code keeps already is broken once by hand.

## Files (all in `crates/bigjson/`)

| File | What changes | Task |
|---|---|---|
| `src/cli.rs`, `tests/cli.rs` | `--session`, `--session-dir`, `--sessions` | 1 |
| `src/sources.rs` | The origin of each file | 1 |
| `src/server.rs`, `src/server/program.rs` | Finds or makes the session, restores it before the files of the command line; the list of sessions; exit codes | 1 |
| `src/pipe.rs`, `src/browse/upload.rs` | The copy of standard input in a session | 1 |
| `src/browse/access.rs` | The folder of copies of the open session is allowed, as long as it is open | 1, 2 |
| `src/files/restore.rs` (new) | Compares, opens, finds lists by name, mends | 2 |
| `src/files.rs`, `src/files/{hub,watch,track}.rs` | Files with a key and an index folder; the end | 2 |
| `src/session/saved.rs` (new) | The open session: what is missing, what is written when, what is deleted afterwards; `session.save`, `session.mend` | 2, 3 |
| `src/session/{requests,tab}.rs`, `src/session.rs` | `hello.session`, the order of `files.updated` and `session.updated` in line | 2, 3 |
| `src/prefs.rs` | The history steps on a list of a session | 3 |
| `src/server/testing.rs` | A clock, a limit of handles, a crash before the deleting, the number of states written | 2, 3 |
| `src/saved_sessions.rs` | Only `allow(dead_code)`, as the notes say | 1 |
| `tests/{start,security,prefs,requests,sources,pipe}.rs`, `tests/support/`, `tests/sessions.rs` (new) | The tests, and the clippy faults on other systems | 1 to 3 |

## Task 1: the command line

| Test (`tests/cli.rs`, `tests/start.rs`) | Input | Result |
|---|---|---|
| `the_session_options` | `--session a f.jsonl`, `--session=a`, `--session` at the end | the name and the file, twice; a usage error, exit code 2 |
| `a_session_is_made_and_found_again` | start with `--session a f.jsonl`, stop, start with `--session A` | the file is open; the name is `a`; `folder` only with `--session-dir` |
| `files_are_added_once` | the same file twice, and through a link | one file |
| `sources_go_into_the_session` | a manifest, a folder and a plain file, twice; more than 100 | the files once, each with its origin; the last one is on the screen; exit code 2 and no session |
| `a_pipe_goes_into_the_session` | lines, the end of the input, the end of bigjson; a new start; a first line `Starting server`; one JSON line with `--as jsonl` | the copy stays and opens as `stdin`, indexed, `ended`, of the same kind |
| `two_pipes_in_one_session` | a second run with a new pipe; one of the two is closed | both have `input`; only the copy of the closed one is deleted |
| `the_kind_of_a_manifest_comes_back` | an entry with `as`; a start without the manifest | the same kind |
| `a_copy_in_a_session_has_no_lock_file` | `--from-pipe` while it arrives | the copy and its name file; without a session also `.lock` |
| `copies_that_nobody_names_go` | input that never opens; copies that the state names and does not | only the named one and its name file stay |
| `sessions_are_listed` | `--sessions` with none, with two, a control character in a file name | exit code 0; the lines, the character replaced |
| `a_busy_session_ends_the_program` | open in another server | exit code 1 and the sentence |
| `a_name_that_is_not_allowed` | `--session a/b` | exit code 2 |
| `without_the_option_nothing_is_made` | start, open files, stop | no `sessions`, no `key` |
| `the_cache_options_leave_sessions_alone` | `--clear-cache`, `--no-cache` | the session and its indexes are used |
| `a_file_that_does_not_open_is_missing` (added) | only a file that is not there | the server runs; it is in `missing`, once also after a second start |
| `the_last_of_several_with_one_name_is_opened` (added) | a copied session folder | the one used last, and a sentence |

| `a_session_that_cannot_be_read_ends_the_program` (added) | a newer format; a file in the place of the folder | exit code 1 and the reason |
| `a_pipe_that_is_cut_off_stays_in_the_session` (added, Unix) | Ctrl+C while the data comes | what has arrived is there after a new start |
| `a_copy_stays_only_when_a_session_names_it` (added, `src/pipe.rs`) | the end of bigjson before, during and after the opening | the copy stays in the last two; one that did not open goes |

Commit: `feat: open a session from the command line, restore it and write it` (with the code of tasks 2 and 3, which it cannot do without)

## Task 2: restoring

| Test (`tests/sessions.rs`) | Input | Result |
|---|---|---|
| `a_file_that_has_not_changed_opens_indexed` | 20 MiB, twice, with a gate before every index | the second time `records` is known in `hello` |
| `a_file_that_grew_goes_on` | lines are added between two runs | all records; `added` is not told |
| `a_growing_file_is_saved_when_it_ends` (added) | a file grows while it is open; stop; a gate before every index | `records` is known in `hello`; the numbers of the runs stay |
| `a_file_that_changed_is_indexed_anew` | another content of the same size | the right records |
| `too_few_handles_leave_files_out` | 40 files, handles for 20 | the others are in `missing`; `mend` opens one after files were closed |
| `a_list_in_a_changed_document_is_found_by_name` | places in `orders` and in a list of its third record; a longer first member | the first leads to `orders`; the other is gone |
| `a_file_that_is_gone_is_missing` | deleted; a folder; no permission; UTF-16 | `missing` with the code |
| `missing_files_are_mended` | 500 that are back; `move`; `move` with two; `remove` | one `files.updated` and then one `session.updated`; `bad_request`; out of the state |
| `what_cannot_be_mended_stays_missing` | still gone; outside the root | an empty answer; `not_found`, `outside_root` |
| `one_unknown_path_refuses_all` (added) | a missing path and an unknown one; no session | `not_found` and nothing is done; `no_session` |
| `a_session_of_somebody_else_opens_nothing_outside` | sealed with another secret; a pipe and a device outside | inside open; outside `held`, never touched; `mend` opens one |
| `a_link_that_came_later_leads_nowhere` (added) | a file of the project is replaced by a link to one outside | `held`; `mend` opens it |
| `a_path_of_another_system_is_not_opened` (added) | `C:\x`, and a file of this name in the folder of the start | `not_found` |
| `an_opened_file_is_the_missing_one` (added) | `file.open` with the path of a missing file | its key and places; `files.updated`, then `session.updated` |
| `the_root_holds_for_a_session` (`tests/security.rs`) | outside, `..`, a link, `mend` | `outside_root`, with no word on whether the file exists |

| `an_index_is_used_for_its_own_state_only` (added) | another content behind the same identity, and with another time | the saved index is used; built again |
| `two_tabs_that_open_one_file_get_one` (added) | `session.mend` and `file.open` for one file, both held at a gate | one file, with the key of the session |
| `an_end_during_the_mending_loses_nothing` (added) | the end while a file is held at a gate | the state is as before |
| `only_the_copies_of_the_open_session_are_allowed` (added, `tests/security.rs`) | `--root`; the copy of another session, and of one that is not open | `outside_root` |
| `the_numbers_of_the_runs_stay_when_a_file_has_grown`, `a_file_has_one_folder_of_indexes`, `a_file_that_was_closed_at_once_is_not_remembered`, `a_way_out_of_the_project_is_found` (added, `src/files/restore.rs`) | what cannot be seen from outside | as their names say |

## Task 3: writing

One task for the open session, with a clock from the hooks.

| Test | Input | Result |
|---|---|---|
| `a_new_file_is_written_within_a_second` | `file.open` | on the disk after `SESSION_WRITE_DELAY` of the clock |
| `closing_a_file_takes_it_out` | `file.close` | not in the state; its index folder and its copy are gone |
| `many_files_are_closed_together` | 300 `file.close`, 3 of them copies; with a stop before the deleting | fewer than 10 `files.updated`, no `session.updated`, at most two states; the copies are gone |
| `a_view_is_written_every_five_seconds` | 50 `session.save` | one write for each interval, the last view |
| `the_end_writes` | `Running::stop`; SIGTERM, SIGHUP, SIGQUIT | the newest state |
| `a_folder_that_cannot_be_written_is_told_once` | permission taken away | one `error` without `re`; written when it is back |
| `the_history_goes_into_the_session` (`tests/prefs.rs`) | the three history keys, with and without a session | in the state; the preferences are unchanged |
| `a_place_of_a_strange_file_is_left_out` | 21 places, a path that is not open, a fraction of 7 | 20; left out; 1 |
| `missing_files_keep_their_places` (added) | `session.save` while a file is missing; `mend` | its places are there |
| `a_new_tab_gets_the_newest_view` (added) | `session.save`, no write yet, `hello` | the new view |
| `what_is_not_remembered_is_told` (added, Unix) | a path that is not UTF-8 | the file is open; one `error` |

| `nothing_goes_before_the_state_without_it` (added) | a file closed before, and one during a writing that is held at a gate | each goes after the state that does not name it |
| `a_copy_that_is_opened_again_stays` (added) | closed and opened again before the state is written | it is there |
| `the_newest_view_counts` (added) | two `session.save`, the first one held | the second |
| `the_list_of_files_stays_before_its_session` (added, `src/session/tab.rs`) | a tab that reads nothing for long | `files.updated` before the `session.updated` that belongs to it |

Commit: `test: show how a session comes back, and when it is written`

## Decisions left to the package

- **The task that writes** lives in `src/session/saved.rs`, beside what it writes. It holds the session weakly, so it ends with it.
- **A held pipe** is not touched at all. When the user allows it, `SourceFile::open` asks `metadata` first and refuses what is no regular file.

Further decisions:

- **What the page shows is due 5 seconds after its first change that is not written.** So there is at least that time between two writes, and never more is lost.
- **`session.save` replaces the places of the files that it names.** Those of all others stay: it never names missing files, and a tab can have missed that a file was opened.
- **A file of the command line that cannot be opened** goes into the session as a missing one, as section 13 says.
- **Nothing is known of the old state** when an index folder is gone, as after `duplicate`. Then lists are looked for by their names, and everything else stays as it is.
- **Links that came later.** The state holds canonical paths. In a session of `--session-dir`, a path below its project that leads outside through a link was not opened by the user like this, so it is held again.
- **Restored files are not put into the recent files**: a session of 500 would push out all others.
- **One wait for looking for lists.** Lists in changed documents are looked for by their names for at most 10 seconds, all together: the user waits for the files. A private limit of `src/files/restore.rs`.
- **`files.updated` in line.** A later list used to replace an earlier one that was not sent yet. Now one that a `session.updated` follows stays before it.
- **An index folder that cannot be cleared** is not used in this run: `File::index_folder` is `None` then.
- **`--as` for a file that is in the session already** counts, and the kind is stored. The old indexes go, because they were made from another way to read the file.
- **`Running::stop` gives what the user has to hear of**: that the last state could not be written. The program prints it.

## How the rules were tried

Each rule was broken once by hand, one at a time, and a test failed. One change made no difference: without the short cut for files after the last handle, each of them fails by itself, with the same reason.

By hand: a file of 2 GiB (6.3 million records) in the memory of the system, 4 virtual cores, Linux, release build; from the start of the program to the answer of the first `view.window`, in the middle of the file.

| | First window | All numbers exact |
|---|---|---|
| Without a session, `--no-cache` | 99 to 118 ms | after 168 to 182 ms |
| Without a session, index from the cache | 49 to 65 ms | at once |
| A new session | 102 ms | after 196 ms |
| The session opened again | 50, 51 and 64 ms | at once |

## After the review

| Test | Input | Result |
|---|---|---|
| `a_file_that_is_open_is_not_left_out` | the same command again with handles for 20 of 40 files | no file is open and missing; the last one is on the screen; 20 are left out |
| `a_search_that_is_cut_off_loses_no_place` | `session.mend`, `file.open` and `file.reload`, held in the search by a gate; the end of the server, and of the tab | the state is as before; the next start finds the list |
| `a_crash_during_the_search_loses_no_place` | what lies on the disk while the start is held in the search | the next start finds the list |
| `the_state_of_a_file_follows_that_of_the_session` | `file.reload` of a changed document, by the clock of the test | no `identity` until the moved place is on the disk |
| `a_changed_file_is_indexed_only_once` | changed lines and a changed document, two starts | the second one knows the records |
| `a_list_that_is_not_found_in_time_is_told` | a search that is held, and no time for it | a sentence in the terminal; the file is open |
| `another_kind_takes_nothing_over` | a missing file without a stored kind, opened with `as` | its old state goes at once |
| `a_document_that_became_lines_has_changed` (`src/files/restore.rs`) | a document of one line gets a second one | the numbers of its runs do not count |
| `a_file_that_has_left_the_session_is_not_mended` (`src/files/restore.rs`) | another tab opens and closes the file while it is mended; an open file that is said to be missing | it is not open; it is not missing |
| `a_disk_that_hangs_does_not_stop_the_end` | a writing that is held by a gate | the end comes, with a sentence |
| `not_every_folder_is_a_project` (`src/session/saved.rs`) | the home folder, folders around it, the data folder, the root of a drive | no project |
| `sessions_are_listed` | also U+061C | replaced |

**Decisions**

- **The state of a file follows that of the session.** When the session knows a file already and it is not the same any more, its `identity` and its indexes are kept only after the state with its new places is on the disk. Until then `File::index_folder` gives a folder without an identity, so `stamp` fails there. A file that is new in the session has its identity at once.
- **A search that is cut off** by the end of the session or of the request changes nothing in the state.
- **A list that was not found in 10 seconds** loses its place, and the terminal says so. The names are not kept for the next start: the place would have to keep an id of the old file, which can lead to another list, and the next `session.save` of the page would replace it.
- **When nothing was known of the old state** and the search took too long, the places stay, and the identity is not written: the next start looks again.
- **The end waits 10 seconds for the disk**, as long as for exports.
- **Without a project** (spec 14a) links that came later are not looked at: in a session of this user nothing is held then.

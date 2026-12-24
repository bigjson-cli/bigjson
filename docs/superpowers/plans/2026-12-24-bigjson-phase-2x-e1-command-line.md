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

Commit: `feat: open a session from the command line`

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

Commit: `feat: restore the files of a session`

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

Commit: `feat: write the session at the right moments`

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

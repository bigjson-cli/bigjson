# bigjson phase 2x, package c: task list

**Package:** "Package c: Sessions on the disk" of `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`. Branch `claude/p2x-c-session-store`.

**Goal:** sessions can be made, listed, opened, renamed, duplicated and deleted in a folder, by one bigjson at a time; a crash at any moment leaves the old or the new state; and nothing that somebody else wrote can lead bigjson outside of it.

Work is test-first: the tests of a task, see them fail, the code, see them pass, with a commit when a part stands by itself. Tasks 2 to 5 are one module, whose files need each other to compile, so they are one commit. Tests marked "added" are not in the phase plan. Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

Files, all in `crates/bigjson/`: `src/saved_sessions.rs`, new `src/saved_sessions/{content,disk,entry,lock,locked,names,project,sizes}.rs`, new `src/saved_sessions/tests.rs` with `src/saved_sessions/tests/{names,state,locks,folder}.rs`, `src/folders.rs`, `tests/folders.rs`.

## Decisions

**Left to the package**

- `duplicate` copies the bytes of a copy and makes no hard link, as planned: the copy of a pipe can grow, and it would then grow in both sessions.

**Further ones**

- **What cannot be remembered.** `change` has no result, so there is one more function: `Locked::refused` gives, once, a sentence for each file that was left out since the last call. `change` leaves out a file whose path is not UTF-8 and the 501st one; `write` leaves out what does not fit into 64 MiB. The state in memory is then what is on the disk.
- **`Locked::has_lock`** tells whether the system gave a lock, because a line in the log is seen in the terminal only with `--verbose`.
- **When a session was used.** Opening a session counts as a change, so the first `write`, or the end, stores the time. Renaming a session that is closed does not count.
- **The folder.** `SavedSessions::new` makes the folder of `--session-dir`, and nothing in the user's data folder: that one is made with the first session, and the secret with the first session that is made or opened. `new` is the "start" at which leftovers go.
- **The user's folder of sessions is a link:** every request is refused with `internal`, and `new` is not, because the program starts without a session as well.
- **`open` for the session that is open in the same `SavedSessions`** answers `session_busy`; the caller knows its own. `list` marks it `open`, without a look at its lock. `rename` and `duplicate` take it from memory, `delete` answers `busy`.
- **A copy in `view`** is `{"copy":"<name>"}` where the path would be: `"active":{"copy":"…"}` and `"file":{"copy":"…"}`.
- **A path of an origin that is the project itself** is `.`: `./` alone is refused, and `--from-dir .` is usual.
- **A relative path in the user's own folder** is read (from the folder around it) and never written: the same folder can be named with `--session-dir`.
- **An absolute path of another system** (`C:\logs\a.jsonl` on Linux) is kept as it is, so that a shared session can be used on both.
- **No project** is also a folder that lies around the home folder (`/home`), and the data folder of bigjson: a session of a stranger there would open what lies in the home folder, or the secret.
- **A copy that is a link** is held, whoever wrote the state: bigjson makes no links.
- **`session.jsonl`, `lock`, `indexes`, `copies` as a link.** Without a real `session.jsonl` it is no session. With one of the others it is damaged.
- **A damaged session** keeps the name of its folder in the list. If its name can still be read, `find` finds it by that, so that `--session` says what is wrong and makes no second one, and the name counts as taken.
- **Too many places or fields** (20 for each file, 16 for each container) are cut on reading and on writing, and are no damage.
- **Unknown fields** are kept in the state, `view`, a file, its `origin` and `indexed`, a place, a filter and an entry of `named`, as long as that entry is there. Not in `anchor`: it is another one after each movement.
- **A crash in a test** is a disk that does nothing any more after its n-th step, for every n until the request is done. A write has three steps, so half a file is among them.

## Task 1: names, folders, secret

Files: `src/saved_sessions.rs`, `src/saved_sessions/{names,disk}.rs`, `src/folders.rs`, `tests/folders.rs`.

| Test | Input | Result |
|---|---|---|
| `which_names_are_allowed` | `a`; 64 and 65 characters, also of 4 bytes each; ` a `; empty; blanks; `a/b`; `a\b`; a line break; `CON`; `..`; `é` | allowed as `a`, or refused with `bad_name`; `CON`, `..` and `é` are names like others |
| `a_folder_name_is_safe_everywhere` | `API errors!`, `CON`, `..`, `日本`, 64 times `x` | `api-errors-<8 hex>`, `con-<8 hex>`, `<8 hex>` twice, 32 times `x` and the digits |
| `which_folder_names_are_ours` (added) | the forms of the seam and names beside them | `is_folder_name` |
| `case_does_not_tell_names_apart` (added) | `Audit`/`audit`, `É`/`é`, `ΟΔΟΣ`/`οδος`, `a`/`b` | the same; the last ones not |
| `names_differ_only_by_more_than_case` | make `Audit`, then `audit` | `exists` |
| `the_secret_is_made_once` (`tests/folders.rs`) | `seal` from two threads and two `Folders` at once | one secret; the file has 32 bytes and the permission bits `600` (Unix) |
| `a_name_from_outside_is_no_folder` | `open`, `rename`, `duplicate` and `delete` with `../..`, `/tmp/x`, `a/b-12345678`, `a\b-12345678`, `C:x`, `.deleted-12345678`, `API-12345678`, an empty text, 1 MiB of `a` | `not_found` each time; a folder prepared at each place is untouched |
| `a_damaged_secret_is_not_replaced` (`tests/folders.rs`) | a file `key` of 31 bytes | `internal` with a sentence; the file is unchanged |
| `without_a_session_nothing_is_made` (added) | `new`, `list` and `find` without `--session-dir` | no folder, no `key` |

Three of these need a session on the disk, so they come with task 4. Commit for the secret: `feat: make the secret of the user`. The names come with the module.

## Task 2: the state

Files: `src/saved_sessions/{content,project,locked}.rs`.

| Test | Input | Result |
|---|---|---|
| `a_state_comes_back` | states with every field set and with none; names, paths and filters with quotes, line breaks and characters of 4 bytes; 500 files | equal |
| `a_state_is_written_as_in_the_plan` (added) | the example of the plan | the same text, but for the time |
| `paths_in_a_project_are_relative` | `--session-dir` at `<p>/sessions`; files in `<p>`, in `<p>/a/b`, beside `<p>`; the project moved to another folder | the first two are found there; the third stays absolute |
| `paths_in_the_users_folder_are_absolute` | without `--session-dir` | absolute |
| `a_relative_path_cannot_climb` | `./../x`, `./a/../../x`, `./` | the state is damaged |
| `a_state_of_somebody_else_holds_files` | sealed with another secret; without a second line; with one byte changed in the first line and still JSON; the sound state of another session of this user; a folder that was renamed by hand | `is_own` is false; files outside the project have `is_held`, those inside not |
| `without_a_project_all_files_are_held` | such a state in the user's own folder; with `--session-dir` at the home folder's child, at the root of a drive | all have `is_held` |
| `a_link_counts_by_its_end` | in the project: a link to a file inside, to one outside, to a link that leads outside, to `//server/x`, in a circle | only the first is not held; the test's own reader of links saw no question about a place outside |
| `a_copy_is_only_a_name` | `"copy"` with `../x`, `/x`, `a/b`, a name bigjson does not make; `origin` `pipe` with a `path` | `session_damaged`; taking such a file out deletes nothing |
| `a_path_that_is_not_utf8_is_not_remembered` (Unix) | such a file is added | the state is as before, and the caller learns it |
| `a_full_state_drops_the_oldest` | filters and places that would pass the limit; then a file that still does not fit | the oldest filters without a star, then the oldest places; the file is refused with a sentence, and the state stays readable |
| `at_most_500_files_are_remembered` (added) | 501 files | 500, and a sentence |
| `what_was_written_can_be_read` (added) | a place with a fraction that is no number, 21 places, a relative path in the view, a name with a line break | a sound state without these |
| `a_full_state_fits_to_the_byte` (added) | 50 limits, one byte apart | never above it, and one of them is full |
| `a_state_is_written_only_when_it_changed` (added) | `write` twice, a change that changes nothing, a change and the end | one write, none, one |
| `a_state_that_cannot_be_written_is_tried_again` (added) | a disk that fails and works again; a rename while it fails | `write_failed`, then written; the old name stays |
| `a_copy_that_is_a_link_is_held` (added, Unix) | a link in the place of a copy, in a session of this user | `is_held` |
| `other_line_ends_change_no_seal` (added) | a state with `\r\n`, as Git makes it | `is_own` |
| `a_held_file_stays_held` | such a session is opened, changed and written | sealed by this user now; the files are still held |
| `what_cannot_be_read_is_not_written_over` | no JSON; `format` 2; 64 MiB + 1 byte; 501 files; two files with one key; a key that is not 16 hex digits | `session_damaged`, with the reason; the file is as before |
| `unknown_fields_stay` | `"later":{"a":1}` in the state and in a file | still there after a write |

## Task 3: one at a time

File: `src/saved_sessions/lock.rs`.

| Test | Input | Result |
|---|---|---|
| `listing_does_not_refuse_an_opener` | 1,000 times `list` on one thread and `open` on another, for a session that nobody has | never `session_busy`: `open` tries for 200 ms |
| `a_session_is_open_once` | open it twice, from two `SavedSessions` and from two programs | the second gets `session_busy`; the list says `elsewhere` |
| `what_is_opened_is_read_under_the_lock` (added) | another holder writes and lets go just before `open` gets the lock | the last state |
| `a_dead_program_holds_no_lock` | the other program is killed | it opens |
| `without_locks_it_works` | a system that answers `Unsupported`, by a hook | it opens, and a line is logged |

## Task 4: making, renaming, duplicating, deleting

Files: `src/saved_sessions.rs`, `src/saved_sessions/disk.rs`.

| Test | Input | Result |
|---|---|---|
| `other_folders_are_not_sessions` | in the folder: `src`, `.git`, `x-12345678` without a state, a **file** `y-12345678`, `z-12345678` with a state, `Z-12345678` with a state | only `z-12345678` is listed; the others are as before after a new start and after each request |
| `deleting_leaves_what_is_not_ours` | a session with `notes.txt` in it; a leftover `.deleted-12345678` with one; `.deleted-mine` | what is bigjson's is gone, the folders with `notes.txt` stay, `.deleted-mine` is untouched |
| `a_project_keeps_values_out_of_git` | the first session with `--session-dir`; the same with a `.gitignore` there; with a link of that name that leads to nothing; without `--session-dir` | `*/indexes/`, `*/copies/`, `*/lock`; unchanged; the link stays and nothing is made; none |
| `every_step_can_crash` | a hook that stops `create`, `write`, `rename`, `duplicate` and `delete` after each of their steps; then a new start | the old state or the new one; no half session in the list; what is left of a deletion is gone |
| `what_is_being_built_stays_for_a_day` | `SESSION_LEFTOVER_AGE`: a crash in `create` and in `duplicate`; `.new-12345678` changed a minute ago and one changed 25 hours ago, by the clock of the test; `.new-mine` | not listed; the first stays, the second is gone, the third is untouched |
| `a_new_session_is_sealed_for_its_real_name` | `create`, then a new start | `is_own` |
| `a_rename_keeps_the_folder` | rename an open and a closed session | the same id |
| `a_duplicate_has_no_indexes` | a session with indexes and copies | files, view, history, indexed fields and copies; new keys; no index files; `origin` and paths of copies lead into the new folder |
| `a_copy_that_is_a_link_is_not_copied` (added, Unix) | `duplicate` with a link in the place of a copy | nothing in its place |
| `a_session_can_be_listed_while_it_is_copied` (added) | `list` and `open` from another `SavedSessions` during `duplicate` | `free`; `session_busy` |
| `what_lies_in_the_way_of_a_new_state_goes` (added) | half a `session.jsonl.new`, and a link of that name | the state is written; the end of the link is as before |
| `a_session_can_go_at_any_moment` (added) | `open` and `delete` on two threads | it opens, `session_busy` or `not_found`; nothing is left |
| `deleting_touches_only_the_session` | a link inside the folder to a folder with files; a file of the user in the session's list | both are still there |
| `a_link_is_no_session` | a link among the sessions; `sessions` itself a link in the user's folder; `--session-dir` a link | not listed; refused; the last one is followed once, and its real path is used |
| `the_session_that_is_open_here` (added) | `list`, `rename`, `duplicate`, `delete` and `open` for it | `open`; the new name in memory and on the disk; what is in memory; `busy`; `session_busy` |
| `a_newer_session_is_found_by_its_name` (added) | `format` 2 with a name | `find` gives it, `open` says that it is newer, `create` with the name `exists`; it can be deleted |
| `the_list_is_quick` | 200 sessions, two of them damaged, one with 500 files | all are listed, the one used last first |

## Task 5: sizes

`Entry` counts each file once, follows no link, and goes on after a file that vanishes.

| Test | Input | Result |
|---|---|---|
| `sizes_count_each_file_once` (added name) | record indexes, field indexes, copies, another file, a link to a large file, a hard link | the four sums |
| `a_file_that_vanishes_is_no_failure` (added name) | `list` on one thread while files and whole sessions come and go on another | no failure |

Commit of tasks 2 to 5: `feat: keep sessions on the disk`

## After the review

Mended test-first: each test below failed on the code before, unless it says otherwise.

| Test | Input | Result |
|---|---|---|
| `a_session_opens_again_while_it_is_listed` | a session let go while somebody still looks at it; 500 times `open` beside `list`, in one `SavedSessions` | it opens |
| `an_opener_waits_for_one_that_lists` (passed before; fails without the patience) | the lister has the lock until the opener was refused, by gates | it opens |
| `a_full_state_drops_the_oldest` | also: `write` of a state that cannot fit | `write_failed`, and the memory is as before |
| `a_new_name_costs_no_file` | `rename` and `duplicate` with a name for which a file would have to go | `too_large`; nothing has changed |
| `a_refused_file_leaves_no_names` | a file without room, with an entry in `named` | the entry goes with it |
| `a_large_state_of_somebody_else_costs_little` | an unknown list with as many values as allowed, and with more; a long second line | kept as the same text; damaged; no seal |
| `the_keys_in_named_are_those_of_files` | `../../../outside`; the key of no file | damaged; left out |
| `every_step_can_crash` | also: the answer | `Ok` exactly when the new state is there |
| `a_session_that_cannot_be_opened_is_not_made` | `create`, and the new session is broken before it is opened | the failure, and no session |
| `a_failure_leaves_nothing_half` | one step of `create` and `duplicate` fails, the next ones work | nothing is left |
| `a_name_that_is_taken_during_a_copy_is_taken` (passed before; fails without the second look) | another session gets the name while `duplicate` copies | `exists` |
| `a_session_is_locked_until_its_name_is_gone` (not on Windows) | `open` at each step of `delete` | `session_busy`, then `not_found` |
| `a_copy_that_grows_is_copied_as_it_was` | a file that grows between the look at its length and the copying | the old length |
| `a_file_at_the_place_of_the_project_is_absolute` | a file and `active` at the project folder itself | absolute; the origin stays `.` |
| `a_change_that_panics_is_none` | a panic in the closure of `change` | the state as before |
| `what_was_refused_is_told_at_the_end` | nobody asks `refused` | a line in the log |
| `without_a_project_all_files_are_held` | also: a folder around, and one inside the data folder | held |
| `a_project_keeps_values_out_of_git` | also: `open` without a `.gitignore`; an empty one, with `open` and `create` | it is made; it stays empty |
| `what_a_crash_left_of_the_secret_goes` (`tests/folders.rs`) | an empty `key`; `key.<32 hex>` and names beside it | a new secret; only that one goes |
| `a_name_is_given_without_hard_links` (`src/folders.rs`) | the way without second names; a name with content, an empty one; for the secret: an empty one, and one that is locked | given; refused twice; given, refused |

**Decisions**

- A state holds at most 500,000 values (texts, numbers, lists, objects), counted before anything is taken apart, on reading and on writing. That is a private limit that only protects the program. Fields that are not known stay text (`RawValue`; the feature was on already). A state of 64 MiB of `{"":0}` took 7.4 GB; now `list` takes 135 MB more, also in a debug build.
- A field that stands twice in an object is damage.
- No project is also a folder around the data folder, and one inside it.
- A new session has its `lock` from the start.
- An empty `key` counts as not there: the way without hard links can leave one. While it is being replaced it is locked. An empty `.gitignore` is the user's and stays.
- When a state is full, entries of `named` whose container is neither in the view nor indexed go before any file does.

Second pass:

| Test | Input | Result |
|---|---|---|
| `a_secret_in_use_is_never_replaced` (`src/folders.rs`; fails with the old order) | without hard links: a second process makes the secret while the first one has only the empty name | the secret of the second one stays |
| `what_cannot_be_read_is_not_written_over` | also: one long text instead of an object | a short reason without control characters |
| `many_files_are_dropped_together` | 500 files, room for half of them | about 245 stay; the state is written out 3 times at most |
| `a_dropped_place_leaves_no_names` | 9 places and an indexed container, each with an entry in `named`, and too little room | only the entries of what is left; no file is dropped |
| `too_many_values_are_the_reason` | a file whose container has 500,000 steps | left out, and the reason names the values |

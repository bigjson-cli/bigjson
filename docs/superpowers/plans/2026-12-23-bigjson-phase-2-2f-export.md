# bigjson phase 2, package 2f: task list

**Package:** "2f: Export writer and download" of `2026-12-23-bigjson-phase-2-filter.md`. Branch `claude/p2-2f-export`.

**Goal:** matching records are written to a new file safely, a path under `--root` is checked before a file is made, and a finished file can be downloaded once.

Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Task 1: the errors

Files: `crates/bigjson-core/src/error.rs`, `tests/errors.rs`; `crates/bigjson/src/failure.rs`.

| Test | Input | Result |
|---|---|---|
| `every_error_has_its_code_and_its_sentence` (there already) | also `Exists`, `NoSpace` and `Write` | the codes and sentences of "Seams" |
| `all_codes_are_listed_in_order_and_spelled_differently` (there already) | the three new codes before `Internal` | passes |
| `every_code_of_the_core_has_its_code_here` (there already) | the three new codes | passes |
| `a_path_that_cannot_be_written_is_shown_as_the_user_knows_it` (added, in `src/failure.rs`) | `Write` and `NoSpace` with a path; on Windows one that starts with `\\?\` | the message has the path without the prefix |

Commit: `feat: add the errors of writing a file`

## Task 2: the two formats

Files: `crates/bigjson-core/src/save.rs`, new `src/save/records.rs`, new `tests/usage_save.rs`.

| Test (`tests/usage_save.rs`) | Input | Result |
|---|---|---|
| `write_lines` | 5 records of a file with `\r\n`, one of them broken | 5 lines with `\n`, the broken one as it is; `records` 5, `skipped` 0 |
| `write_an_array` | the same | valid JSON with 4 items; `records` 4, `skipped` 1 |
| `an_empty_export` | no record | an empty file; `[]` and `\n` |
| `records_over_several_lines_get_one` | an indented document | each line is one record and equals it as a value |
| `a_broken_member_of_a_document_stays_one_line` | a document with a text that is not UTF-8 | the bytes stay; one line |
| `an_export_equals_its_source` (property) | random files, both formats, read back with serde_json | the same values in the same order; `records` + `skipped` is the number given |
| `a_record_of_a_gigabyte_is_not_held` | a `ReadAt` that makes a record of 1 GiB, format JSON | written with less than 64 MiB held |
| `an_exported_document_equals_its_source` (added, property) | random documents with white space of every kind, both formats | the same values in the same order |
| `a_large_broken_record_leaves_no_trace` (added) | a list of a small record, a record of several MiB whose last byte is wrong, a small record; JSON | the two small ones, nothing of the large one between them; `skipped` 1 |
| `a_record_without_an_end_is_a_fault` (added) | a `Matching` that gives a record with `text_end: None` | `Fault`; no file |

Commit: `feat: write matching records as lines or as an array`

## Task 3: the target

Files: `crates/bigjson-core/src/save.rs`, new `src/save/target.rs`, `tests/usage_save.rs`.

| Test | Input | Result |
|---|---|---|
| `an_existing_file_is_not_touched` | the target exists, `overwrite` false | `Exists` before any file is made; its bytes as before |
| `a_file_that_appears_meanwhile_is_not_replaced` | the `Matching` creates the target when it is asked the second time | `Exists`; the bytes of that file as they were; no other file left |
| `an_existing_file_is_replaced` | `overwrite` true | the new content; the permission bits of the old file on Unix |
| `a_stopped_export_leaves_nothing` | the signal is set by the `Matching` | `Cancelled`; the folder as before |
| `a_failure_leaves_nothing` | the `Matching` fails with `Changed`; the folder does not exist; the folder may not be written to (on Unix, not as root) | `Changed`; `Write`; `Write`; the folder as before each time |
| `a_target_that_is_a_folder` | `overwrite` false; true | `Exists`; `Write`; nothing is changed |
| `the_name_is_given_at_the_end` (added) | the `Matching` looks at the folder while it is asked | the target is not there, or still has its old bytes; one temporary file, which others cannot read when it is to replace a file |
| `a_target_that_is_no_regular_file` (added, Unix) | a socket, `overwrite` true | `Write`; the socket is still there |
| `a_link_is_replaced_and_not_followed` (added, Unix) | the target is a link to a file, `overwrite` true | the link is now the file; the other file as before |
| `a_new_file_has_the_permission_bits_of_every_new_file` (added, Unix) | a new target | the bits of a file that the test makes itself |
| `an_export_can_be_stopped_after_its_last_record` (added) | the signal is set with the last answer of the `Matching` | `Cancelled`; an empty folder |
| `a_file_that_got_shorter_leaves_nothing` (added) | a record that ends behind the end of the file | `Changed`; an empty folder |
| `a_panic_leaves_nothing` (added) | the `Matching` panics | the folder as before |
| `a_full_disk_leaves_nothing` (added, in `src/save.rs`) | a file that takes some bytes and then says `StorageFull` or `QuotaExceeded`; one that says it at the flush to the disk | `NoSpace` with the target; the folder as before, also when an old file was to be replaced |
| `a_file_system_without_hard_links` (added, in `src/save/target.rs`) | the step for such file systems; the same with a file that is there | the whole content under the name; `Exists`, and that file as before |

Commit: `feat: give an exported file its name only when it is complete`

## Task 4: `resolve_new`

Files: `crates/bigjson/src/browse/access.rs`, `tests/access.rs`.

| Test | Input | Result |
|---|---|---|
| `a_new_file_inside_the_root` | `in/new.jsonl` | the full path |
| `a_new_file_outside_the_root` | `out/new.jsonl`, `in/../out/new.jsonl`, and the same with a folder that is not there | `outside_root` with the same words, so nothing tells whether the folder exists |
| `a_link_to_a_folder_outside` | `in/link/new.jsonl`, the link leads out | `outside_root` |
| `a_link_as_the_target` | `in/link.jsonl` leads to a file outside; to one that is not there | `outside_root` for both |
| `a_name_is_needed` | `in/`, `in/..`, the empty path; added: `in/.`, a name with a zero byte | `not_found` |
| `a_folder_that_is_not_there` | `in/no/new.jsonl`; added: `in/a.json/new.jsonl` | `not_found`; no folder is made |
| `a_link_inside_the_root_leads_to_its_file` (added) | a link to a file inside; one to a file inside that is not there | the path of the file; the path of the link itself |
| `a_new_path_that_is_too_long` (added) | a path of a million parts | `not_found`, "The path is too long" |

Commit: `feat: check the path of a file that is to be written`

## Task 5: downloads

Files: new `crates/bigjson/src/server/download.rs`, `src/server.rs`, `src/server/http.rs`, one function in `src/server/testing.rs`, new `tests/download.rs`, `tests/security.rs`.

| Test | Input | Result |
|---|---|---|
| `a_download_works_once` | the same id twice | 200 with the bytes, type, length and the safety headers; 404 |
| `a_download_ends_after_its_time` | the lifetime set to 0 by the test | 404, and the file is gone |
| `an_unknown_download` | another id; `..%2Fa`; an empty one | 404, the same answer as for a used one |
| `a_download_needs_the_cookie` (`tests/security.rs`) | no cookie; a wrong one; a foreign `Host` | 401, 401, 403; the id still works afterwards |
| `the_name_of_a_download_is_only_a_name` | a name with quotes, `\r\n`, `é` and `/` | one header, no line break in it, the name can be read back |
| `the_files_go_when_the_server_stops` | an offered file, `Running::stop` | the folder is empty |
| `a_download_does_not_fill_the_memory` | a file of 200 MiB read slowly | it is sent in pieces |
| `other_methods_do_not_use_a_download_up` (added) | `POST` and `HEAD` | 405; the id still works |
| `a_download_that_breaks_off_leaves_no_file` (added) | the client goes away after the head | the file is gone, the id gives 404 |
| `the_end_of_the_server_ends_a_download` (added) | the server stops while a client reads slowly | the client gets less than was announced; the folder is empty |
| `files_of_an_earlier_run_are_deleted` (added) | a file of two days ago and one of now, then a start | only the new one is left |
| `only_the_user_can_read_the_folder` (added, Unix) | the folder was there with 755 | 700 |
| `nothing_is_offered_after_the_end` (added, in `download.rs`) | `offer` after `stop` | a failure; the file is deleted |
| `only_files_of_the_folder_are_offered` (added, in `download.rs`) | a file elsewhere | a failure; the file is still there |

Commit: `feat: offer a finished file as a download that works once`

## Decisions left to the package

- **"Do not replace" on each system:** one way for all three: a hard link to the target, which fails when the name is taken, and then the temporary name is deleted. The standard library has no rename on Windows that refuses, and `CreateHardLink` refuses as `link` does. A file system without hard links: the target is created empty with `create_new`, which refuses too, and the temporary file is renamed over it. So nobody ever sees half a file under the name, which copying would show, and no second copy needs space.
- **A download that broke off does not keep its id.** "Works once" is then true without exception, the file can be deleted at once, and the page can export again. The time limit is for the start of a download, not for its length.

Further decisions:

- **One pass over each record.** For a JSON array a record above 1 MiB is written while it is checked. When it proves broken, the file is cut back to where it began. So what was checked is what was written, also when the file changes on disk meanwhile.
- **Links.** `resolve_new` gives the place where a link leads, so a replacement keeps the link, as Save does. `export` itself never follows a link at the target: one that is put there after the check is replaced, and nothing outside the root is written. A link to nothing inside the root counts as an existing file.
- **The temporary file** is `.<name>.bigjson-<random>.tmp`, as for Save (spec, section 11). If it is to replace a file, only the user can read it until it gets the permission bits of the old one.
- **The name of a download** is the part after the last `/` or `\`, without control characters; `download` when nothing is left.
- **The temporary folder of downloads.** On Unix a file loses its name as soon as its download begins, so nothing is left however it ends. On Windows it is deleted when the download ends.
- **A download that runs when the server stops** gets the time that every request gets, 0.7 seconds, and is then cut off. The browser sees it, because it knows the length.
- **The log** (`--verbose`) names `/download/` without the id, which still works when a request was refused.

## After the review

One commit for each, on the branch `claude/p2-2f-hardening`.

| Point | Test | Result |
|---|---|---|
| The temporary file is replaced by a link or another file during the export | `a_file_in_the_place_of_the_temporary_one_is_not_taken` (Unix) | `Write`; no bits change; the target is as before; what was planted stays |
| `--clear-cache` | `clearing_empties_the_cache` | `downloads` is emptied, too |
| Too many downloads wait | `only_some_downloads_wait_at_once` | the ninth is refused with `write_failed`, by `place` and by `offer` |
| The browser takes nothing of a download | `a_download_that_nobody_reads_is_ended` | the file is closed and gone after a pause of 5 minutes, which the test makes short with `Hooks::download_pause_max` |
| Names that Windows cannot have | `a_name_that_windows_cannot_have_is_refused` | `not_found` on every system |
| The path in the message of a failed download | `a_failed_download_does_not_show_where_it_was_written` | `Failure::of_download` names no path |
| `stop` deletes the files | `the_files_go_when_the_server_stops` | looked at while the runtime still runs |

**Decision:** on Unix the temporary file is told by its device and number while it is still open. On Windows stable Rust gives only the time at which it was made and its size, so there the rights of the folder are the guard.

After the second review:

| Point | Test | Result |
|---|---|---|
| A link in the cache, or a folder of the user beside a linked one | `a_link_in_the_cache_is_not_followed`, `a_neighbour_of_a_linked_folder_is_not_ours`, `a_start_deletes_nothing_behind_a_link` (Unix), `a_folder_that_is_not_ours_gets_no_file` | nothing behind it is deleted, written or changed; `--clear-cache` says what it left; a download is refused with `write_failed` |
| Other old files in the folder of downloads | `files_of_an_earlier_run_are_deleted` | a start deletes only names that bigjson gives |
| A name that was free only a moment ago | `a_name_that_was_just_free_can_be_used_at_once` | the export succeeds |
| Each look at the temporary file | `a_file_that_was_swapped_at_the_last_moment_is_no_success`, `a_temporary_file_that_somebody_wrote_to_gets_no_name`, `a_reserved_name_that_somebody_took_is_not_deleted` | an error; the file of the other one stays |
| The connection of a download that nobody reads | `a_download_that_nobody_reads_is_ended`, `a_write_that_waits_ends_when_the_connection_is_closed` | the server closes it, with `src/server/connection.rs` |

**Decision:** after the rename, Windows knows the file only by its size. The time at which it was made is not kept with a name that was free less than 15 seconds ago.

A linked folder of copies, on the branch `claude/p2-2f-linked-copies`:

| Test | Input | Result |
|---|---|---|
| `nothing_is_copied_behind_a_link` (Unix) | `copies` is a link to a folder, to nothing, to a file; a file | a dropped file is refused with `upload`; nothing is written, no bits change |
| `what_lies_behind_a_linked_folder_of_copies_is_not_allowed` (Unix) | a root, and `copies` as a link to a folder outside | `outside_root`, also for a new file |
| `a_link_in_the_cache_is_named_once_in_the_terminal` (Unix) | `copies` and `downloads` are links | one line for each on a start; nothing without links |

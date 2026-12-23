# bigjson phase 1, package 1e: task list

**Package:** "1e: Command line, file browsing, preferences" of `2026-12-23-bigjson-phase-1-viewer.md`. Branch `claude/p1-1e-files-and-settings`.

**Goal:** the parts of `crates/bigjson` that know the user's disk, each working from tests. The program itself still prints only its version.

Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. The tests in the tables below exist under exactly these names. Tests marked "added" are not in the phase plan.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Files

| Task | Files |
|---|---|
| 1 | `crates/bigjson/src/{lib,failure,folders}.rs`, `crates/bigjson/tests/folders.rs` |
| 2 | `crates/bigjson/src/cli.rs`, `crates/bigjson/tests/cli.rs` |
| 3 | `crates/bigjson/src/browse.rs`, `src/browse/{access,paths}.rs`, `crates/bigjson/tests/access.rs` |
| 4 | `src/browse/list.rs`, `crates/bigjson/tests/browse.rs` |
| 5 | `src/browse/locate.rs`, `crates/bigjson/tests/locate.rs` |
| 6 | `src/browse/upload.rs`, `crates/bigjson/tests/upload.rs`; the constant `COPY_NAME_MAX_BYTES` in `crates/bigjson-core/src/limits.rs` |
| 7 | `crates/bigjson/src/prefs.rs`, `crates/bigjson/tests/prefs.rs` |

## Task 1: failures and folders

- [x] Unit tests in `src/failure.rs` and `src/folders.rs`, tests in `tests/folders.rs`

| Test | Input | Result |
|---|---|---|
| `every_code_of_the_core_has_its_code_here` | every entry of `ErrorCode::ALL` of the core | the JSON text of the protocol code equals `as_str()` |
| `the_message_of_the_core_stays` | `Error::NotFound { path: "a.jsonl" }` | code `not_found`, message `No file at a.jsonl` |
| `under_puts_everything_below_one_folder` | `Folders::under(data, start)` | `cache/index`, `cache/copies`, `config` below `data`; `user` empty; `spotlight` `false` |
| `clearing_empties_both_folders` | files in `index` and `copies`, one in `config` | the first two are empty, the third is untouched; a second call is `Ok` |
| `only_old_copies_are_removed` | copies that are 6, 7 and 8 days old at `now` | 2 removed; the first is still there |
| `a_name_file_goes_with_its_copy` | one old copy with its name file | neither is left, and the count is 1 |
| `the_variable_moves_everything` (added, unit) | `find` with the variable set, empty, and relative | below that folder; as without it; below the current folder |

- [x] Commit: `feat: add failures and the folders of bigjson`

## Task 2: the command line

- [x] Tests in `tests/cli.rs`

| Test | Input | Result |
|---|---|---|
| `every_option_has_its_long_and_short_form` | `-p 5000 --host 0.0.0.0 --no-open --read-only --root a --root b --as jsonl --no-cache --clear-cache -v x.json y`; the long forms of `-p` and `-v` | the fields of `Options`, with two roots and two files |
| `nothing_given_is_the_default` | no arguments | `None`, `false`, no files |
| `wrong_options_have_exit_code_2` | `--nope`; `--port 70000`; `--as csv`; `--host example.com` | `exit_code()` is 2 |
| `help_lists_every_option` | `--help` | exit code 0, each option of spec, section 13, is in the text; `BIGJSON_DATA_DIR` is not |

- [x] Commit: `feat: read the command line`

## Task 3: which paths are allowed

- [x] Tests in `tests/access.rs`

| Test | Input | Result |
|---|---|---|
| `without_roots_every_path_is_allowed` | a file anywhere | its canonical path |
| `a_path_outside_is_refused` | root `in/`, file `out/a.json` | `outside_root`, `<path> is outside the folders given with --root` |
| `a_relative_path_starts_at_the_start_folder` | the path `a.json`; the root `in` with `in/a.json` | the files below `start` |
| `dots_do_not_lead_out` | `in/../out/a.json` | `outside_root` |
| `a_link_does_not_lead_out` (Unix) | `in/link` to `out/a.json`; `in/folder` to `out/` | `outside_root` for both |
| `a_link_into_the_root_is_allowed` (Unix) | `out/link` to `in/a.json` | the path of `in/a.json` |
| `a_folder_with_a_longer_name_is_outside` | root `in/`, file `in2/a.json` | `outside_root` |
| `the_folder_of_copies_is_always_allowed` | a file in `copies` with root `in/` | its path |
| `a_missing_path_does_not_say_what_is_outside` | root `in/`, `out/no.json` | `outside_root` |
| `a_root_must_be_a_folder` | a file; a path that does not exist | `not_found` for both, with the two messages |
| `a_missing_path_inside_is_not_found` (added) | root `in/`, `in/no.json` | `not_found` |
| `a_broken_link_does_not_say_what_is_outside` (added, Unix) | `in/link` to `out/no.json`; a link to itself | `outside_root` for both |

- [x] Commit: `feat: check paths against --root`

## Task 4: listing and completion

- [x] Tests in `tests/browse.rs`

| Test | Input | Result |
|---|---|---|
| `folders_come_first_then_names` | `b.json`, `A.jsonl`, `z/`, `note.txt`, `all: false` | `z`, `A.jsonl`, `b.json` |
| `all_shows_every_file` | the same with `all: true` | `note.txt` is there |
| `the_three_extensions_in_any_case` | `a.JSON`, `b.NdJson`, `c.jsonl`, `d.json5` | the first three |
| `an_empty_path_is_the_start_folder` | `path: ""`; also with roots that do not hold `start` | the entries of `start`; those of the first root |
| `the_parent_stops_at_a_root` | a root, a folder in it | `null`; the root |
| `ten_thousand_entries_at_most` | 10,001 files | 10,000 entries, `cut: true` |
| `a_broken_link_is_listed_without_size` (Unix) | a link to nothing, `all: true` | `kind: "file"`, `size` and `mtime` `null` |
| `completion_ends_folders_with_a_separator` | `<start>/d` with `data/` and `d.json` | both, the folder with the separator |
| `completion_gives_twenty_at_most` | 30 files that fit | 20 paths |
| `completion_shows_nothing_outside` | a prefix outside the roots | no paths |
| `recent_files_keep_their_order` | three paths, one deleted, one outside the roots | two entries, the deleted one with `size: null` |
| `a_file_is_not_a_folder` (added) | `fs.list` of a file | `not_found`, `<path> is not a folder` |
| `a_link_that_leads_out_is_not_shown` (added, Unix) | a root with links to a file outside, there and not there | neither is listed or completed |
| `hidden_names_are_completed_when_asked_for` (added) | `.x/` and `a/`; the prefixes `<start>/` and `<start>/.` | `a/`; `.x/` |

- [x] Commit: `feat: list folders, complete paths and describe recent files`

## Task 5: finding a dropped file

- [x] Tests in `tests/locate.rs`; unit tests in `src/browse/locate.rs`

| Test | Input | Result |
|---|---|---|
| `found_by_hashes_is_sure` | name, size, time and both hashes of a file in a folder of `near` | its path, `sure: true` |
| `without_hashes_it_is_not_sure` | the same without `head` and `tail` | its path, `sure: false` |
| `another_content_is_no_match` | same name, size and time, another byte | no match |
| `two_equal_files_are_both_named` | two copies in two folders | two paths, `sure: true` |
| `a_path_is_named_once` | a file in a `near` folder and below `start` | one path |
| `the_depth_is_counted` | 4 and 5 levels below `start`; 3 and 4 below a folder of `user` | 4 and 3 are found, 5 and 4 are not |
| `downloads_is_searched` | `Folders.user` holds `Downloads` with the file | its path |
| `roots_limit_the_search` | the file is outside the roots | no match |
| `the_time_is_kept` (unit) | the function that reads a folder sleeps for 10 seconds | an answer after at most 2.5 seconds |
| `a_folder_that_hangs_does_not_hide_the_others` (added, unit) | only the `near` folder hangs | the file below `start` is found |
| `large_files_are_compared_at_both_ends` (added) | a file above 128 KiB; a change in the last byte | found; not found |
| `the_answer_of_mdfind_is_read` (added, unit, Unix) | a command that prints two paths with a zero byte after each; one that sleeps | the two paths; nothing, in time |

- [x] Commit: `feat: find a dropped file on the disk`

## Task 6: copies

- [x] Tests in `tests/upload.rs`

| Test | Input | Result |
|---|---|---|
| `the_header_never_makes_a_path` | `..%2F..%2Fx.json`, `%2Fetc%2Fx.json`, `C%3A%5Cx.json`, `CON.json`, 5,000 letters, a name with a zero byte | the copy lies directly in `copies`, under a name that the server chose |
| `the_extension_is_kept` | `a.b.JSONL`, `noextension`, `x.exe%00.json` | `.jsonl`; none; `.json` |
| `two_uploads_do_not_meet` | the same name twice | two copies, each with its name file |
| `the_name_is_kept_for_display` | `ä b.json`; `a/b.json`, `a\b.json`; a control character; 5,000 letters with `ä`; the name file deleted | as in the phase plan |
| `a_dropped_upload_leaves_nothing` | `write`, then drop | the folder is empty |
| `only_the_user_can_read_it` (Unix) | a finished copy | 600; the folder 700 |
| `a_name_that_cannot_be_decoded_is_refused` (added) | `%FF`, `%zz`, `%4` | `upload`, no file |

- [x] Commit: `feat: store copies of dropped files`

## Task 7: preferences

- [x] Tests in `tests/prefs.rs`

| Test | Input | Result |
|---|---|---|
| `defaults_without_a_file` | an empty folder | the defaults, no `Failure`, no file written |
| `a_value_is_there_in_the_next_run` | each key of `PrefsSet` once, then `open` again | the same values |
| `two_programs_do_not_lose_changes` | two stores, one sets `wrap`, the other `theme` | a third store has both |
| `a_damaged_file_gives_defaults_once` | `{` in the file | the defaults and `internal`; `set` then writes a good file |
| `unknown_keys_stay` | `"later": 1`, then `set` | `later` is still in the file |
| `the_history_has_a_limit` | 210 filters, 20 starred; 230 filters, 20 starred | 210; 220: the 200 newest not starred, and the 20 starred |
| `twenty_recent_files` | 25 files, then the third again | 20 paths, the third first |
| `only_the_user_can_read_the_file` (Unix) | after `set` | 600 |
| `a_folder_that_cannot_be_written` | the folder's path is a file | `internal`, and `prefs()` has the new value |
| `a_change_that_was_not_stored_is_stored_with_the_next` (added) | a `set` that fails, then the folder can be written, then another `set` | the file has both |

- [x] Commit: `feat: store preferences and recent files`

## Decisions left to the package

| Point | Answer |
|---|---|
| Names of the copies | 32 random hex digits (128 bits of `getrandom`), then the extension in lower case, if it is 1 to 16 ASCII letters and digits. The extension `.name` is left out, so that a copy never looks like a name file. |
| Text of `--help` | The meanings of spec, section 13, as the doc comments of the fields of `Options`. |
| Query for `mdfind` | `/usr/bin/mdfind -0 -name <name>`: by name only. Name, size, time and hashes are checked by bigjson. Untested on a Mac. |
| Order of the search | All places at the same time, each with its own thread, so that a folder that hangs does not hide the others: each `near` folder, the start folder, each folder of `user`, Spotlight. The answer names the paths in this order. At most 32 threads for folders in one search (`SEARCH_THREADS_MAX` in `src/browse/locate.rs`), and two for Spotlight; with more folders, the `near` folders wait. A place in which an earlier search still hangs is left out. Within a place, higher levels come first. Links to folders are not followed. |

Further decisions:

- A link in a root that leads outside is not listed, completed or found, whether its target exists or not.
- Completion ignores case, gives folders first, offers all files (the request has no `all`), and offers names with a leading dot only when a dot was typed.
- A value of the wrong type in the preferences file counts as its default; the rest of the file is used. In the history and the recent files only the entry that cannot be read is left out.
- `browse::shown_path(&Path) -> String` is public beside the items of "Seams": a path as text for messages, on Windows without the prefix of the canonical form. The server needs it for `path` of an open file and for `roots` of `hello`.
- A path that is not UTF-8 is listed, but not completed, not found by `fs.locate` and not remembered as recent: no message can name it.
- A preferences file that is damaged is replaced by the next `set`. One that is there and cannot be read, for example without permission, is left alone, and `set` gives `internal`.

After the review:

- With roots, a path is followed step by step. `outside_root` also when a step leaves the roots, or goes up with `..` outside them, although the path ends inside. A link from outside into a root stays allowed, and so do `..` at the front of a relative path: the folders around the start folder are known to be there.
- A path of more than 4,096 bytes (Windows: 32,767) is refused with `not_found` and "The path is too long", before a look at the disk. The number is the limit of the systems and not one of the spec, so it is `PATH_MAX_BYTES` in `src/browse/access.rs`.
- After a failed `write`, every further `write` and `finish` give the same failure, and the copy is deleted.

Smaller tests that were added while building are not listed above: they are in the test files.

# bigjson phase 2, package 2h: Sources on the command line — Task list

**Goal:** files are given as plain arguments, by a manifest, by a folder, or through standard input, which carries either the data itself or a list of paths.

**Spec:** sections 12 ("File access"), 13 ("Several files at once"), 14 ("Standard input"), 17 and 20 of the [design](../specs/2026-12-23-bigjson-design.md). The package wrote these parts itself, as its brief asked. The rules are those of "Global Constraints" and "Rules for every package" in the [plan of phase 2](2026-12-23-bigjson-phase-2-filter.md).

Each task: write the tests, see them fail, write the code, see them pass, run the checks, commit.

## Files

| File | What changes | Task |
|---|---|---|
| core `src/limits.rs` | The numbers of sections 13 and 14 | 1 to 4 |
| `crates/bigjson/src/cli.rs`, `tests/cli.rs` | The options, in the order in which they were given | 1 |
| `src/sources.rs` (new) | Reads manifests and lists of paths; counts the files | 2 |
| `src/browse/folder.rs` (new), `src/browse/list.rs` | The JSON-like files of a folder | 2 |
| `src/server.rs`, `src/server/program.rs`, `src/prefs.rs` | Opens what the sources name; exit codes; handles; messages that come later | 3, 4 |
| `src/pipe.rs` (new), `src/browse/upload.rs` | The copy of standard input: its kind, its writing, its end | 4 |
| `src/files.rs`, `src/files/watch.rs` | A file that bigjson itself writes | 4 |
| `tests/sources.rs`, `tests/pipe.rs`, `tests/support/program.rs` (new), `tests/start.rs` | Tests with the real program | 3, 4 |
| `web/src/banner.ts`, `web/test/banner.test.ts` | One notice for much growth | 5 |
| `web/src/styles/{layout,panels}.css` | Room beside a long list of files. Found by the test with 500 files | 6 |
| `web/e2e/sources.spec.ts` (new), `web/e2e/program.ts` | One test for each option, in the browser | 6 |
| `README.md` | The ways to give files | 7 |

## Task 1: the options

`tests/cli.rs`

- [x] `every_option_has_its_long_and_short_form`, `nothing_given_is_the_default`, `help_lists_every_option`: with the new options

| Test | Input | Result |
|---|---|---|
| `sources_keep_their_order` | `a --from-dir d b --from-file m --from-pipe c --from-dir e` | the seven in this order |
| `standard_input_is_read_once` | `--from-pipe` twice, with every two values | exit code 2 |
| `the_word_after_from_pipe_is_joined` | `--from-pipe paths`; `--from-pipe=paths`, `=paths0`, `=data`, `=csv` | the data and a file `paths`; each value; exit code 2 |
| `recursive_needs_a_folder` | `--recursive a.json` | exit code 2 |

## Task 2: what the sources name

`src/sources.rs`

| Test | Input | Result |
|---|---|---|
| `a_manifest_names_paths_and_kinds` | texts and objects, with and without `as`, a byte-order mark | the entries; paths from the folder of the manifest |
| `a_wrong_manifest_says_what_is_wrong` | no JSON, an object, `[1]`, an empty path, `as: "csv"`, an unknown name, no `path`, `[]`, UTF-16 | a message with the reason, and the number of the entry |
| `a_list_has_one_path_on_each_line` | `\n`, `\r\n`, blank lines, blanks in a name, `#`, no last line end, a byte-order mark | the paths |
| `a_list_with_zero_bytes_keeps_line_ends` | names with `\n` and `\r` | the paths |
| `a_long_list_is_refused` | the limit, and one byte more | read; refused, without reading on |

`tests/sources.rs`, in the test process: the order of a folder, `--recursive`, links, hidden folders, `node_modules`.

## Task 3: opening them

`tests/sources.rs`, with the real program where an exit code or the terminal counts

| Test | Input | Result |
|---|---|---|
| `every_way_opens_its_files` | a plain file, a manifest, a folder and a list together | the files in this order |
| `a_file_named_twice_opens_once` | the same file plain, in a manifest and through a link | one file, at its first place |
| `the_kind_of_an_entry_wins` | `--as json` and an entry with `as: "jsonl"` | this entry is JSONL, the others are JSON |
| `faults_of_a_source_do_not_stop_the_others` | each fault of section 17 beside a good file | the file is open; the terminal and the page name the fault |
| `only_faults_end_with_code_1` | each of them alone | exit code 1 and the message |
| `more_than_100_files_need_yes` | 100, 101, 101 with `--yes`, 101 plain ones, 60 and 60 from two sources, 100 with some named twice | open; exit code 2; open; open; exit code 2; open |
| `more_than_500_files_are_refused` | 501 with `--yes` | exit code 2 |
| `nothing_outside_the_roots_is_opened` | a manifest inside with an entry outside, one that is outside, a folder outside, a link that leads outside, a list | `outside_root` for each |
| `many_missing_files_are_told_in_short` | a list of 30 missing files and a good one | 30 lines in the terminal; 3 messages and one with the number on the page |
| `without_handles_the_rest_is_left_out` (Unix) | 150 files, `ulimit -n 128` | a message with the number; the page answers |

## Task 4: data from standard input

`src/pipe.rs`: the table of section 14 as a test of the function that decides (`the_kind_is_decided_as_soon_as_it_can`, cut into parts at every byte); a reader that fails, a disk that is full.

`tests/pipe.rs`, with the real program

| Test | Input | Result |
|---|---|---|
| `lines_can_be_read_while_they_arrive` | lines in parts, one of them cut in the middle | each part is in a window before the next is written; the end changes nothing |
| `a_document_opens_at_its_end` | a document in two parts | no file before the end; a document after it |
| `a_late_input_does_not_hold_up_the_page` | nothing for longer than the wait | the link, then the file |
| `the_copy_goes_when_the_program_ends` (Unix) | Ctrl+C while it reads, and after the end | no file in the folder of copies; exit code 0 |
| `a_file_that_changes_only_by_growing` | much data, fast | no `file.changed` with `changed` |
| `a_file_is_not_compared_while_it_is_written` (`src/files/watch.rs`) | the time of the copy has changed and its size not yet | the look waits; the file has grown |
| `input_that_is_not_text_is_refused` | UTF-16 | exit code 1; no copy stays |
| `a_full_disk_keeps_what_is_there` (Unix) | a limit for the size of files | a message in the terminal and on the page; the records stay |
| `a_terminal_is_no_pipe` (Linux) | a terminal as standard input | exit code 2 at once |
| `read_only_and_no_cache_write_the_copy_all_the_same` | both options | the file is there; no index is saved |
| `standard_input_beside_files` | a file, `--from-pipe`, a file | three files in this order |

By hand, on Linux with 4 cores: 2 GiB of JSONL (6.3 million records) in 3.6 seconds, with a peak of 40 MB of memory. Meanwhile 277 windows at random places: median 2 ms, 95% within 4.4 ms, the slowest 8 ms. Afterwards nothing is left in the folder of copies, and no index is saved.

## Task 5: notices of a file that goes on growing

- [x] `a_file_that_goes_on_growing_is_told_in_sums` (`web/test/banner.test.ts`): many growths in a row → the first at once, then one with the sum

## Task 6: in the browser

- [x] `web/e2e/sources.spec.ts`: a manifest, a folder, a list, data that arrives in parts; 500 files, with the page still usable

## Task 6b: adding and removing files on the page

Added while the package was built: the owner asked that files can be added and removed on the page, however they were given.

| File | What changes |
|---|---|
| `src/protocol/files.rs`, `web/src/protocol/` | `input?` of an open file: `arriving` or `ended`. The demo server has no standard input, so it never sends it |
| `src/files.rs`, `src/pipe.rs` | Closing standard input ends the reading and deletes the copy |
| `web/src/{sidebar,layout,session,banner}.ts` | `Find a file`, `Close N files`, `Close the others`, the question about standard input |

| Test | Result |
|---|---|
| `a_closed_input_is_read_no_further`, `closing_an_input_that_has_ended_deletes_it` (`tests/pipe.rs`) | the copy is gone; other files stay and open |
| `files are found by name when there are many`, `few files need no search`, `all files but one are closed`, `standard input is closed only after a question` (`web/test/sidebar.test.ts`) | as their names say |
| `files of a folder are closed and joined by others`, `what is piped in can be closed, and a file be dropped beside it` (`web/e2e/sources.spec.ts`) | 100 files, three closed, one added, the same list after a reload of the page |

## Task 7: the end

- [x] `README.md`, each line tried by hand
- [x] All checks of the brief; the new tests 50 times in debug and in release, with 1, 2 and 8 threads, beside a build

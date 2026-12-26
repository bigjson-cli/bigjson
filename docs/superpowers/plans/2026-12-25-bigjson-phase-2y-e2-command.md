# bigjson phase 2y, package e2: `bigjson export` — Task list

**Package:** "Package e2: `bigjson export`" of the [plan](2026-12-25-bigjson-phase-2y-queries.md). Branch `claude/p2y-e2-command`, on top of `claude/p2y-d3-server`.

**Goal:** `bigjson export` writes the same bytes as the page, for scripts and pipes, and ends cleanly whatever happens to its input, its output and its terminal.

Work is test-first: the tests of a task, see them fail, the code, see them pass, commit. Tests marked "added" are not in the phase plan.

## Files

| File | What changes | Task |
|---|---|---|
| `crates/bigjson-core/src/save/target.rs`, `src/save.rs` | `delete_unfinished`: a program that ends at once takes its unfinished files along. Not a file of this package: a commit of its own | 1 |
| `crates/bigjson/src/export/command.rs` (new) | The command: `run_export`, and `refuse_words` for what clap says | 2, 3, 4 |
| `crates/bigjson/src/export.rs` | One `mod` line | 2 |
| `crates/bigjson/src/lib.rs`, `src/main.rs` | Hand the command on, and start it | 2 |
| `crates/bigjson/src/server.rs`, `src/server/program.rs` | `printable`, `complain`, `Interrupts` and the panic hook for the command | 2 |
| `crates/bigjson/src/pipe.rs` | `copy_all`: standard input to its end | 3 |
| `crates/bigjson/tests/export_command.rs` (new) | The tests below, with the real program | 2, 3, 4 |

## Task 1: nothing unfinished stays

The work on a record, and bringing a large file to the disk, can go on after Ctrl+C. The command does not wait for them, so somebody else has to delete the file under its temporary name.

| Test (`save/target.rs`) | Input | Result |
|---|---|---|
| `what_is_unfinished_can_be_deleted` | a temporary file that is being written, one that has its name, one that another file has replaced | the first is gone and gets no name; the others stay, and so does one that is just getting its name |

- [x] Commit: `feat: delete the unfinished files of a program that ends at once`

## Task 2: from a file

| Test (`tests/export_command.rs`) | Input | Result |
|---|---|---|
| `it_writes_to_standard_output` | a file of lines and a document, each format | the bytes; only the sentence on the error output |
| `the_page_and_the_command_write_the_same` | 12 pairs of filter and query with settings, each format; the server in the test against the program | equal files |
| `the_format_follows_the_name` | the endings, `.CSV`, `.txt`, with and without `--format` | that of `--format`, then of the ending, then `jsonl` |
| `a_list_inside_a_document` | `orders`, `data.orders`, `."a.b"`, `orders[0]`, `nothing`, `name` (a text); a file of lines | exported three times; code 2 four times |
| `what_is_wrong_is_told_with_its_place` | a filter, a query, a query file with an error on line 3, `--missing nul`, a table without columns, texts that are too long | code 2; option, message, line and column; no file is made |
| `an_existing_file_is_kept` | `--out` on a file that is there; with `--overwrite`; on the input itself, by a link and by another name | code 1; replaced; code 1, untouched |
| `broken_and_failed_records_are_told` | 3 broken ones, one above the limit; one of each | the sentence; code 0 |
| `names_do_not_reach_the_terminal_as_they_are` | a file name, a query, and a second file name for clap, with escape sequences | without control characters |
| `it_starts_no_server` | while it runs | no port is bound, no session and no recent file is written |
| `a_target_that_cannot_be_written` (added) | a folder, a folder that is not there, `-`, something that is no regular file | code 1, for `-` code 2; the reason |
| `a_file_that_cannot_be_read` (added) | nothing there, a folder, UTF-16, a path of 5,000 characters | code 1; the reason |
| `a_document_that_breaks_off` (added) | a document without its end | the records before; the sentence says where it is broken; code 0 |
| `a_table_from_a_sample_says_so` (added) | a table without a query, of more records than a sample has | the sentence before the closing one |
| `a_list_at_the_end_of_a_large_document` (added) | a list behind 300,000 other members | exported: the index is waited for |
| `the_index_is_kept_and_used` (added) | with and without `--no-cache`, a file whose index is saved, and the same as standard input | a file in the cache, or none |
| `a_file_that_changes_meanwhile` (added) | the file gets shorter, is written over, grows, gives its name to another one, while a pipe holds the export | `The file changed since it was opened`, twice; the records from before, twice |

- [x] Commit: `feat: export from the command line, from a file or a pipe`, with tasks 3 and 4: without the clean end, the copy of standard input would stay

## Task 3: from standard input

| Test | Input | Result |
|---|---|---|
| `standard_input_is_exported` | lines, a document, nothing, a pipe that is slow | the outputs; the copy is gone afterwards |
| `a_writer_that_is_killed_ends_the_input` (added, Unix) | a writer that is killed after two lines | the two; no copy |
| `a_terminal_is_no_input` (added, Linux) | a terminal as standard input, by `script` | code 2 and the sentence, at once |
| `standard_input_that_cannot_be_read` (added, Unix) | a folder as standard input | code 1; no copy |

## Task 4: the end

| Test | Input | Result |
|---|---|---|
| `head_ends_it_quietly` (Unix) | standard output closed after one line | code 0, nothing on the error output |
| `a_full_disk` (Linux) | `/dev/full` as standard output | code 1, the reason |
| `a_signal_leaves_nothing` (Unix) | SIGINT, SIGTERM, SIGHUP and SIGQUIT in the middle, held by a slow pipe as input | code 1; no target, no temporary file, no copy |
| `a_signal_while_it_writes` (added, Unix) | a signal while an endless query writes to `--out`, with a file to replace and without | code 1, `Stopped. Nothing was written.`; the folder is as before |
| `a_signal_ends_it_when_nobody_reads` (added, Unix) | standard output, and then both outputs, are a pipe that nobody reads | code 1, soon |
| `progress_on_a_terminal` (added, Linux) | a terminal as the error output | `Exporting …%`, wiped before the sentence |

By hand: the launcher (`the_launcher_hands_it_on`), and 2 GiB into `| head -1`, `| wc -l` and `--out`.

## Decisions left to the package

- **`Files` in a runtime of its own,** without a watcher. The profile is taken only for a table without a query.
- **Standard output is written through `io::stdout().lock()`.** The writer hands on 256 KiB at a time, so its buffer for lines costs one more small write for each of them. It changes no line ends on any system, and it writes to a Windows console in the right encoding, which a plain `File` does not.

## Further decisions

- **A signal** sets the signal of the export and waits 400 ms for it. Whatever goes on then is left behind: the unfinished file and the copy are deleted, and the program ends. If the new file got its name in that time, the export is done, and says so with code 0.
- **No sentence can hold up the end.** It is written on a thread of its own, and a signal, or a short time after one, ends the wait.
- **The filter is compiled before the file is opened,** as the query is, so that a wrong one is told first. So are the words of `--in` read; whether they lead to a list is known later.
- **`--in ""` and `--filter ""`** are none, as a blank text in the filter bar. `--in` for a file of lines is refused with code 2.
- **`--out -`** is refused with code 2: standard output is what there is without `--out`, and a file of that name is `./-`.
- **`--excel` and `--no-guard`** change nothing for JSONL and JSON. A `--missing` that is no JSON is refused also where it changes nothing, as in the page.
- **With `-`, `--out` is looked at before standard input is read,** too: nobody shall wait for 3 GiB to hear that the file exists.
- **Standard input that breaks off with an error** of the system exports nothing, code 1. That a writer was killed cannot be seen: its data ends there.
- **Of the copies of others** an export from `-` deletes only those that are 7 days old and have a lock file that nobody holds: a crash has left them. A copy without one can be an upload of a server that runs.
- **A link to something that has no name,** such as `/dev/stdout` when that is a pipe or a deleted file, is refused as a target, also with `--overwrite`: the link would be replaced, and no byte would come out. The core refuses it, too, for the page. A link that leads nowhere is replaced itself.
- **Records that were left out** for their size or their work are told in one sentence that is true with and without a query: `2 that are too large or took too much work: the first is record 17`. The plan had "that the query could not finish".
- **A document that is broken in the middle** is exported up to there, as in the page, and a sentence says so. The code is 0, as for broken records.
- **A file that was changed in place** while it was read ends the export with code 1, because the output can hold a part of each state. For `--out` that is found out before the new file gets its name. The rule is that of the page and about the open file: a log that goes on is no change, also when it is moved away or deleted meanwhile, and neither is another file that got the name.
- **Bringing a large file to the disk** is work of the system that no signal ends. The sentence comes in time and the unfinished file is gone, but the program itself is there until the system lets it go.
- **Progress** is not shown when the records go to a terminal themselves: the two would mix.
- **A message** repeats at most 1,000 characters of what was wrong.

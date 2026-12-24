# bigjson phase 2, package 2b-3: Filtered views in the server — Task list

**Goal:** a tab opens a view with a filter, gets its windows, its count and its export, and everything ends properly: when the filter is replaced, the count is stopped, the tab goes, the file changes or a pass has a fault.

**Plan:** section "Package 2b-3" of [2026-12-23-bigjson-phase-2-filter.md](2026-12-23-bigjson-phase-2-filter.md), with "Rules of the protocol that need no new type" and "Core: the pass" under its "Seams". **Spec:** sections 6, 7, 8, 11, 12 and 17 of the [design](../specs/2026-12-23-bigjson-design.md).

The tests of the plan exist under exactly their names; "added" marks those that the plan does not have. Where input and result are left out, they are those of the plan. Each task: write the tests, see them fail, write the code, see them pass, run the checks, commit, push.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Files

All in `crates/bigjson/`, and `same-file` in both manifests.

| File | What changes | Task |
|---|---|---|
| `src/files/passes.rs` (new) | The one `Passes` of the program and its threads | 1 |
| `src/server/testing.rs` | `PassGate`; the hooks `pass_gate`, `pass_fault`, `open_gate`; `Load::passes` | 1, 6 |
| `src/files/track.rs` | The gate before each chunk; a failed index ends the passes of its container | 1, 2 |
| `src/session/filter.rs` (new) | A condition as a `RecordTest`; the filter of a view; the task that tells its count | 2, 4 |
| `src/session/requests.rs`, `src/files/hub.rs`, `src/server/work.rs` | `view.open` with a filter; `cancel` of a count | 2, 4 |
| `src/session/windows.rs` | Windows of a filtered view | 3 |
| `src/session/tab.rs` | `view.count` in line; what a request ends with | 4, 5, 6 |
| `src/files.rs`, `src/files/watch.rs` | Growth and changes reach the passes; `document_until` | 4, 6 |
| `src/session/export.rs`, `src/session/message.rs`, `src/server.rs` | The export and its end | 5 |
| `tests/filter.rs`, `tests/export.rs` (new), `tests/{requests,security,windows,watch}.rs`, `tests/support/` | Tests | 2 to 6 |

## Task 1: the threads

| Test (added) | Input | Result |
|---|---|---|
| `the_threads_come_with_the_first_filter` (`src/files/passes.rs`) | the threads of a server before a pass is opened, after two, and after the end | none; all cores but the spare ones, once; all have ended |
| `the_threads_end_with_the_files` (`src/files/passes.rs`) | the files are stopped while a filter is held | all threads end |
| `a_thread_of_a_pass_has_the_stack_of_conditions` (`src/files/passes.rs`) | a test that uses three quarters of `STACK_BYTES` | it ends |
| `a_gate_lets_so_many_through` (`src/server/testing.rs`) | three threads, one chunk is let through, then a signal is set, then all | one is counted; the stopped one is not; the rest |


## Task 2: opening

- [x] `a_condition_is_a_record_test` (`src/session/filter.rs`), `a_filter_names_the_texts_to_mark`, `a_wrong_filter_changes_nothing`, `a_filter_that_is_too_long_is_refused`, `an_empty_filter_is_none`, `a_schema_view_is_refused`

| Test (added) | Input | Result |
|---|---|---|
| `a_long_text_does_not_wait_for_a_thread` (`src/server/work.rs`) | both places for conditions are taken; a text above 1 MiB | `filter` at once: the length is checked first |
| `blank_is_what_the_language_calls_blank` (`src/session/filter.rs`) | texts of white space of every kind; the same with a letter | blank exactly when `cond::analyze` finds no token and no error |
| `a_view_that_is_stopped_while_it_opens_is_not_there` (`tests/filter.rs`) | `cancel` of a `view.open` whose condition waits for a thread | one `cancelled`; no pass is in use |
| `a_failed_index_ends_the_passes` (`tests/filter.rs`) | a document whose index fails | windows and the view fail with `read_failed`; nothing waits |


## Task 3: windows

- [x] `a_filter_shows_only_matches`, `a_window_far_away_is_answered_first`, `a_search_says_how_far_it_is`, `a_search_can_be_stopped`, `go_to_a_number_under_a_filter`, `numbers_are_exact_when_the_index_is_done`, `a_filter_on_members`, `a_filter_in_a_zoomed_container`

| Test (added) | Input | Result |
|---|---|---|
| `the_place_of_a_search` | an `{id}` that does not match, one that is no record, a `{fraction}`, `inclusive: false`, a `count` of 0 and one of 1,000 | as in "Rules for windows" |
| `a_window_of_matches_has_four_mib_at_most` | nine matches of 1 MiB with `whole` | four of them and `end: null`; the next request goes on |
| `a_broken_document_ends_its_matches` | a document with a syntax error | `end: "end"` with `syntaxError` |


## Task 4: the count

- [x] `the_count_ends_with_done`, `counts_are_not_too_frequent`, `a_count_can_be_stopped`, `a_stopped_count_starts_again_with_a_new_view`, `a_new_filter_stops_the_old_pass`, `two_tabs_with_the_same_filter_share_the_work`, `closing_a_tab_ends_its_passes`, `a_fault_is_told_and_the_server_goes_on`, `a_filter_on_a_growing_file`, `a_file_that_changed_in_place_ends_its_pass`, `too_large_records_are_told`

| Test (added) | Input | Result |
|---|---|---|
| `a_count_waits_for_its_turn` (`src/session/filter.rs`) | the function that decides when a count is told, with times given to it | at most `PROGRESS_EVENTS_PER_SECOND` in any second; they do not stop |
| `the_last_count_stays_in_line` (`src/session/tab.rs`) | counts of two views for a tab that reads nothing | the newest of each; `done` and `cancelled` are never replaced by one that is neither |
| `a_count_that_is_done_cannot_be_stopped` | `cancel` twice, after `done` and after `cancelled` | empty answers and no further event |
| `a_line_condition_goes_on_when_a_saved_index_is_thrown_away` | a saved index that does not fit, `$line > 1` | the count ends |

- [x] Commit, tasks 1 to 4 in one, because none of them compiles without a warning before the others are there: `feat: open views with a filter, with their windows and their count`

## Task 5: export

- [x] All tests of the plan in `tests/export.rs` and `tests/security.rs`

| Test (added) | Input | Result |
|---|---|---|
| `an_export_without_a_filter_has_every_record` | lines; an empty file | the same bytes; nothing |
| `an_export_of_a_document_waits_for_its_index` | a document whose index is held; two exports, one of which is stopped | nothing is written before the index is done; then all records of the other |
| `a_download_that_breaks_off_shows_no_path_of_ours` (Unix) | the unfinished file is deleted by somebody else | `write_failed` without a path |
| `a_large_export_is_complete` | matches of 128 KiB in many chunks | the bytes that were asked for |
| `few_exports_run_at_once` | more exports than the limit, the gate shut | the others wait and can be stopped; all end when the gate opens |
| `an_export_goes_on_when_its_view_is_closed` | `view.close`, then the gate opens | the file is complete |
| `an_export_ends_with_its_file` | `file.close` while the gate is shut | `not_open`; no file is left |
| `the_end_of_the_server_leaves_no_part_of_an_export` | exports by path and by download, then `Running::stop` | no file is left |
| `a_file_that_is_opened_meanwhile_is_not_replaced` | the target is opened while the export runs | `write_failed`; the file as before |
| `a_failed_export_shows_no_path_of_ours` | the folder for downloads is a file | `write_failed` without a path |

- [x] Commit, with task 6, because both change what a request ends with: `feat: export the records of a view, and stop reading a document that nobody waits for`

## Task 6: what is left

- [x] `requests_of_later_phases_are_refused` keeps the requests of phases 3 and 4

| Test (added) | Input | Result |
|---|---|---|
| `opening_a_document_can_be_stopped` (`src/files.rs`) | a file with 16 MiB of blanks before its value, a signal that is set | `cancelled` |
| `closing_ends_a_file_that_is_being_opened` (`tests/requests.rs`) | a tab goes while its `file.open` is held; a file is closed while its `file.reload` is held | the work ends; the reload fails with `not_open` |


## Task 7: measure and end

- [x] 1,000 windows during a count over 2 GiB, with and without a pause of the index; a filter over 1 GiB through the server, its time and memory; 20 tabs; exports by path and by download; Ctrl+C during each
- [x] The tests 20 times in a row on two cores; nothing left in the temporary folder; each new test seen to fail once; the full checks

## Decisions left to the package

- **The index does not pause while a pass runs.** Measured over 2 GiB with windows one after the other during the count: beside the index the middle window took 1.8 ms and the 99th percentile 4 to 6 ms, with the index held back 1.8 ms and 3 to 5 ms, on four cores and on two. The count took 1.3 seconds both times. So the simpler way stays.
- **How many exports run at once:** 2 for all tabs, downloads included. Each reads and writes as fast as the disk allows, so more would only take turns. The others wait and can be stopped.

Further decisions:

- **What a pass is opened on:** the `Track` of the container, which is the same `Arc` as long as somebody holds it. So whoever holds a pass keeps the index going, too.
- **`cancel` of a count** looks for the view under the lock under which `view.open` was answered. So no `cancel` falls between the answer and the view.
- **The end of a view** takes its pass away at once, also when a task still holds the view for a moment.
- **How often a count is looked at.** As the index: after 2 ms at first and then less often, up to every 50 ms. So a small file is counted at once, and a pass that ends 700 chunks a second is not asked 700 times.
- **After a change on disk** the passes of the file end once, when the change is first told. A filter that is opened after that works on what the open handle reads.
- **A fault of a pass** is told with `view` and its own code. `changed` is told by `file.changed` alone.
- **Ctrl+C during an export** waits for its end, up to 10 seconds and not 0.7: one that is bringing its last bytes to the disk cannot be stopped there, and its unfinished file would stay.
- **An export ends** with `cancel`, with its tab, with its file and with the server, but not with its view: the pass goes on for it. One that is stopped after the file got its name is too late, and the file stays.
- **An open file as the target** is looked for before the export and once more after its last record, because it can take minutes.
- **An export or a search that waits while the file grows** can differ from a new one in one record: the old last line, when it had no line end.

## After the review

| Point | Test | Result |
|---|---|---|
| A test judged a thread by its end, another one a window that the server did not know yet | `a_gate_lets_so_many_through`, `numbers_are_exact_when_the_index_is_done` | both wait for the state that they need |
| A pass that fails had no last count | `a_filter_on_a_file_that_was_cut_off_has_a_last_count`, `a_failed_pass_has_one_last_count`, and the tests of faults | one last count with `cancelled`, before the reason |
| A view was dropped under the lock of the hub | `a_view_of_a_request_that_has_ended_is_given_back` | it is given back |
| Compiled conditions had no limit, and closed filters kept theirs | `a_closed_filter_keeps_no_condition`, `open_filters_have_a_limit_together` | see below |
| Results of closed files and lists stayed | `the_results_of_a_closed_file_are_dropped`, `the_results_of_a_closed_list_are_dropped` | dropped at once |
| Up to 12 counts in a second while a file grows | `a_count_waits_for_its_turn` | at most 9, and one more that the user stops |
| An old failure of the index was given as the reason | `an_old_failure_is_no_reason` | only one after the filter was opened counts |
| Rules without a test | `a_view_is_closed_before_the_answer`, `the_end_of_the_server_waits_for_an_export`, `a_hint_moves_the_pass`, `a_pipe_is_no_target`, `a_stopped_download_is_not_offered`, `a_search_learns_why_the_index_has_failed`, `the_first_count_follows_the_answer`, `a_closed_view_gives_its_pass_back_at_once`, `a_count_is_told_once_and_only_to_an_open_view`, `counts_are_not_too_frequent` (searches, too) | as the names say |

- **A condition is there once for each text** (`src/files/conditions.rs`), for all tabs and files, as long as a view, a window or an export uses it. What the passes keep of a closed filter has only its place; opening it again compiles it again.
- **The limit is 1 GiB for all tabs**, by a guess from the text alone (`src/files/guess.rs`), because the core does not tell the size. A refused view gets `filter`, the nearest code that the protocol has. The rules are in the next section.
- **An unfinished file of an export that was killed stays.** Its name does not tell which bigjson wrote it, or whether that one still runs, so no other one may delete it.

## After the second review

| Point | Test | Result |
|---|---|---|
| The guess did not know `\pL`, nor what each thread keeps for its searches | `the_guess_is_near_the_real_memory` (`tests/memory.rs`, only on Linux) | measured in a process of its own for each expression, with as many threads as the machine has: never below half |
| A small filter could be refused | `a_small_filter_is_always_allowed`, `heavy_filters_have_a_limit` | below 16 MiB it is always allowed |
| So could the next filter of the same tab | `a_filter_may_replace_another`, `heavy_filters_have_a_limit` | the filter of the tab's newest view on the same list does not count, unless another view needs it |
| A filter above the whole limit was told to wait for others | `one_that_is_too_large_alone_is_refused` | a message of its own |
| It was compiled before it was refused | `a_filter_counts_before_it_is_compiled`, `a_filter_that_is_too_heavy_is_not_compiled` | the room is taken before, from the text |
| A count that was done became `cancelled` when the file changed | `a_count_that_is_done_stays_when_the_file_changes`, `a_count_that_is_done_survives_a_change` | it stays |
| Rules without a test | `open_filters_have_a_limit_together` (the constants), `a_long_text_counts`, `a_failed_pass_has_one_last_count` and `a_first_count_can_be_done_in_a_pass_that_was_given_up` (the first count), `a_count_that_the_user_has_stopped_tells_no_fault`, `a_condition_outlives_its_pass` | as the names say |
| Three tests counted on the order in which threads reach the gate | `numbers_are_exact_when_the_index_is_done`, `a_hint_moves_the_pass`, `a_window_far_away_is_answered_first` | they let two chunks of each thread through |
| The name of a filter lost a "next line" character | `a_name_has_no_blanks_around_it` | what is a blank, the language says |

- **The guess can be far too high, not too low.** Whether an expression fills the caches depends on the texts. It is taken as if it did, except for forms that never do, such as `\w{40}`, `[a-c]{3,20}x` and `[0-9a-f]{8}-[0-9a-f]{4}`.
- **Twice the limit is possible for a moment**, while a large filter replaces another one, and as long as an export still writes the replaced one.

## After the third review

| Point | Test | Result |
|---|---|---|
| The guess lost its place after `date / 2` and `b.in / 2` | `the_expressions_of_a_text_are_found`, `a_text_is_read_as_the_core_reads_it` | it follows the lexer of the core, compared with it on 20,000 texts |
| It was far too low with the flags `x` and `m`, for classes of many characters, and for `{2}{3}` | `the_guess_is_near_the_real_memory` | never below half |
| Many small filters took gigabytes | `small_filters_have_a_limit_together`, `a_small_filter_needs_no_room_beside_large_ones` | 1 GiB for all small ones; the first two of each tab are always allowed |
| The filter that the next one replaces had no test for "newest" and "same list" | `a_filter_may_replace_another`, `a_heavy_filter_in_another_list_needs_its_own_room` | the conditions know the lists of their views themselves now, so the hub does not look for it any more |
| A quick second heavy filter was refused | `a_filter_may_replace_one_that_is_not_compiled_yet`, `a_heavy_filter_replaces_one_that_is_not_there_yet` | the newest one that is still being compiled does not count, too |
| No test for a last count after a growth that was not told | `a_count_that_was_done_before_the_file_grew_has_a_last_one` | there is one |

- **Three times the limit is possible for a moment**: the open filter, the one that is being compiled, and the next one.
- **The lexer of the core cannot be used itself**: it gives its tokens only with the compiled expressions.

## After the fourth review

| Point | Test | Result |
|---|---|---|
| Nothing behind the hundredth expression was counted, so a long text behind it was guessed at a third | `each_expression_and_each_range_counts` | words count wherever they stand |
| A choice in a group that is repeated without end overflowed a number in a debug build | `whatever_is_in_an_expression_it_ends` | it stays at the highest number |

- **The guess can be too low, against what stands above.** It was measured at a tenth to a twentieth for a class or an optional character behind a separator in a repeated group, such as `/\/a(\/[a-z]+){12}x/`, `/-1(-\d){30}x/` and `/aa(b?a){30}c/`, on texts made of such pieces. A hundred of these in one filter took 831 MB where 101 MB were guessed. `the_guess_is_near_the_real_memory` does not see it, because its texts hold no such pieces. Also low: the flag `x` on a part of an expression only (`/#|(?x: a . {200} b )/`, an eighth), and one expression of 100,000 words (two fifths). Not mended here.
- **"For a moment" is a promise of the page, not of the server.** The page closes a replaced view when the new one is answered. An export keeps a replaced filter as long as it writes, and a client that closes nothing keeps all three. Small filters come on top.
- **A `view.open` that is given up gives its room back while its expressions are still being compiled**, on at most two threads.

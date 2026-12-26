# bigjson phase 2y, package d3: task list

**Package:** "Package d3: Queries in the server" of `2026-12-25-bigjson-phase-2y-queries.md`. Branch `claude/p2y-d3-server`.

**Goal:** `export`, `export.preview` and `query.analyze` work for every view, also for one of a stage, whatever happens to the view, the file and the filter meanwhile.

Work is test-first: the tests of a task, see them fail, the code, see them pass, commit. Tests marked "added" are not in the phase plan. A test of something that the code keeps already is tried once with the guarded line taken out.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Nothing in `web/` is touched.

## Files (all in `crates/bigjson/`)

| File | What changes | Task |
|---|---|---|
| `src/export.rs` | `Settings::plan`, `Taken`, the records of an export without a query, `beside_index` | 1 |
| `src/session/export.rs` | The request: refusals, the target, the profile, the place, the answer | 1, 2 |
| `src/session/filter.rs` | A `Filter` keeps the name, the test and the revision of its pass; `Filter::again`; what e2 needs is `pub(crate)` | 1 |
| `src/files/profiles.rs` | `final_profile`; `first_profile` for a preview | 1, 3 |
| `src/server/work.rs` | A slot for each kind of typed text; places for previews, and for plans that wait | 1, 3, 4 |
| `src/session/query.rs` | `export.preview` and `query.analyze` | 3, 4 |
| `src/session/analyze.rs` | Its conversions are shared with `query.analyze` | 4 |
| `src/session/requests.rs` | Two lines in the table of requests, one in the list of those that can be stopped | 3, 4 |
| `src/server/testing.rs` | The clock says when a preview is over; how many threads work for previews | 3 |
| `tests/{export,requests}.rs`, new `tests/queries.rs` | The tests | 1 to 4 |

## Decisions left to the package

- **`query.analyze` runs on the `READERS` of conditions**, with a slot of its own for each tab. So has the query of a preview. A tab then has at most one filter, one query for the editor and one preview at work, and a newer one of a kind waits for the thread of the older one.
- **At most 4 previews run at once**, for all tabs together, and one for each tab. They take no place of an export.

## Further decisions

- **The 2 seconds of a preview begin with its request.** They hold for reading the query, for the wait for a profile, for a place and for the records. The evaluator gets a signal of its own that is set when they are over; the record it was busy with is not in `looked`.
- **`end`.** After 1,000 records the preview looks whether another one follows: `limit` if so, `all` if not, as in the demo. The time that is over then is a `limit` too.
- **What a preview of an empty beginning shows.** `first_outputs` gives the whole empty file when its records end. When they ended for the time or a limit, the text is the head of the file instead: `[` and a line end for JSON.
- **The order of refusals:** read-only, the view, the query, its columns, the value for what is not there, the target. A table without a query is read after its target was looked at, because its profile can take as long as the index.
- **A query is compiled once for an export,** also when that waits for a place. It can take up to 160 MiB, so at most 4 exports have one: the two that run and two that wait. The others wait before they are read, and can be stopped there. One without a query needs no such place.
- **The value for what is not there** has at most 256 KiB, as a query has. It is a protection of the program and `bad_request`: each message that waits is counted for its tab, and without a limit two such exports would keep it from sending `cancel`.
- **The index beside an export with a query.** When it fails, the signal of the export is set and the answer is the reason of the index. `beside_index` does that for the page and for the command line.
- **`query.analyze` of a text that is too long** answers with the error in its place, as the demo and the core do, without a thread. It is not refused as a request: the page would show nothing then.
- **`cancel` stops `export.preview` and not `query.analyze`.** The plan speaks of two lines in that list; spec section 12 and the demo name only the preview.

## Task 1: one way to export

Commit: `feat: export with a query, show its beginning and analyse it`, for all four tasks. The parts that they share in `src/server/work.rs` and `src/files/profiles.rs` are of use only together, and each commit has to pass `clippy`.

The table of the phase plan, in `tests/export.rs`, with these additions:

| Test | Input | Result |
|---|---|---|
| `a_stage_is_exported_as_any_view` (added) | a view in a stage, in a rest with broken lines, both with and without a text in the bar | the bytes and the numbers of the records of the stage |
| `an_index_that_fails_ends_a_query_export` (added) | a document, the index fails at a gate while the export runs | `read_failed`, no file |
| `few_queries_wait_for_an_export` (added) | six exports with a query, two at a gate | four are read; one that waits before that can be stopped |
| `an_export_that_waits_counts_nothing` (added) | a filter whose count was stopped, its export waits for a place, another count runs | no chunk is read for the first one |
| `an_index_on_a_field_answers_for_an_export` (added) | a filter on an indexed field | the outputs; only the last chunk is read |
| `records_that_the_filter_cannot_test_are_counted` (added, after the review) | a record above 64 MiB behind two chunks; no filter, `n > 0`, `$line > 17`, a rest; JSONL and JSON without a query | written as it is where the filter knows it; else `failed` and `firstFailed`, as many as `skipped` of the count of the view |
| `a_file_that_changes_while_a_query_is_exported` (added) | the file grows, gets shorter, with a filter and without | the records from before; `changed`, no file |
| `the_better_profile_is_waited_for` (added, `src/files/profiles.rs`) | a provisional profile, a failure, a file that is closed | the final one; the reason; `not_open` |

## Task 2: refusals

Commit with task 1. `tests/queries.rs`: the table of the phase plan, and `a_long_value_for_nothing_is_refused` (added).

## Task 3: the preview

`tests/queries.rs`: the table of the phase plan, and:

| Test | Input | Result |
|---|---|---|
| `a_preview_tells_why_it_ends` (added) | 1,000 records that give nothing; 1,001; 20 outputs; a long output; no record | `all`, `limit`, `limit`, `limit` with `…`, `all` |
| `a_heavy_record_does_not_hold_a_preview` (added) | a record that works for long, the clock is turned | `time`, with what came before it |
| `a_preview_in_a_stage` (added) | a stage and a rest | the beginning of their exports |
| `few_previews_run_at_once` (added) | six tabs | four at work; all answer when the time is up |
| `an_index_that_fails_ends_a_preview` (added) | a document whose index fails | `read_failed` |
| `a_preview_ends_with_its_view` (added) | `view.close`, the file closed, the tab gone | `not_open`; nothing works any more |

## Task 4: the analysis

`tests/queries.rs`: `a_query_is_analysed`, `an_analysis_of_a_query_leaves_the_filter_bar_alone`, and in `src/session/query.rs` `a_long_analysis_is_cut` and `a_text_that_is_too_long_takes_no_place`, `a_query_and_a_filter_are_typed_apart` and `an_analysis_waits_for_room_in_the_tab` (added).

## After the review

Branch `claude/p2y-d3-followup`. What the points of the review have changed:

- **A preview waits for nothing when its time is up.** Each record that is finished is kept, and the answer is put together from these by the same code. The thread goes on alone until it hears its signal, with its place and the turn of its tab. So a slow drive, or one that hangs, holds up no answer.
- **Records above 64 MiB.** Without a query a preview shows the beginning of such a record, as the export writes all of it: `Maker::make_beginning` in the core. In an array it is read to its end first, because a broken one is left out.
- **What a filter cannot test** is counted in `failed` by every export and by a preview, there as far as it came. These are no records of the view, so `looked` does not have them. An answer because the time was up does not count them.
- **A file that was changed in place** has no export and no preview: `changed`. The open handle is asked when the last record is written, so more lines at its end, and another file at its path, are no reason.

| Test | Input | Result |
|---|---|---|
| `a_read_does_not_hold_a_preview` | a read that hangs at the third record | the two before it, in each form; the next preview of the tab gets no second thread |
| `a_preview_counts_large_records_as_its_export_does` | two records above 64 MiB, one of them broken; with a filter and without, with a query and without | the beginning of the export, and its numbers |
| `an_analysis_and_a_preview_do_not_end_each_other` | both in one tab | two answers |
| `a_file_that_was_rewritten_has_no_preview`, `a_file_that_is_rewritten_meanwhile_is_not_exported` | the same size, other bytes | `changed`, `file.changed`, no file |
| `a_file_that_was_replaced_is_still_exported` | another file at the path | the records of the open one |
| `records_that_have_moved_are_a_change`, `a_record_that_is_gone_or_not_there_yet`, `the_first_reason_is_told` | the parts alone | `changed`; to be waited for; `cancelled` |

After the second review:

- **The open handle is asked whether it still reads the same bytes, and never the path.** A log can grow and then be moved away or deleted before anybody has looked: it is exported as it was opened. `SourceFile::has_grown` in the core is rule 3 of `compare` for the handle.
- **No large record is read again** to find those that a filter could not test: the index tells where they lie. Only the members of an object are walked, for their names. When the time is up all the same, the answer says `time`, also when its text is full or 1,000 records were looked at, because a number can be missing.

| Test | Input | Result |
|---|---|---|
| `a_log_that_grew_and_was_rotated_is_exported`, `a_log_that_is_rotated_during_an_export`, `a_busy_log_is_exported` | lines added, then another file at the path or none; before, during, and 20 times a second | every record that was there |
| `a_ready_preview_reads_no_large_record_again` | a large record before the first match | `failed` 1, no chunk read |
| `only_what_cannot_be_tested_has_failed`, `a_member_that_cannot_be_tested_has_failed` | large records that the filter knows, and others | only the others are counted |
| `long_outputs_are_kept_in_part` | outputs above the limit of the text | the same preview as of the whole ones |

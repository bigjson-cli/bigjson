# bigjson phase 2y, package d1: task list

**Package:** "Package d1: Outputs in the order of the file" of `2026-12-25-bigjson-phase-2y-queries.md`. Branch `claude/p2y-d1-ordered`.

**Goal:** many threads make bytes from the chunks of a container, one writer puts them in order into a file or a stream, and the memory for it does not grow with the file.

Work is test-first: the tests of a task, see them fail, the code, see them pass, commit. Tests marked "added" are not in the phase plan.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Nothing in `web/` is touched.

## Files (all in `crates/bigjson-core/`)

| File | What changes | Task |
|---|---|---|
| `src/pass.rs`, `src/pass/state.rs`, `src/pass/tests.rs` | `Filtered::tested` | 1 |
| `src/pass/chunk.rs`, `src/pass/test_support.rs` | What exports share with a pass is handed out inside the crate. No line of `Job::run` changes | 2 |
| `src/save/ordered.rs` | The types; `export_made`, `export_to`, `AsIs` | 2, 3, 4 |
| `src/save/ordered/desk.rs` (new) | What the threads and the writer share: the chunks in work, the bytes that wait, the first error | 2 |
| `src/save/ordered/work.rs` (new) | One thread: which records of a chunk are taken, and their outputs | 2 |
| `src/save/ordered/preview.rs` (new) | `first_outputs` | 4 |
| `src/save/ordered/tests.rs` (new) | The property test over the real containers with chunks of a few bytes | 2 |
| `src/save/sink.rs` (new), `src/save/records.rs`, `src/save.rs` | One buffered writer for files and streams; the way of a new file to its name, shared by both exports | 3 |
| `tests/usage_ordered.rs`, `tests/ordered_support/mod.rs` (new) | The tests from outside, and their container, makers and frames | 2, 3, 4 |
| `benches/export.rs` | The measurements | 5 |

## Decisions left to the package

- **How the threads end when the writer has failed.** The threads get a signal of their own, not that of the caller. The writer sets it when it fails, when the caller's signal is set, when an output of the caller panics, and at the end; every wait of a thread looks at it. All threads run inside `std::thread::scope`, so none is left when `export_made` returns, also after a panic. The first error counts; when the caller has cancelled, the answer is `Cancelled`.
- **Whether chunks are read through `walk` or in larger pieces.** Through `walk`, or `pick` for at most 64 records of a list, as a pass does for the records that an index leaves open. A chunk of 4 MiB is large enough that taking the next one costs nothing that can be measured, and `walk` indexes the file on its way.
- **The 8 MiB:** kept, by the measurement of task 5. It is a private constant of `src/save/ordered/desk.rs`.

## Further decisions

- **What waits.** The bytes that were made and are not written are counted together. A thread that is at the first unfinished chunk waits only for the writer, when 8 MiB of its own wait. Every other one goes on, also with the next chunk, as long as all together keep less than 8 MiB for each *other* thread. So a thread that is quick does not stand still behind a slow chunk, and the sum is never above 8 MiB and the outputs of one record for each thread. The first unfinished chunk never waits for another one, so nothing can stand still for good.
- **No waiting with a large record in memory.** A walk holds `Walk::alone` while a record above 16 MiB is in memory. A thread that waited then for its turn could hold up the very chunk that it waits for. So it ends its walk, waits until its chunk is the first one, and walks again from that record on. This happens at most once for a chunk.
- **What is read of a log that grows.** Records that begin before the end that the container had at the start. A last line without a line end is a record, as everywhere in bigjson; it is taken as the file has it at the moment when its chunk is read, whole if it was completed by then, and never mixed from two states.
- **A record that a pass has tested and that goes on since** is tested again: what is written matches as it is written.
- **Waiting for a container.** Nobody tells an export that an index has moved, so a thread that waits for a chunk or for its number looks every 2 ms. When the pass in `known` has failed meanwhile, for example because the file was forgotten, the export ends with its error, as `InOrder` does. Without `known`, whoever forgets the file cancels the export.
- **The first failed record** gets its number from the writer, which adds up the records of all chunks in order.
- **A preview** without an output is the `empty` of the frame when there are no more records, and else its head. The outputs of one record come as one run of bytes, so the preview finds their borders by the forms of the Queries reference, 12.3 and 13: `,\n` for JSON, `\r\n` outside of quotes for CSV, `\n` for the others. `…` is inside the limit of the bytes.

## Task 1: what a pass knows

| Test (`src/pass/tests.rs`) | Input | Result |
|---|---|---|
| `a_tested_chunk_tells_its_matches` | chunks with no, some and all matches; not tested yet; after `stop_counting`; after growth, for the last chunk and for the others; a chunk with a record above 64 MiB; a pass that has failed (added) | the records and positions; `None`; as before; `None` for the changed one; `None`; `None` |

Commit: `feat: tell what a pass has found in a chunk`

## Task 2: in order

In `tests/usage_ordered.rs`, over a container of the test that cuts the records of a real one into small chunks, and can hold back its chunks, its numbers and its walks.

| Test | Input | Result |
|---|---|---|
| `the_outputs_come_in_the_order_of_the_file` | 30 chunks; a maker that holds chunk 0 at a gate until chunk 5 is done; 1, 2 and 8 threads | the bytes that one thread gives |
| `every_choice_gives_the_same_bytes` (proptest) | random files and conditions; `Every`; `Matching` without `known`, with a pass that is done, half done, stopped, and with a test that answers whole chunks | as a naive walk; the numbers too |
| `the_lead_of_the_first_output_is_taken_away` | the frame of JSON; the first three chunks without an output; no output at all | `[\n1,\n2\n]\n`; `empty` |
| `a_failed_record_leaves_nothing` | a maker that appends and then says `Failed`, `Broken` | the other outputs only |
| `the_first_failed_record_is_named` | failed ones in chunks 7 and 3 of a file whose index has not begun; one above 64 MiB that the filter cannot test | the number in the file; both counted |
| `a_number_is_waited_for` | `needs_number`, with the index held at a gate | the right numbers in all candidates |
| `a_document_that_is_still_read` | chunks that become known one after the other | all of them; it does not end early |
| `a_log_that_grows` | lines are appended while it runs, to real `Lines` | every line that was whole at the start, no line in part, and it ends |
| `memory_stays_bounded` | 200 chunks, each output 20 times its record, the first chunk held at a gate | at most 8 MiB and one record's outputs for each thread; counted by the maker |
| `large_records_do_not_wait_for_each_other` (added) | many records above 16 MiB in chunks behind a held one | it ends; the memory is bounded; the order is right |
| `it_can_be_stopped` | the signal set in a maker, in `progress`, while the writer waits | `Cancelled`; no file; all threads have ended |
| `a_tested_chunk_is_not_walked` (added) | a pass that is done, with many, a few and no matches in a chunk, and a test that panics | the chunk with many is walked, records of those with a few are picked, the others are not read; nothing is tested |
| `a_panic_is_a_fault` | a maker, a test and a `ReadAt` that panic; `progress` that panics (added) | `Fault`; no file; no thread is left; the panic goes on to the caller, and no thread is left |
| `a_changed_file_ends_it` | the file gets shorter; the pass is told to forget it (added) | `Changed`; no file |
| `progress_goes_up` | 10 chunks | from above 0 to 1, never down, on the thread that called |

In `src/save/ordered/tests.rs`: `small_chunks_give_the_same_bytes` (added, proptest): lines, lists and objects in the real containers with chunks and reads of a few bytes, indexed before, beside, or by the export alone; every choice; a file that grows meanwhile. `a_line_that_goes_on_is_tested_again` (added): the last line matched without its line end, and has gone on when it is read. In `src/save/ordered/desk.rs`: `room_is_shared`, `one_thread_is_never_ahead` (added): who may go on, step by step, without a thread.

Commit: `feat: make outputs on several threads and write them in order`

## Task 3: files and streams

| Test | Input | Result |
|---|---|---|
| `the_last_moment_to_refuse` | `before_finish` that gives an error; that counts its calls; a stream | no file, and that error; once, after all bytes and before the new name; never |
| `a_file_is_written_as_by_export` | the target exists, with and without `overwrite`; a full disk (`a_full_disk_leaves_nothing` in `src/save.rs`, for all three exports) | as the tests of 2f |
| `a_stream_gets_the_same_bytes` | both functions, both formats, a `Vec<u8>` | equal to the file; `progress` goes up to 1 in both |
| `a_large_broken_record_does_not_reach_a_stream` | JSON; a record of 3 MiB whose last byte is wrong | nothing of it is written; the array is sound |
| `a_stream_that_closes` | a stream that says `BrokenPipe` after 10 KiB | `Error::Write` with that reason; all threads have ended; nothing is written after that |
| `a_stream_that_is_slow` | a stream that waits at a gate | the threads wait; memory as above |

Commit: `feat: export to a stream`

## Task 4: the preview

| Test | Input | Result |
|---|---|---|
| `a_preview_is_the_beginning_of_the_export` | all frames | the first bytes of the whole export |
| `a_preview_ends_at_its_limits` | records, outputs (also in the middle of a record), bytes; a cut inside a character; `matches` that gives `None` early | the text, the numbers, `is_all` |
| `a_preview_asks_for_no_more_than_it_needs` | matches that count their answers | no question after a limit |
| `a_preview_leaves_out_what_an_export_leaves_out` (added) | broken, failed and too large records; members with their names | the numbers; the names reach the maker |
| `records_as_they_are_equal_export` (proptest) | `AsIs` through `export_made` against `export`, both formats, records of generated values; `large_records_as_they_are_equal_export` (added): records of 17 and of exactly 64 MiB | equal |

Commit: `feat: make the beginning of an export`

## Task 5: measure

`benches/export.rs` on 400 MiB of lines like those of `events`: `export`; `export_made` with `AsIs`, `Every`; with `Matching` and a known pass; on 1, 3 and all threads. By hand: the same with 1, 2, 4, 8 and 16 MiB in place of the 8 MiB. Then `every_choice_gives_the_same_bytes` once with 20,000 cases.

Commit: `test: measure exports with a maker`

**Result.** 1,323,888 lines, 400 MiB, 4 virtual cores (Intel Xeon, 2.10 GHz), Linux; the file is in the memory of the system. Milliseconds, the median of 5 runs. "To a file" includes bringing it to the disk, which is most of that time. The memory is the highest of the whole program.

| | Threads | To a file | To nowhere | Memory |
|---|---|---|---|---|
| `export`, every record | 1 | 593 | 268 | 9 MB |
| `export`, matches of a pass that is done (1 in 10) | 1 | 229 | 193 | 10 MB |
| `export_made`, `AsIs`, `Every` | 1 | 407 | 177 | 12 MB |
| | 3 | 387 | 91 | 56 MB |
| | 4 | 405 | 76 | 78 MB |
| `export_made`, `AsIs`, `Matching` with that pass | 1 | 155 | 127 | 15 MB |
| | 3 | 76 | 41 | 19 MB |
| | 4 | 69 | 34 | 20 MB |
| `export_made`, `AsIs`, `Matching` without a pass | 1 | 271 | 248 | 14 MB |
| | 3 | 126 | 82 | 16 MB |
| | 4 | 107 | 66 | 19 MB |

What may wait for each thread, with every record, to nowhere:

| | 1 MiB | 2 MiB | 4 MiB | 8 MiB | 16 MiB |
|---|---|---|---|---|---|
| 3 threads | 157 | 114 | 92 | 88, 95 | 80 |
| 4 threads | 165 | 122 | 67, 77 | 79, 69 | 73 |
| Memory with 4 threads | 15 MB | 23 MB | 47 MB | 80 MB | 138 MB |

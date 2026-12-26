# bigjson phase 5, package c1: task list

**Package:** tasks 1 and 2 of "Packages c1 and c2: Long records" of `2026-12-26-bigjson-phase-5-hardening.md`, and c1's half of task 4. Branch `claude/p5-c1-long-records`. Task 3, the profile, belongs to c2.

**Goal:** a long line is read once and not a hundred times, and the memory of a filter and of an export does not grow with the cores when records are long.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan. The plan names the other task lists `…-<letter>-<word>.md`; this one is `…-c1-tasks.md`, as those of sa, sb, a and d1 are.

## Decisions

**Left to the package**

- **How a waiting thread is woken:** a `Condvar` that every place given back notifies, with a time limit of 20 ms, because the signal to stop wakes nobody. So a place that gets free is taken at once, and a cancelled wait ends within the limit. `hold_alone` keeps its polling: the seam says "as it is".
- **Whether a thread that finds no place takes another chunk first:** no, it waits. A file of long records has no other chunks, so nothing is won there. In a mixed file a chunk would have to go back to the open ones, with a rule that keeps the same thread from taking it again at once and one for a search that waits for just this chunk. That is more state in the pass than the rare case is worth, and the pass gets its changes from phase 3 next. A waiting thread holds at most 4 MiB.

**Further ones**

- **A walk over lines takes its place exactly when it goes on behind 4 MiB of a line.** Its reads and its buffer end at 4 MiB until it has one. So a thread without a place never holds more, and the line that a place is taken for is always the last one of its chunk: no thread has a place while it goes on with short lines. An export depends on that (next point).
- **A thread of an export does not wait for its turn with a place in its hands.** It gives the walk up and begins it anew when its chunk is the first, as it does today above 8 MiB for `alone`. That border goes down to 4 MiB. Otherwise four chunks could hold all places and wait for the first chunk, which needs one.
- **With its place a walk gets room for the whole line at once**, up to the most that is read of a line. The phase plan names steps of 16 MiB as the way out when the goal of 250 MB is missed. It was missed in the normal build (280 to 378 MB): the C library keeps buffers of up to 32 MiB when they are freed. One piece of up to 64 MiB counts only where it is written to, is never copied, and goes back at once.
- **One helper takes both places in the fixed order** (`Walk::hold_for`), for the three callers that know the size of a record before they read it. They keep the text of a long record in a buffer of its own that goes before the places, also when an error or a panic ends the work.
- **Point 6:** every question that the passes ask a container behind their lock goes through one guard. When it panics, that pass fails with `internal`, and nothing of its state is lost. This holds on the threads of the pass and on that of a caller (`open`, `grown`, `count`, a search).
- **No new text for a user.**

## Tasks

### 1. A long line is not moved onto itself (`jsonl/walk.rs`, `doc/chunks.rs`)

- [x] `a_long_line_is_not_moved`: a line of 5 MiB in pieces of 64 KiB, with a counter of moved bytes in test builds: 0 while the line is read, at most the rest when the next one begins
- [x] added: `a_record_in_pieces_is_not_moved` (`doc/chunks.rs`): the same for the window of a document. Its records have 256 KiB at most: longer ones are read in one piece
- [x] Commit `perf: do not move a long line onto itself`, the first one of code

### 2. At most four (`container.rs`, `pass.rs`, `pass/chunk.rs`, `jsonl/walk.rs`, `doc/chunks.rs`, `save/ordered.rs`, `save/ordered/work.rs`)

New `tests/long_records.rs`:

- [x] `four_long_records_and_no_fifth`: 8 threads, a gate that is shut, records of 5 MiB: 4 are at the gate, the other threads do the short records of other chunks, and there are never 5
- [x] `one_large_one_among_them`: 3 records of 5 MiB at the gate, 2 of 20 MiB: one comes in, the other after it
- [x] `nobody_waits_for_ever`: 200 random orders of short, long, large and above 64 MiB, 8 threads, lines and documents: each pass ends with the result of one thread
- [x] `a_cancelled_wait_ends`: cancelled while a fifth waits: `Cancelled`, and all places are free again
- [x] `a_panic_gives_its_place_back`: the test panics with a long record; the next pass over the same file ends
- [x] `an_export_has_room_of_its_own`: an export with a query on 8 threads whose reader has stopped, a filter beside it: at most 4 in the export, and the filter ends

Added, where the inner state can be seen:

- [x] `container.rs`: `a_place_is_given_back`, `a_wait_for_a_place_can_be_stopped`, `both_places_are_taken_in_order`, `the_name_of_a_record_counts`
- [x] `jsonl/walk_tests.rs`: `a_place_is_taken_for_the_last_line_alone`: lines of just below, exactly and just above 4 MiB with short ones behind them; `a_walk_without_a_place_holds_no_more_than_a_chunk`
- [x] `doc/chunks.rs`: `a_long_record_of_a_document_has_a_place`, a shorter one has none
- [x] `tests/usage_ordered.rs` is not mine: an export whose first chunk needs a place goes to `tests/long_records.rs`: `a_place_is_not_held_while_waiting_for_a_turn`
- [x] Commit `perf: hold at most four long records in memory`
- [x] Commit `perf: give a long line its room at once`, after the first measurement

### 3. A panic in a container (`pass.rs`, `pass/state.rs`, `pass/tests.rs`)

- [x] `a_panic_in_a_container_ends_one_pass`: a container that panics in `walk`, in `chunk`, in `pick`; added: in `chunks`, `chunk_at`, `extent`: the views get the error of spec 17, the next pass runs on the same threads
- [x] added: `a_panic_in_a_container_ends_one_search`, `a_panic_in_a_container_is_told_to_all_who_hold_the_pass`, `a_panic_in_a_container_leaves_the_others_their_chunks`
- [x] Commit `fix: end one pass when a container panics`

### 4. Measure

Shipped program against normal build, old against new, in turns, three runs each, with the driver of sb:

- [x] A filter over lines of 15.5 MiB and of 15 to 60 MiB, about 1 GB each, with the profile beside it until both have ended: time and peak
- [x] The core alone with 3, 7 and 15 threads: peak
- [x] `benches/pass.rs`: nothing slower by more than 3 in 100
- [x] An export of long records, because its walks can begin anew from 4 MiB on now

## Measured

Linux, 4 virtual cores of an Intel Xeon at 2.8 GHz, 15 GiB, files in memory, three runs or more, old and new in turns. "Old" is `0e6a447`. `a`: 64 lines of 15.5 MiB. `b`: 30 lines of 15 to 60 MiB.

| What | Old | New |
|---|---|---|
| Shipped, `level == "error"` with the profile beside it, `a` | 5.1 to 7.0 s, 124 to 125 MB | 0.57 to 0.65 s, 85 to 90 MB |
| The same, `b` | 35.6 to 37.1 s, 199 to 212 MB | 1.13 to 1.22 s, 174 to 176 MB |
| Normal build, `a` | 0.51 to 0.59 s, 143 to 144 MB | 0.36 to 0.40 s, 123 to 124 MB |
| Normal build, `b` | 1.06 to 1.24 s, 238 to 241 MB | 0.84 to 0.92 s, 185 to 186 MB |
| Core alone, 15 threads, normal build, `a` and `b` | 431 to 445, 468 to 481 MB | 121, 157 to 167 MB |
| Core alone, 15 threads, static, `a` and `b` | 304 to 308, 351 MB | 115 to 117, 161 to 163 MB |

**A goal that is missed:** the shipped program is 20 to 30 in 100 slower than the normal build on `b`, and not at most 15. The rest is the price of `no_thp`: 342,000 page faults against 75,000. With huge pages allowed from outside (`MIMALLOC_ALLOW_THP=1`) the same program takes 0.74 to 0.83 s, less than the normal build.

## End

- [x] The property tests of the pass and of the field indexes once with 100,000 cases
- [x] Take each guard out once and see a test fail
- [x] All checks, with contract and end to end in Chromium; push once; report

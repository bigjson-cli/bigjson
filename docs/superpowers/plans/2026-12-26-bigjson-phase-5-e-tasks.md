# bigjson phase 5, package e: task list

**Package:** "Package e: Documents" of `2026-12-26-bigjson-phase-5-hardening.md`. Branch `claude/p5-e-documents`, from `96319d2`.

**Goal:** a single JSON document is indexed at 0.6 GB/s, with the same answers.

Files: core `src/scan/machine.rs`, `src/doc/{stream,value,marks}.rs`, `benches/document.rs`. No seam, no text for a user, no case and no expectation of a test changes.

## Where the time goes, before anything is changed

Machine: Intel Xeon at 2.1 GHz, 4 cores, cloud session, nothing beside it. Normal build. `perf` is not there, so parts were left out, in a copy that is thrown away: the best of 7 runs over the documents of `benches/document.rs`, each of 64 MiB in memory.

| Document | Index, ms | Copy of the pieces | The machine alone | The rest: bookkeeping of the pass | Tokens |
|---|---|---|---|---|---|
| orders | 150 | 7 | 105 | 38 | 12.2 million |
| wide | 110 | 7 | 78 | 24 | 11.0 million |
| deep | 627 | 7 | 264 | 356 | 36.7 million |
| long texts | 27 | 8 | 39 (one piece, not in the cache) | – | 0.2 million |
| numbers | 208 | 7 | 185 | 16 | 20.8 million |

Of the 105 ms of the machine on `orders`, looking for the ends of the texts (`plain_run`) alone takes 41 and reading the numbers 16. So about 50 ms are steps: 12 million times into the machine and out again.

A file of 1 GB from `cargo xtask gen --dataset orders`, in memory, 5 runs: 0.401, 0.402, 0.402, 0.403, 0.400 GB/s.

What follows: the steps inside of a record cost more than half, in the machine and in the pass. Idea 1 of the plan promises most.

## Decisions

- **When to stop:** when the index of `orders` is above 0.6 GB/s in the benchmark and with the file of 1 GB, or when the next change needs more than about 300 new lines in all, or gives up a check. A further change is taken only when it gives 5 in 100 or more on `orders`.
- **The loop inside of the machine only takes what is right.** `Machine::skip_container` is asked after the start of a list or an object. When the whole of it lies in the piece and is correct, the machine stands behind it. In every other case (the piece ends, a fault, a byte that is not UTF-8, more than 64 levels) nothing has changed, and the steps come one by one as before. So faults, their offsets, `bad_text` and the borders of pieces stay the business of the code that is there. `skip_plain_value` has the same contract.
- **Where it is asked:** in `Stream::step`, which only the pass of the index calls, for containers inside of the root. It looks only from directly behind the bracket and at most 64 KiB far, so what is left out is far below `NESTED_INDEX_ABOVE_BYTES` and can never have an index of its own. (At first it also looked behind blanks that had crossed the border of a piece, where the rest is short in a container of any size: the review found a list above 64 MiB that was indexed as empty.) `Stream::next` stays as it is: others need the steps.
- **What a refusal costs is bounded.** After one the stream asks again only when the parser has gone on by as many bytes as were read in vain, and one look goes at most 64 KiB far. So at most as much is read in vain as is read.
- **Idea 4 (names)** falls away: names inside of a record are not told any more.
- **No change of `marks.rs`:** the pass gets fewer tokens, so its bookkeeping needs none.

## Task 1: measure

- [x] the shares above
- [x] `benches/document.rs`: `orders`, wide, deep, long texts, numbers; index and walk, one thread
- [x] Commit `test: measure how documents are indexed`

## Task 2: one change at a time

- [x] `skip_container` in the machine, and `Stream::step` asks it: one change, because the first has no user without the second. Tests in `machine.rs`:
  - `a_container_is_left_out_only_when_it_is_whole_and_correct`: property; correct texts and ones with one place changed, lenient and strict, pieces of 16 to 60 bytes and one piece; for each container the answer is the end that the tokens of the same piece give, with the parser in the same place, or none and an unchanged parser
  - `what_a_container_may_hold`: each kind of value and of fault inside of a list and an object, and each of them cut at every byte
  - `more_than_64_levels_are_not_left_out`: 64 levels are, 65 are not
- [x] Tests in `stream.rs`:
  - `a_record_may_cross_the_border_of_a_piece_at_every_byte`
  - `a_fault_behind_the_border_of_a_piece_is_found_where_it_is`: five wrong bytes in each place of a record that crosses the border
  - `a_long_container_is_told_and_what_is_in_it_left_out`: the bound of 64 KiB
  - `at_most_as_much_is_read_in_vain_as_is_read`: nothing but brackets, and a byte that is not UTF-8 in every record; what was read in vain is counted
- [x] From the review, both seen to fail before the mend: `nothing_is_left_out_behind_blanks_that_cross_the_border_of_a_piece` in `stream.rs`, and `a_large_container_with_blanks_behind_its_bracket_has_its_records` in `value.rs`
- [x] Test in `value.rs`, `the_index_of_a_document_of_several_pieces_is_that_of_its_text`: compared with `scan::children`, also with a fault behind the border
- [x] `benches/cond.rs` before and after

Ideas 2 and 3 of the plan were not needed, and idea 4 fell away: **stopped after one change**, with the goal passed.

Normal build, the machine above, nothing beside it, old and new in turns. The host is shared: the same program differs by up to 40 in 100 from run to run.

The file of 1 GB (`orders`, in memory), GB/s, 5 runs each:

| | |
|---|---|
| before | 0.370, 0.264, 0.308, 0.245, 0.403 |
| after | 0.990, 0.956, 0.910, 0.805, 0.932 |

`cargo bench -p bigjson-core --bench document`, MB/s, 3 runs each:

| Document | Index before | Index after | Walk before | Walk after |
|---|---|---|---|---|
| orders | 329, 432, 437 | 1012, 1034, 1023 | 472, 675, 649 | 653, 648, 649 |
| wide | 426, 473, 454 | 1204, 1243, 1188 | 898, 827, 833 | 817, 964, 836 |
| deep | 99, 104, 86 | 619, 589, 580 | 188, 206, 186 | 190, 178, 194 |
| long texts | 2372, 2602, 2687 | 2415, 2653, 2116 | 2679, 2904, 2613 | 2968, 2602, 2607 |
| numbers | 235, 253, 238 | 535, 473, 467 | 269, 291, 289 | 276, 314, 291 |

The walk is that of a filter, in `doc/chunks.rs`, which belongs to c1. It did not change.

The records of `benches/cond.rs`: criterion's own numbers differ by up to 20 in 100 between two runs of one program here, so they cannot show 2 in 100. The same cases were timed in a loop of 150 ms each, 24 times in turns, and the fastest pass over the 2,000 records was taken. "Control" is the old program against itself.

| Case | Before, µs | After, µs | Faster by | Control |
|---|---|---|---|---|
| small/a | 376.6 | 369.1 | +2.0 % | -0.3 % |
| wide/1 field | 1630 | 1585 | +2.9 % | +1.4 % |
| wide/2 fields | 1914 | 1865 | +2.6 % | +0.4 % |
| wide/5 fields | 2368 | 2325 | +1.9 % | +0.2 % |
| wide/10 fields | 2952 | 3024 | -2.4 % (a run of 16 turns before: +0.6 %) | -8.6 % |
| nested/3 levels | 2063 | 2042 | +1.0 % | -0.9 % |
| nested/10 fields | 3671 | 3615 | +1.5 % | -0.3 % |
| items/any fan | 2481 | 2523 | -1.7 % (before: +3.3 %) | -0.1 % |
| items/any 2 fields | 2408 | 2311 | +4.2 % | -0.0 % |
| items/fan | 3245 | 3166 | +2.5 % | -1.1 % |
| wide/search | 95.6 | 96.1 | -0.5 % (before: -3.4 %) | -3.6 % |
| wide/regex | 1729 | 1715 | +0.8 % | -1.5 % |
| wide/regex search | 435 | 429 | +1.6 % | +0.1 % |
| wide/text in all | 1720 | 1704 | +0.9 % | -0.2 % |
| wide/text in none | 82.3 | 78.3 | +5.0 % | +2.6 % |
| wide/8 texts in none | 314 | 301 | +4.4 % | -0.5 % |

## Task 3: proof

- [x] the property tests of `scan` and `doc` with 1,000,000 cases each, on the `perf:` commit, in a release build: 17 tests, no failure. The five slow ones (`walks_equal_records`, `every_error_ends_after_the_records_before_it`, `a_document_equals_its_parsed_value`, `saved_equals_new`, `an_outline_joined_is_the_text`) ran as 20 parts of 50,000 cases, each part with a seed of its own
- [x] `cargo xtask fuzz --only scan` and `--only document`, 60 minutes each, on `bded597a7565`, one after the other, nothing beside them:

| Target | Minutes | Runs | Runs a second | Coverage at the start | Coverage at the end | Slowest input | Peak memory | Result |
|---|---|---|---|---|---|---|---|---|
| scan | 60.0 | 160057721 | 44448 | 1001 | 1616 | under 1 s | 33 MB | no find |
| document | 60.0 | 49543289 | 13758 | 1269 | 1957 | under 1 s | 34 MB | no find |

  **The hour on `scan` says nothing about what is left out:** that target never uses `Stream`, and only `Stream::step` asks `skip_container`. Only `document` reaches it. An input of the fuzzer has at most 4,096 bytes and never reaches the border of a piece: the tests in `doc/stream.rs` and `doc/value.rs` do.
- [x] after the mend of the review `cargo xtask fuzz --only document` again, 60 minutes on `fdc9a5c0beb8`, nothing beside it: 65,854,311 runs, no find, slowest input under 1 s, 46 MB. `scan/machine.rs` had not changed, so `scan` was not run again
- [x] each guard taken out once, 17 in all: a test fails for each
- [x] `git diff` shows no change in a case, a fixture or an expectation: what the branch takes away is the stub of the bench and five lines of code and comments outside of the tests
- [x] all checks, merge of `origin/main`, checks again
- [x] push, report

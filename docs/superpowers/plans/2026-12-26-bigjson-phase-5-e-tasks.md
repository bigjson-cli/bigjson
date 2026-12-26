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
- **Where it is asked:** in `Stream::step`, which only the pass of the index calls, for containers inside of the root. A piece has at most 1 MiB, far below `NESTED_INDEX_ABOVE_BYTES`, so what is left out can never have an index of its own. `Stream::next` stays as it is: others need the steps.
- **What a refusal costs is bounded.** After one the stream asks again only when the parser has gone on by as many bytes as were read in vain, and one look goes at most 64 KiB far. So at most as much is read in vain as is read.
- **Idea 4 (names)** falls away: names inside of a record are not told any more.

## Task 1: measure

- [x] the shares above
- [ ] `benches/document.rs`: `orders`, wide, deep, long texts, numbers; index and walk, one thread
- [ ] Commit `test: measure how documents are indexed`

## Task 2: one change at a time

Each a commit `perf: …`; the numbers of each stand below.

- [ ] `skip_container` in the machine. Tests in `machine.rs`:
  - `a_container_is_left_out_only_when_it_is_whole_and_correct`: property; random parts, lenient and strict, pieces of 16 to 40 bytes and one piece; with and without it the same steps but for those inside, the same `bad_text`
  - `what_a_container_may_hold`: each kind of value and of fault inside of a list and an object; what must be left out is left out
  - `more_than_64_levels_are_not_left_out`: 64 levels are, 65 are not
- [ ] the stream asks it. Tests in `stream.rs`:
  - `a_step_leaves_out_what_next_tells`: property; a document longer than a piece whose records cross its border at every place
  - `reading_in_vain_is_bounded`: nothing but brackets; what was read in vain is counted
- [ ] in `value.rs`: the index of a document above the first pieces is that of `scan::children`, also with a fault behind the border
- [ ] ideas 2 and 3 of the plan, if the target is not met
- [ ] `benches/cond.rs` before and after, in turns: not slower by more than 2 in 100

## Task 3: proof

- [ ] the property tests of `scan` and `doc` with 1,000,000 cases
- [ ] `cargo xtask fuzz --only scan` and `--only document`, 60 minutes each, on the last commit, nothing beside them
- [ ] each guard taken out once: a test fails
- [ ] `git diff` shows no change in a case, a fixture or an expectation
- [ ] all checks, merge of `origin/main`, checks again, push once, report

# bigjson phase 5, package b: task list

**Package:** "Package b: Measuring" of `2026-12-26-bigjson-phase-5-hardening.md`. Branch `claude/p5-b-measure`. The plan names the other task lists `…-<letter>-<word>.md`; this one is `…-b-tasks.md`, as those of the others are.

**Goal:** two commands say where the program stands and whether it can be relied on with 10 GB.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan.

Files: `xtask/src/measure.rs`, `xtask/src/large.rs`, `xtask/src/generate.rs`, `xtask/src/generate/`, new `xtask/tests/measure.rs`, new `docs/measurements/{targets,large-file}.md`. One further: new `xtask/src/measure/page.rs`, what both commands do with the program. In `xtask/src/{drive,table}.rs` only the `allow` lines go.

## Decisions

**Left to the package**

- **The seeds.** The files have seed 0, the recipe of the preview, so the numbers of the phase plan (14,823, 88,829, 355,554) can be compared. The places of the jumps come from a generator with a fixed seed in `measure/page.rs`; each row has a seed of its own, so the order of the rows changes nothing.
- **The order of the rows:** that of the table in the phase plan, with the rows that spec 18 does not name behind them (long records, an export, the normal build).
- **How the generator's numbers are passed on:** `generate::write` returns the `Tally`, whose fields can be read. Nothing reads what `gen` prints.

**Further ones**

- **A state is seen, not taken for granted.** "While the index runs" and "while a count runs" hold for a window only if its answer came before the last message of the index or the count; the others are not counted, and a new program or a new count goes on until there are 200. "Cold" and "in memory" hold only if the bytes that the program read from the disk (`read_bytes` of its `/proc/<pid>/io`) say so. A count is taken only when it tested every record and no index had a part in it. A row whose state cannot be reached is left out, and the output says why.
- **The time of an answer** is `came(&answer)` less the moment of sending, both from the start of the program.
- **No filter is answered from memory:** each run has another constant.
- **Memory:** after `forget_peak` the peak must be near `VmRSS`; otherwise the row is left out.
- **A row that fails** does not end `measure`: the others go on, the row is named, and the exit code is 1, because the command could not do all of its work. One that cannot be taken here at all (a file that is too small, a system that does not tell) is left out and named, with code 0. A target that is missed changes nothing about the code.
- **Every group begins with room in memory:** the files of the others are taken out of it first. In the first run of 10 GB the row of `ts` was refused, because 2.3 GB of its file had left the memory.
- **`--runs`** is the number of runs of the long rows, 3 without it. Starts are always 10, windows 200.
- **`--only`** takes a part of the name of a group of rows, such as `filter`.
- **The shipped program** is looked for below `CARGO_TARGET_DIR`, or `target` of the current folder.
- **`large` works in a folder `bigjson-large`** below `--folder`, and deletes nothing else.
- **A step of `large` that fails** does not end the job: the next one begins with a new program. So one run names everything that is wrong.
- **The hidden option** is `--spoil count` or `--spoil memory`: the generator's number of records is one too many, or the limit of memory is 1 MB.
- **Texts:** what `xtask` prints is outside of the catalogue.

## Task 1: `generate.rs`

- [x] `gen_writes_what_it_wrote` (`xtask/tests/measure.rs`): the bytes and the counts of each data set, as `gen` wrote them before the change
- [x] `generate::write(dataset, amount, seed, path)`, `Tally` that can be read, `events::record` for the long records and the last record
- [x] with the first use, in task 2

## Task 2: `measure`

- [x] `the_normal_build_is_not_taken_in_silence`: an empty `target`, both commands: code 1 and how it is built
- [x] added, unit tests: the places are the same each time; a window is counted only when its state held; a size of a file that is reused; the rows of `--only`
- [x] added: `measure_writes_its_rows`: one group on a small file: code 0 and its rows in the file of `--write`
- [x] added: `a_row_that_cannot_be_taken_is_named`: code 1
- [x] Commit `feat: measure the targets of the spec`

## Task 3: `large`

- [x] `the_large_job_passes_on_a_small_file`, `a_wrong_count_fails_the_job`, `a_passed_limit_of_memory_fails_the_job`
- [x] added: the folder of the job is gone afterwards, and what lay beside it is not
- [x] Commit `feat: work through a file of 10 GB`

## Task 4: run both

- [x] the shipped program, 10 GB, nothing beside it; `targets.md`, `large-file.md`
- [x] the points of c1: ten filters in a row over lines of 4 to 8 MiB; an export with outputs of 2.5 MiB, both builds; the peak over long lines
- [x] Commit `docs: write down where the targets stand`

## End

- [x] Take each guard out once and see a test fail
- [x] All checks, contract and end to end in Chromium; push once; report

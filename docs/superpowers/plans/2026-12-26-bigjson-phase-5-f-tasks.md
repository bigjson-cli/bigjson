# bigjson phase 5, package f: task list

**Package:** "Package f: Fuzzing" of `2026-12-26-bigjson-phase-5-hardening.md`. Branch `claude/p5-f-fuzz`, from `399b4e9`.

**Goal:** five fuzz targets, each run for an hour, and a command that does it again.

Work is test-first. The program is not changed: what the fuzzer finds is reported, not mended.

## Decisions

- **A dictionary for each language:** `fuzz/dictionaries/{json,conditions,queries}.dict`. `scan` and `document` take the first, `query_run` the last.
- **`query_run` splits its input at the first byte 0:** the query before it, the record behind it. A list of records would keep the fuzzer away from records.
- **`--minutes` is 60 when it is left out:** the value of acceptance point 3, as `--size` of the other commands is that of theirs.
- **The command writes the seeds itself** (`node fuzz/seeds.mjs`), into the corpus that is there. The test of the seeds runs the same script into a folder of its own.
- **A find ends the run of its target**, not of the others. The command then ends with code 1.
- **A row is kept by `--write`** only when the commit and the machine of the old table are those of the new one, and the commit is known and clean.

## Task 1: the crate (`fuzz/`)

- [x] `every_seed_holds`, `every_find_holds`, `the_oracles_can_fail` against functions that do nothing: see them fail
- [x] the oracles of `scan`, `document`, `conditions`, `queries`, `query_run`; the fuzz targets; `seeds.mjs`; dictionaries; the first find input of `query_run` (24 doublings)
- [x] `cargo fmt` and `clippy` in `fuzz/` and in the workspace
- [x] Commit `test: fuzz the scanner, documents and both languages`

## Task 2: the command (`xtask/src/fuzz.rs`)

- [x] tests: what libFuzzer prints is read; a find, a time limit and a hang are told apart, with a script in place of the fuzzer; rows are kept or not; missing tools are named
- [x] the command
- [x] Commit `feat: run the fuzz targets and write down the result`

## Task 3: see it find

- [x] break the program by hand in one place for each target, run it, note the time, put it back

## Task 4: the hour

- [x] `cargo xtask fuzz --minutes 60 --write docs/measurements/fuzzing.md`, apart from the session, nothing beside it
- [x] Commit `docs: record an hour of fuzzing`

## At the end

- [x] Take out each guard once and see a test fail
- [x] All checks of "Global Constraints", the web ones too
- [x] Push once, report

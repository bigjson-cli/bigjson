# bigjson phase 5, package l: task list

**Package:** "Package l: Workflows" of `2026-12-26-bigjson-phase-5-hardening.md`. Branch `claude/p5-l-workflows`, from `0fdd043`.

**Goal:** when the owner turns GitHub on, the three systems and the long jobs run without another line of work. Nothing is started, nothing is enabled.

The files are YAML, so there is no test to write first. Each change is checked by a YAML parser, and each `run:` that Linux can run is run by hand in a new clone.

## Decisions

- **`large` is a switch** (boolean, on). It runs the job on Linux and the job on macOS and Windows.
- **`fuzz_minutes`** is a number, 60 by default, at most 300 (a job of GitHub ends after 6 hours). 0 leaves the fuzzer out. The job reads it through `env:`.
- **`BIGJSON_REQUIRE_NODE`** is set where the tests of the workspace run: `ci.yml` and `release.yml`.
- **`BIGJSON_REQUIRE_PROGRAM`** is set only where the program that the tests start is built anyway: the new step of `ci.yml` (which then also runs `tests/drive.rs` and `tests/measure.rs` of `xtask`) and the Test step of `release.yml`. It is not set on Windows: `xtask/tests/measure.rs` looks there for `bigjson` without `.exe`.
- **`e2e.yml` stays as it is:** no spec file is listed in it.

## Task 1: `release.yml`

- [x] `musl-tools` in both Linux jobs, before "Test"; the two variables; the comment on the price
- [x] Commit `chore: install musl-gcc for the static program`

## Task 2: `ci.yml` and `hardening.yml`

- [x] `fmt`, `clippy` and `test` in `fuzz/`; the shipped program with `tests/allocator.rs`
- [x] `hardening.yml`, only `workflow_dispatch`, with the jobs `page`, `large`, `large-elsewhere`, `fuzz`
- [x] Commit `chore: describe the large-file and fuzz jobs`

## Task 3: checks

- [x] the files are valid YAML
- [x] each Linux step by hand, in a new clone, with the environment of the file
- [ ] all checks, one push, report

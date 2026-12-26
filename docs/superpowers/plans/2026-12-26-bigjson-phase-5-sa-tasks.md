# bigjson phase 5, package sa: task list

**Package:** tasks 1 and 2 of "Packages sa and sb: Seams" of `2026-12-26-bigjson-phase-5-hardening.md`. Branch `claude/p5-sa-limits`. Tasks 3 to 5 belong to sb.

**Goal:** the limits, the commands and the tables that the other packages build on are there and tested.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan.

Before each commit that touches Rust: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast`.

## Decisions

- **The machine is read from `/proc/cpuinfo`, `/proc/meminfo` and `/proc/sys/kernel/osrelease`**, not from `lscpu`: files need no other program and no language of the user. Of the version of the system only the leading numbers are taken, because what stands behind them can be a name that somebody gave. Where a file is not there, the table says `unknown`.
- **The cores** are those that the program may use (`available_parallelism`).
- **Shipped or normal** is read from the program itself and not from its path: a static Linux program names no loader (`PT_INTERP`). So a copy in another folder is still named right, and the path is written nowhere.
- **The commit** has 12 characters. The mark `+` leaves `docs/measurements/` out: a result that was just written changes nothing that is measured, and `fuzz --only … --write` puts several runs on one commit together. New files that git does not ignore count as changes. If git does not answer, the table says `unknown`.
- **The day** is that of UTC.
- **Best** is the lowest number for times and sizes, and the highest for what ends in `/s`. For every other unit it is the highest when the goal begins with `at least`.
- **The middle of an even number of runs** is the worse one of the two in the middle: always a run that was made, and never too good.
- **`head(title, None)`** has no line about the build: the fuzzer has no program.
- **The options of the three new commands** come with their bodies, from b and f. A field that nobody reads would need an `allow`.
- **No test holds "Not built yet"**: it would have to go with the first body. The test in `main.rs` holds that the commands are registered.

## Task 1: tables (`xtask/src/table.rs`)

- [x] `a_table_names_no_user`: a program in a folder with the name of a user; neither that name nor the path is in the table, and the head has only its own lines
- [x] `a_row_shows_best_middle_and_worst`: times, speeds, an even number of runs, no run
- [x] `a_changed_tree_is_marked`: through the inner function that is given the answers of git
- [x] added: `a_written_result_is_no_change`: a repository in a temporary folder
- [x] added: `the_build_is_read_from_the_program`; `a_bar_does_not_end_a_cell`; `a_day_is_written_as_a_date`; `numbers_have_three_places`; `the_machine_is_read_from_its_files`; `a_head_without_a_program_names_no_build`
- [x] Commit `feat: write measurements as tables`

## Task 2: limits, stubs, folders

The owner has answered question 2a: the range is 4191 to 4290.

- [x] `tests/limits.rs`: relations of the four new constants, then the constants
- [x] `measure`, `large`, `fuzz` are registered (`the_commands_are_registered` in `main.rs`, added); each says that it is not built yet and ends with code 1
- [x] `benches/profile.rs` and `benches/document.rs` with an empty `main`, and their entries
- [x] `.gitignore`: the three folders of the fuzzer
- [x] Commit `chore: add the limits and commands of phase 5`

- [x] `every_browser_opens_each_port` (added): no port of the range is one that the Fetch standard refuses
- [x] the two constants; `the default link opens` runs in every browser; the tests of `tests/start.rs` use the constants already
- [x] Commit `fix: begin with a port that every browser opens`

## At the end

- [x] Break each guard once and see a test fail
- [x] All checks of "Global Constraints", the web and end-to-end ones too
- [x] Push once, report

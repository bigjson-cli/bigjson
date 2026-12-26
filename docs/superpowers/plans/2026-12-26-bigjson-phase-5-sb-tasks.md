# bigjson phase 5, package sb: task list

**Package:** tasks 3 to 5 of "Packages sa and sb: Seams" of `2026-12-26-bigjson-phase-5-hardening.md`. Branch `claude/p5-sb-tools`. Tasks 1 and 2 were those of sa and are merged.

**Goal:** the tools that the others measure and look with are there and tested: the driver of the program, axe in the browser, and the page that says how measurements are made.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan.

Before each commit that touches Rust: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast`. Before each that touches `web/`: `npm run check`, `npm run typecheck`, `npm test`, `npm run build`.

## Decisions

- **The driver reads on a thread of its own.** It notes when a message was complete before it reads what is in it, so `came` is right also while the caller does something else. With polling, a message that came during other work would get the time at which somebody looked.
- **Every message is kept** until the driver is dropped: `after` finds one that has come before. That is memory of the measuring command, not of the program.
- **The clock begins just before the program is started.**
- **`came` with two equal messages** means the one that `ask` or `after` gave last. A message that never came is a fault of the caller, and panics: any number would be believed.
- **`ask` has a limit**, 2 minutes: longer than the 60 seconds that the large-file job allows a profile. Whoever wants to wait longer uses `send` and `after`.
- **A refusal is the sentence of the server alone**, without the name of the request.
- **When the program ends**, a wait ends at once, says how it ended, and gives the last lines that it wrote about problems.
- **`stop` sends the interrupt of `Ctrl+C`** through `sh`, because the ban on `unsafe` leaves no other way without a new crate. On Windows there is no such way: it is ended at once there.
- **`drop_from_memory`** never makes a file: `dd` would, for a path that is not there.
- **Two kinds of tests:** those of the plan start the real program; the added ones start a small script that prints the link of a server in the test. So a ping, a refused link or a program without a link are tested, also where no program is built. The script needs `sh`: these tests are for Unix.
- **The test file allows `clippy::duplicated_attributes`** beside `dead_code`: as long as `drive.rs` has its own `allow`, clippy refuses the one of the plan. When b takes that out, nothing else has to change.
- **axe tells violations only.** What it cannot decide (`incomplete`) is no finding: contrast is held by `test/contrast.test.ts`.
- **`table.rs`** was decided by sa: it reads `/proc`.

## Task 3: the driver (`xtask/src/drive.rs`, `xtask/tests/drive.rs`, the line `mod drive;` in `xtask/src/main.rs`)

With the real program; skipped with a line when it is not built, unless `BIGJSON_REQUIRE_PROGRAM` is set:

- [x] `a_file_is_opened_and_read`: a file of 1,000 lines; `hello`, `file.open`, `view.open`, `view.window` give 200 records
- [x] `events_come_after_hello`: `index.progress` with `done`, found with `after`, also when it has come before
- [x] `a_refusal_is_told_with_its_words`: `file.open` of a path that is not there
- [x] `a_wait_ends`: an event that never comes, 100 ms; the error names it
- [x] `a_program_that_ends_ends_the_wait`: killed from outside during `after`
- [x] `the_peak_can_be_forgotten` (Linux): a filter over a long record, then `forget_peak`: the peak falls below the first one
- [x] `nothing_stays_behind`: dropped without `stop`, the process is gone
- [x] added: `arguments_are_passed_on`; `a_program_that_is_asked_to_ends`: `stop` gives the code 0; `kill` leaves nothing

With a script and a server in the test:

- [x] added, the connection: `a_ping_is_answered`, `a_long_message_is_read` (each of the three ways to write a length, both directions), `only_the_answer_answers`, `a_message_that_is_sent_is_not_waited_for`, `a_closed_connection_ends_the_wait`, `a_message_that_cannot_be_read_ends_the_wait`, `a_server_that_goes_on_does_not_hold_up_the_end`
- [x] added, the time: `the_time_is_that_of_the_message`, `equal_messages_have_their_own_times`
- [x] added, a start that fails: `a_program_without_a_link_is_no_start`, `a_refused_link_is_no_start`, `a_refused_connection_is_no_start`, `a_program_that_is_not_there_is_no_start`
- [x] added: `fields_have_to_be_an_object`, `a_refusal_without_words_is_told`
- [x] added: `a_file_leaves_the_memory` (Linux): the next read comes from the disk; the file keeps its bytes and its time; a path without a file stays without one
- [x] added, in `drive.rs` itself, for limits that are too long to wait for from outside: `a_link_is_not_waited_for_without_end`, `a_silent_server_is_not_waited_for_without_end`, `a_program_that_does_not_end_is_killed`, `the_last_words_are_waited_for`, `memory_is_read_from_the_status`
- [x] Commit `feat: drive the program from a developer command`

## Task 4: axe (`web/package.json`, `web/package-lock.json`, `web/e2e/axe.ts`, `web/test/shipped.test.ts`)

- [x] `npm install axe-core@4.14.1 --save-dev --save-exact` changes nothing else in the lock file
- [x] `test/shipped.test.ts`: the name is not in the build
- [x] thrown away before the commit: a button without a name is found on the real page, and gone when it has one; the security policy tells no breach
- [x] Commit `test: look for accessibility faults with axe-core`

## Task 5: `docs/measurements/README.md`

- [x] What is measured with which command; how the shipped program is built; the rules; the recipe for 100 GB, its script tried as far as this machine can
- [x] Commit `docs: say how measurements are made`

## At the end

- [x] Break each guard once and see a test fail
- [x] All checks of "Global Constraints", contract and end-to-end tests in Chromium
- [x] Push once, report

## After the review of pull request 131

- [x] The time of a message is noted by a thread that does nothing but read; another one parses. `a_message_is_not_late_behind_another`, `the_clock_begins_before_the_program`
- [x] `start` refuses an empty `data` (`a_folder_without_a_name_is_no_start`) and, on Linux, a wrapper (`a_wrapper_is_no_start`, `the_program_itself_is_started`). The tests with a script use `start_script`, which is there in tests only
- [x] The seam changes: `forget_peak` returns `bool` (`a_peak_that_is_not_forgotten_is_told`)
- [x] `drop_from_memory` answers whether the file really comes from the disk, by what the system counts for the thread: `fincore` is not on every machine. `a_file_that_stays_in_memory_is_told`
- [x] `a_connection_may_be_silent_for_any_time`: no time limit is left on the connection
- [x] `docs/measurements/README.md`: what is not built yet, a folder of its own and the right process for 100 GB, runs that are not answered from memory

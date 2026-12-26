# bigjson phase 5, package i1: task list

**Package:** the points 7 to 10 and 54 of "Packages i1 and i2: Points of the server" in `2026-12-26-bigjson-phase-5-hardening.md`. Branch `claude/p5-i1-server`. Point 11 and `tests/export_command.rs` are those of i2.

**Goal:** each of the five points is closed, with a test that fails without its mend. One commit for each point.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Where the code is right already and only the test was missing (points 8 and 54), the rule is broken by hand once, the test is seen to fail, and the code is put back. Tests marked "added" are not in the phase plan.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast`.

## Do the points still stand?

Looked at on `48b1104`: all five do. `keep_view` checks no length; nothing holds a full history or the end of a session; the store keeps an entry of any length; all texts share two threads; the guards of point 54 have no test.

## Decisions

- **The analysis gets a place that is kept free**, and not a separate set of threads. There are three threads for texts in place of two, and what compiles for a view, an export or a preview takes at most two of them. So one is always left for what is being typed, and an analysis may still take the others when they are free: nobody waits longer than before. The most that can be compiled at once does not change; an analysis can come beside it.
- **Places are counted in one semaphore, as before.** A compiling job first takes one of the two places for its kind, and then one of all. Whoever holds all places in a test still holds up everybody.
- **A long query of a place is `bad_request`**, as the plan says: the page never sends one, since no export takes it. The words are those of every other query that is too long. The whole message is refused and nothing of it is kept.
- **An entry above the limit of its history is left out when the settings are read**, so that it is neither sent, nor counted, nor taken into a new session. The next change of that history writes the file without it; a change of another setting leaves it there, as it leaves everything that this version does not understand. The log has one line for each run, although the file is read before every change.
- **The end of the program is held at the gate of the disk** (`disk_gate`), and the clock of the session stands still: so the only writing of the use is the one at the end.
- **Point 54, "time against limit".** Spec, section 12: "A preview answers after 2 seconds with what is there, and `end` is `time` then." So a preview whose time is up says `time`, also when its last output is there. The moment between the last output and the answer has no gate, so that guard cannot be reached through a request: it goes to p, as the plan says for such cases. The test holds a preview at a gate just before each of its two limits and shows both ends.

## Task 1: point 7 (`src/session/saved.rs`, `src/session/saved/tests.rs`)

- [x] `a_place_with_a_long_query_is_refused`: a query of 256 KiB; one byte more. Taken; `bad_request`, and the state is as before
- [x] Commit `fix: refuse a session place whose query is too long`

## Task 2: point 8 (`tests/prefs.rs`)

- [x] `a_full_history_refuses_and_says_so`: a session whose starred filters take 4 MiB, and whose starred queries take 2 MiB. A further use is refused with its code and its words; both lists stay, also after a new start
- [x] `a_history_is_written_before_the_end`: a used filter and a used query, then the end at once, with the writer at a gate. The gate is reached, and both are there after a start
- [x] Commit `test: hold the history of a session when it is full and at the end`

## Task 3: point 9 (`src/prefs.rs`)

- [x] `a_giant_entry_does_not_stop_the_settings`: 45 MiB, starred, by hand in the file, in each of the two histories. The other entries and settings are read, a filter can be used, the log has one line, and the file loses the entry with the next change
- [x] Commit `fix: leave out a filter of the settings that is too long`

## Task 4: point 10 (`src/server/work.rs`, `tests/queries.rs`)

- [x] added, in `work.rs`: `an_analysis_has_a_place_when_others_compile`: as many compiling jobs as may run are held at gates and more wait, of views, exports and previews; an analysis of each kind ends, and none of those that wait has taken its place
- [x] `the_analysis_of_another_tab_does_not_wait` (`tests/queries.rs`): exports with the largest queries take both threads for compiling, and others wait. The analysis of a second tab ends before the exports have. No request leads to a gate in these threads, so here the queries themselves hold them, and what is looked at is the order of the ends
- [x] Commit `fix: keep a thread free for the analysis of a text`

## Task 5: point 54 (`crates/bigjson-core/tests/source.rs`, `tests/queries.rs`)

- [x] `a_file_shorter_than_the_part_has_grown`: 10 KiB that grow; whose first bytes change; whose old end changes. Grown; changed; changed. Added: the same with 64 KiB and with 192 KiB, where the two parts are different ones
- [x] `a_preview_says_what_ended_it`: held at a gate before output 20, and before record 1,000. The time ends the one, the limit the other
- [x] `a_large_view_is_counted_to_its_end`: chunks with more records than one page has, and a large record as the last of each. (More large records than one page has would be 64 GiB.) Every one is counted once, and none behind the last record of the preview; in lines and in an object
- [x] added: `a_document_that_grew_has_no_preview`: only lines may grow
- [x] Commit `test: hold the guards of previews and of files that grow`

## At the end

- [x] Each guard taken out by hand once more. One goes unnoticed: `time` against `limit` in `Kept::answer`, for p
- [x] All checks, one push, the report

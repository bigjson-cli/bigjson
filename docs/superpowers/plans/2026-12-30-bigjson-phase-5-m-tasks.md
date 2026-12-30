# bigjson phase 5, package m: task list of the part for editing and saving

**Package:** "Package m: Speed and memory of editing, saving, checking" of `2026-12-26-bigjson-phase-5-hardening.md`, without the schema check. Branch `claude/p5-m-edits`.

**Goal:** editing and saving are measured as the older parts are, and what misses its goal is mended or written down.

Files: `xtask/src/measure.rs`, `xtask/src/large.rs`, `xtask/src/drive.rs`, `xtask/src/measure/page.rs`, new `xtask/src/measure/edits.rs`, new `xtask/src/large/edits.rs`, `xtask/tests/measure.rs`, `docs/measurements/`.

## Where the plan and the code differ

| The plan | The code | So |
|---|---|---|
| "a temporary file is left after the next start" is a fault | What a kill leaves is deleted at the **next save** of the same file (`SaveStep::Clear`), and by an export to it. The start deletes nothing, and the spec asks for nothing else | After each kill at most one such file may be there, and none after the next save |
| "a bulk change on 1,000,000 records" | `level == "error"` has 915,840 matches in 10 GB | The rows take `level == "error" or latency_ms is string`, about 1,000,000 in 10 GB and spread over all of it. The row names the number |
| "the count of the new value is not that of the old one" | A bulk change leaves broken records as they are, and `level == "error"` does not match them | Both files are read line by line by a reader of our own: the same value in each sound line, and not one other byte |
| "the test hook" for a disk without room | The hook is no part of the program that is built: only the tests of the crates have it | A small file system in memory (`tmpfs`), which Linux gives to root. Elsewhere the step is left out and says so; `every_fault_keeps_the_changes` holds that case |
| rows and a step for the schema check | `check.schema` is not in the program | They wait for the second part. The run with 100 GB belongs to it, too: the plan wants the check in it |
| `large` needs 25 GB (README, `hardening.yml`) | With the copies it needs 35 | The README is changed here. The workflow is no file of this package: note for r |

## Decisions

- **The seeds:** 0 for the files, as before. The moments of the kills come from `Places` with a seed of its own, one in each fifth of 1.2 times what the save before took: so the last one can come after the rename.
- **`cp`** is the program of the system, without sharing blocks, and a flush of the copy behind it. The time has both. It and the save read the file from the disk: with 10 GB in 16 GB of memory "in memory" could not be held. They are made in turns, and each share is that of a neighbouring pair.
- **A save starts from a file that is out of memory.** The program has indexed it before, which is not in the time.
- **The file that is saved is a copy** below `target/gen/measure`; it goes at the end of its group.
- **"Answered"** is the answer to `change.add`, `change.undo` and `change.redo`. The count that follows has a row without a goal.
- **Jumps have a third row,** while the count after a bulk change runs: that is when a user looks at it.
- **Bytes for each touched record:** what the program holds more when the count after the change is done, `RssAnon`, divided by the number of records.
- **`large` and the new groups of `measure` look at the free disk** before they begin (`df`).
- **A command that is ended by a signal** cannot stop its program itself: that would need a crate or `unsafe`. A small shell beside each program holds the other end of a pipe. When the command is gone, however it ended, the pipe ends and the shell kills the program. Not on Windows.

## Tasks

- [x] 1. A command that is killed leaves no program: test with `TERM` and `KILL`, then `drive.rs`
- [x] 2. The steps of `large`: `change one value and save`, `save a bulk change`, `save it again, killed five times`, `save on a disk without room`; each look can fail; the readers that compare name the place
- [x] 3. The rows of `measure`: `save one value`, `bulk change`, `save all of it`; each look can fail
- [x] 4. Run both with the shipped program, nothing beside it, and check in the tables
- [x] 5. What misses a goal: the cause, with a profile
- [x] 6. The index that stood still for 6 s after a file of 315 MB was made: the disk or the program
- [x] 7. Take each guard out once; all checks; push once; report

## Findings

- **Every goal for editing and saving is met with 10 GB**, so nothing was made faster: the numbers stand in `docs/measurements/targets.md` and `large-file.md`.
- **A sixth kill** comes just after the answer to a save, so that the new file is always looked at once. The other five are at moments of time.
- **The index that stood still for 6 s is the disk.** A start in a new session with one field index flushes 20 small files. With an idle disk, 315 MB just written and not yet on the disk: all is ready after 0.30 to 0.42 s (12 rounds). While three other programs fill the disk: 8.1 to 8.5 s, and the flushes alone take 7.9 to 8.7 s of that, over all threads. Nothing else in the program waits. The flushes are asked for by the design (an index that a session names is on the disk).
- **The system can refuse for a moment to forget a file** (1 to 3 times, on a busy machine). `cool` asks again.

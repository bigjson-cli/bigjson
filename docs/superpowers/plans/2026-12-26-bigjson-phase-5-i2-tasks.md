# bigjson phase 5, package i2: task list

**Package:** point 11 in "Packages i1 and i2: Points of the server" of `2026-12-26-bigjson-phase-5-hardening.md`, and question 11 of its "Questions for the owner". Branch `claude/p5-i2-command`.

**Goal:** `bigjson export` goes on when `nohup` has started it and the terminal closes, a test holds that `$line` is right before the index is there, and a script notices a document that breaks off.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan.

## Decisions

- **How the program learns that `SIGHUP` was ignored at its start:** on Linux from the line `SigIgn` of `/proc/self/status`, asked in `run_export` before there is a runtime. If the file cannot be read, the signal counts as not ignored, which is what happens today. Then `Interrupts` does not listen to that signal at all, so Tokio puts no handler in place of the ignored one.
- **Elsewhere it is left as it is.** macOS has no such file, and asking the system needs `unsafe` or a new crate. There `nohup bigjson export` still ends with the terminal, so the test runs on Linux alone.
- **For the command only.** The server goes on to listen to `SIGHUP` in every case: the phase plan names the command.
- **The other signals stay.** An ignored `SIGHUP` says nothing about Ctrl+C.
- **The gate for the index** needs a way to give the command its `Hooks`: `run_export_with` beside `run_export`, and one name more in the list of `src/lib.rs`. The test runs it in a process of its own (the test program calls itself), because an export sets the panic hook and the signals of the whole process.
- **Code 1 follows the sentence** "The document is broken at offset …": whenever it is said, the code is 1. The file stays, and the words stay. `head` that stops reading gives 0 as before.
- **No new text for a user.**

## Tasks

### 1. A document that breaks off (`src/export/command.rs`, `tests/export_command.rs`)

- [x] `a_document_that_breaks_off`: `[{"a":1},{"a":2},{"a"` with and without a query and a filter, to standard output, with `--out`, from standard input → code 1, the sentence of today, the two records
- [x] added: `a_whole_document_ends_well`: the same document with its end, and a whole list inside → code 0, the sentence about the count alone
- [x] Commit `fix: end with code 1 when an exported document breaks off`

### 2. Line numbers (`src/export/command.rs`, `src/lib.rs`, `tests/export_command.rs`)

- [x] `line_numbers_wait_for_the_index`: `$line` in the query, and in the filter too. Lines in six chunks with the index held to the end; a document whose index is let go when the export has begun to write → every number is right
- [x] It fails when the core does not wait for the number of a chunk (`needs_number` in `save/ordered.rs` taken out by hand)
- [x] Commit `test: hold that line numbers wait for the index`

### 3. `nohup` (`src/server/program.rs`, `src/export/command.rs`, `tests/export_command.rs`)

- [ ] `an_export_survives_its_terminal`: started with `SIGHUP` ignored, then `SIGHUP` → it goes on to its end, code 0. The same start, then `SIGINT` → it stops. A normal start, then `SIGHUP` → it stops, as before
- [ ] added: `an_ignored_hangup_is_seen` (`program.rs`): lines of `/proc/self/status` with and without the signal, with other signals, without the line
- [ ] `a_signal_leaves_nothing` leaves `SIGHUP` out when the tests themselves run with it ignored
- [ ] Commit `fix: let an export go on that ignores the end of its terminal`

### 4. The end

- [ ] Take out each new `if`, one after the other
- [ ] The command tests 20 times beside a build
- [ ] All checks, merge `origin/main`, all checks again, push once, report

# bigjson phase 3, package q: task list

**Package:** "Package q: Quitting and leaving" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-q-quitting`, from the head of `claude/p3-g1-save`.

**Goal:** bigjson never ends, and never leaves a session, with pending changes that nobody was asked about.

**Files:** `PROG/src/{server.rs,server/program.rs,files/switch.rs}`, `PROG/src/session/{switch,saved}.rs`, `PROG/src/session/saved/`, `PROG/tests/{quitting,start,switching}.rs`, and the new area `quitting` of the texts. **Places outside of them,** each a few lines: `PROG/src/session/tab.rs` (whether a change is on its way) and `PROG/src/files/hub.rs` (the same for all tabs; a switch and the end stop the saves and the steps in the moment in which they close the files).

## Decisions left to the package

**The texts beyond those of decision 47** stand in `crates/bigjson-text/texts/quitting.toml`. What is about one thing has a sentence of its own, that of the plan where there is one. What is about several things names all of them in one sentence: "a.jsonl is being saved, b.jsonl has pending changes, and an export is running. Switch, and lose all of it?" No sentence is cut out of one with a name in it any more.

## Further decisions

- **What would be lost** (`Loss`, `files/switch.rs`) is one value for both: the files that are being saved and those with changes, each with its `rev`; whether a change is on its way; an export; piped data; the session that cannot be written. The terminal looks at the first three only.
- **A yes covers what the question named.** Each time something would be lost that it did not name, the question comes again, whole. A file in another `rev`, a save that began, an export, piped data, a session that cannot be written: each counts. A yes to stopping a save covers the changes of that save too, but a yes to losing changes does not stop a save that began since.
- **After another switch** the question of before is about files that are closed, so a yes to it covers nothing.
- **`force` without a question before it** covers what it covered until now: exports, piped data, a session that cannot be written. It never covers pending changes or a save.
- **A change that is on its way** counts from the moment in which its request was read. A switch waits up to half a second for it, because most take milliseconds, and then sees it. One that takes longer is a reason of its own to ask; a yes stops it. The terminal does not wait.
- **The last look** before the files are closed is under the lock of the hub, where a step is shown: a step was seen before it, or its request is still there.
- **A save that is stopped by a switch** hears it in the same moment in which the files go, so nothing is stopped when the switch is refused at last.
- **The pause of 500 ms** begins when the question goes out, and its last moment belongs to it. An ignored interrupt does not make it longer. A new question has a pause of its own.
- **What is asked in the terminal** goes out on a thread of its own: a terminal that takes nothing must not keep a second Ctrl+C or SIGTERM from being heard.
- **The end** stops the saves, closes the files, and waits up to 1 second for what is being written. What is left then is deleted by its name (`delete_unfinished`). A rename under way is waited for, up to 10 seconds, because a disk that hangs must not hold the program for ever. On Windows nobody can delete a file that is being written, so there the first wait is 10 seconds.
- **The query of a place that is too long** was answered with `bad_request` by package i1 of phase 5. This plan wants the place to stay without its query, so the test of i1 is replaced by the one that is named here.

## Task 1: quitting

Tests in `tests/quitting.rs` and beside `Ending` in `program.rs`.

- [ ] `without_changes_one_interrupt_ends`, `with_changes_it_asks_first`, `the_second_interrupt_ends`, `one_interrupt_that_comes_twice_is_one` (at 500 ms and at 501), `after_the_changes_are_gone_one_is_enough`, `during_a_save_it_says_so`, `a_save_that_cannot_be_stopped_ends_first`, `a_system_that_asks_is_obeyed`, `many_and_odd_names` (10 names and 11)
- [ ] added: `a_yes_is_for_the_question_that_was_asked` in the terminal: other changes, a save that began, a change on its way
- [ ] added: `a_terminal_that_takes_nothing_holds_up_nothing`
- [ ] added: `nothing_else_ends_it`: the end of standard input, the last tab
- [ ] added: `an_export_and_an_index_end_with_it`: a signal during an export, during the building of an index and of a field index; nothing is left
- [ ] added: through `npm/launcher/bin/bigjson.js`, each signal
- [ ] Commit `feat: ask before quitting with pending changes`

## Task 2: leaving

Tests in `tests/switching.rs`.

- [ ] `leaving_asks_for_pending_changes`, `a_name_with_a_full_stop`, `leaving_while_saving`, `an_export_and_changes_are_told_together`, `a_yes_is_for_the_question_that_was_asked`, `a_force_without_a_question`, `a_session_that_cannot_be_written`
- [ ] added: `a_change_on_its_way_is_not_lost`: of the same tab and of another one, one that ends and one that hangs
- [ ] added: `a_question_of_before_the_switch`
- [ ] Commit `feat: ask before a session is left with pending changes`

## Task 3: the leftover

- [ ] `a_place_with_a_query_that_is_too_long`: at the limit and one byte above it
- [ ] Commit `fix: leave out a query of a place that is too long`

## At the end

- [ ] Try the borders by hand with the release program, also through the launcher
- [ ] Take each guard out once and see a test fail
- [ ] Join the head of `claude/p3-g1-save`; all checks; one push; the report

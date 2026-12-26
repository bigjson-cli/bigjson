# bigjson phase 3, package s1: task list

**Package:** "Package s1: Seams in Rust" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-s1-seams`.

**Goal:** all types, messages, limits and hooks of this phase are on `main`; everything that worked before works as before; a file has a `rev` and an empty list of changes.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan. Each guard is taken out once by hand at the end, and a test has to fail.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast`.

## Decisions

- **How `Files::read` is cut.** The first half takes the handle, waits at the gate of the tests and opens the file. The second, `Files::file_of(reading, source, lines, cancel)`, does all that follows for an open source: first record, kind, the folder of the session, the container, the `File`. So a saved file finds its place in the session in the same way as an opened one. `cancel` is one argument more than the plan names: a document can begin with gigabytes of white space.
- **Counted lines** are used only for a file of lines whose session knows no earlier state of it that has grown: then the index of the session goes on where it ended.
- **How a close waits for a step:** it looks again every 2 ms, as in the seams. A `Condvar` would need a second lock beside `steps`, and the wait is short and rare.
- **`file.reload` and `index.rebuild`** put the new state back on a thread that may wait. Both ask `may_be_dropped` once more **before** they read: a rebuild deletes the indexes first, and a refusal must leave everything as it was.
- **The place of the texts:** the sentences of the program stand in `crates/bigjson/src/texts/{editing,saving}.rs`, as the page "Before l1" of the language plan says. The sentences of the error enums of the core (`Refused`, `Error`) stand at their entries, as the seams write them.
- **The examples of all requests** stand in `tests/support/examples.rs`. The files of `tests/protocol/` take their tables from there.
- **A request that nobody has sorted does not compile:** `read_only_refuses_every_change` sorts each `ClientRequest` with a `match` without `_`.

## Task 1: the core

Files: `Cargo.toml`, `Cargo.lock`, `CORE/Cargo.toml`, `CORE/src/{overlay,limits,error,lib,source,pass,rows,save,jsonl,profile}.rs`, `CORE/src/overlay/{text,changes}.rs`, `CORE/src/pass/{matches,search}.rs`, `CORE/src/save/{ordered,replace}.rs`, `CORE/src/jsonl/counted.rs`, `CORE/benches/{overlay,save}.rs`, `CORE/tests/{limits,errors,interfaces}.rs`, the callers of `Ordered`.

- [ ] `a_current_text_reads_as_it_is_written_out`: 20,000 random texts with splices, read from every offset in small parts; the text written out
- [ ] `an_empty_splice_at_a_border_is_outside`: value 5..9; empty splices at 5, 7, 9; splices 5..9, 4..6, 8..10; only 7 and 5..9 are in it
- [ ] `untouched_says_nothing_is_touched`: each method of `Untouched`; empty, `None`, 0
- [ ] `every_code_is_in_the_table` (longer): 20 codes, `cannot_replace` and `locked` among them
- [ ] `the_code_of_a_query_is_spelled_as_in_the_spec` (longer)
- [ ] `the_limits_of_changes`: the nine constants and their numbers; `CHANGE_TEXT_MAX_BYTES` is the raw edit
- [ ] added, `the_errors_of_a_save_have_their_codes`: the three new entries; their codes and sentences
- [ ] added, `the_facts_are_those_of_the_open_file`: another file takes the name; the facts stay those of the open one
- [ ] Commits `feat: name what a pending change is`, `feat: add the limits and errors of saving`

## Task 2: the protocol

Files: `PROG/src/protocol/`, `PROG/src/failure.rs`, `PROG/tests/protocol/`, `PROG/tests/support/examples.rs`, `PROG/tests/typescript/`, `web/src/protocol/` with `cargo protocol-types`.

- [ ] longer lists: `the_list_of_changes`, `the_requests_are_those_of_the_spec`, `every_request_has_an_example`, `every_event_survives_a_round_trip`, `the_error_codes_are_those_of_the_spec`
- [ ] `older_messages_are_read`: `file.close`, `file.reload`, `index.rebuild`, `save`, `change.list` without the new fields, `bulk` entries without `within`; read, with the meaning of before
- [ ] `absent_fields_are_not_written`: an answer with `older: None`, an event without `failed`; the fields are not there
- [ ] `container_find_goes_round`: the example of "Points about the spec", 4; the same text
- [ ] Commit `feat: add the messages of editing`

## Task 3: hooks in the server

Files: `PROG/src/files.rs`, `PROG/src/files/{pending,save,save_as,hub,switch,restore,profiles,watch}.rs`, `PROG/src/texts.rs`, `PROG/src/texts/`, `PROG/src/server/testing.rs`, `PROG/src/session.rs`, `PROG/src/session/{changes,bulk,save,save_as,requests,filter,indexes}.rs`, `PROG/tests/{requests,indexes}.rs`.

- [ ] `a_rev_never_goes_down`: open; reload three times; reload as the other kind; rebuild in a session; `rev` goes up each time and the file keeps its id
- [ ] `a_file_without_changes_closes_without_a_word`: `file.close` with and without `drop`; closed
- [ ] `the_requests_of_this_phase_answer`: each new `op`; `internal`, the sentence, the tab goes on
- [ ] `read_only_refuses_every_change`: `--read-only` and one of every request; `read_only` for `change.*`, `save`, `save.as`; an answer of its own for all others
- [ ] `an_open_file_is_made_of_a_source`: `file_of` with an open source, with and without counted lines; the same file as `file.open` gives
- [ ] added, `a_step_between_the_halves_of_a_reload_counts`: a step after the file was read again and before it is put back; the `rev` of the new state is higher still
- [ ] added, `pending_changes_are_not_lost_without_a_word`: close and reload with no `drop`, an older one, the right one; `busy` with the name and the number, and the last one goes through
- [ ] added, `a_question_names_the_files`: none, one, two and three files with changes
- [ ] Commits `feat: give an open file a list of changes`, `refactor: make a file of an open source`

## Task 4: hints of views

Files: `PROG/src/files/hub.rs`, `PROG/src/session/requests.rs`, `PROG/tests/requests.rs`.

- [ ] `a_hint_is_kept_for_its_view`: two views, hints; one closes; the last hint of the other, nothing of the closed one; a hint without `keep` leaves the list
- [ ] `a_hint_has_at_most_so_many_ids`: 1,000 and 1,001 ids; taken; `bad_request`
- [ ] Commit `feat: keep the places that a page wants translated`

## Task 5: the life of a request

Files: `PROG/src/session/{requests,tab,indexes}.rs`, `PROG/src/files/pending.rs`, `PROG/tests/requests.rs`.

- [ ] `requests_of_a_file_keep_their_order`: `change.add` held at a gate, then `change.undo`, `save`, `file.close`; two files, two tabs; each begins after the one before it has ended, others do not wait
- [ ] added, `nothing_is_kept_of_requests_that_have_ended`: 10,000 files; at most the last one is noted
- [ ] `a_save_lets_the_next_one_begin`: a stub that lets the next one begin and then waits
- [ ] `a_cancel_is_told_and_not_answered`: `cancel` for a request in line, at work, done; the work sees it, one answer
- [ ] `a_save_outlives_its_tab`: the tab closes while `save` and `change.add` wait; the save is not cancelled, the change is
- [ ] `closing_never_waits_on_the_runtime`: `steps` of 8 files held, 8 `file.close`, 2 threads; other tabs get answers; the closes end when `steps` is free. The same for `file.reload`
- [ ] `many_files_are_closed_together` (exists)
- [ ] `a_close_stops_a_step_that_has_just_begun`: `step_gate` holds a step, a close comes, the gate opens; the step ends with `cancelled`, the file is closed
- [ ] `a_save_is_noted_until_it_ends`: `begin_save` twice, a step, a close, `steps_of_save`, `stop_saves`, drop
- [ ] `a_close_stops_the_step`: close, reload, rebuild, with and without the right `drop`
- [ ] added, `a_refused_rebuild_leaves_the_indexes`: `index.rebuild` with pending changes and no `drop`; `busy`, and the indexes are there
- [ ] `the_reason_comes_before_the_stop`: work that answers as soon as it sees its `cancel`, 1,000 times
- [ ] Commits `feat: work off the changes of a file in order`, `feat: let a request end by itself when it is stopped`

## At the end

- [ ] Look at what a `Track` holds, for a `Place` that outlives its file, and say it in the report
- [ ] Take each guard out once, see its test fail, put it back
- [ ] All checks, one push, the report

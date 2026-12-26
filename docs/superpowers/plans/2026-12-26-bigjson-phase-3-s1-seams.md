# bigjson phase 3, package s1: task list

**Package:** "Package s1: Seams in Rust" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-s1-seams`.

**Goal:** all types, messages, limits and hooks of this phase are on `main`; everything that worked before works as before; a file has a `rev` and an empty list of changes.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan. Each guard is taken out once by hand at the end, and a test has to fail.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace --no-fail-fast`.

## Decisions

- **How `Files::read` is cut.** The first half takes the handle, waits at the gate of the tests and opens the file. The second, `Files::file_of(reading, source, lines, cancel)`, does all that follows for an open source: first record, kind, the folder of the session, the container, the `File`. So a saved file finds its place in the session in the same way as an opened one. `cancel` is one argument more than the plan names: a document can begin with gigabytes of white space.
- **Counted lines** are used only for a file of lines whose session knows no earlier state of it that has grown: then the index of the session goes on where it ended.
- **How a close waits for a step:** it looks again every 2 ms, as in the seams, and holds nothing meanwhile. A `Condvar` would need a second lock beside `steps`, and the wait is short and rare.
- **`file.reload` and `index.rebuild`** put the new state back on a thread that may wait. Both ask `may_be_dropped` once more **before** they read: a rebuild deletes the indexes first, and a refusal must leave everything as it was.
- **The place of the texts:** l1 was merged just before the push, so all sentences of this package stand in the catalogue: `texts/editing.toml` and `texts/saving.toml`, and the unit `change` in `texts/units.toml`. `Refused` and `Error` give them with `text()`. No word was changed on the way.
- **A close or a reload asks the state that is open.** Two tabs can have one file read again at the same time. The second one waits for the steps of a state that is gone by then, and the new state has changes of its own. So `take_out`, `try_to_take_out` and `put_back` look, once they have the steps (`Files::if_at_rest`), whether this state is still the open one, and begin again if not.
- **`LastLook` is exported** from `bigjson_core::save` with the others: g1 uses it, and the seam leaves it out.
- **An `export` with a path** counts as a change in `read_only_refuses_every_change`: it writes a file, and `main` refuses it already.
- **The examples of all requests** stand in `tests/support/examples.rs`. The files of `tests/protocol/` take their tables from there.
- **A request that nobody has sorted does not compile:** `read_only_refuses_every_change` sorts each `ClientRequest` with a `match` without `_`.

## Task 1: the core

Files: `Cargo.toml`, `Cargo.lock`, `CORE/Cargo.toml`, `CORE/src/{overlay,limits,error,lib,source,pass,rows,save,jsonl,profile}.rs`, `CORE/src/overlay/{text,changes}.rs`, `CORE/src/pass/{matches,search}.rs`, `CORE/src/save/{ordered,replace}.rs`, `CORE/src/jsonl/counted.rs`, `CORE/benches/{overlay,save}.rs`, `CORE/tests/{limits,errors,interfaces}.rs`, the callers of `Ordered`.

- [x] `a_current_text_reads_as_it_is_written_out`: 20,000 random texts with splices, read from every offset in small parts; the text written out
- [x] `an_empty_splice_at_a_border_is_outside`: value 5..9; empty splices at 5, 7, 9; splices 5..9, 4..6, 8..10; only 7 and 5..9 are in it
- [x] `untouched_says_nothing_is_touched`: each method of `Untouched`; empty, `None`, 0
- [x] `every_code_is_in_the_table` (longer): 20 codes, `cannot_replace` and `locked` among them
- [x] `the_code_of_a_query_is_spelled_as_in_the_spec` (longer)
- [x] `the_limits_of_changes`: the nine constants and their numbers; `CHANGE_TEXT_MAX_BYTES` is the raw edit
- [x] added, `the_errors_of_a_save_have_their_codes`: the three new entries; their codes and sentences
- [x] added, `the_facts_are_those_of_the_open_file`: another file takes the name; the facts stay those of the open one
- [x] Commits `feat: name what a pending change is`, `feat: add the limits and errors of saving`

## Task 2: the protocol

Files: `PROG/src/protocol/`, `PROG/src/failure.rs`, `PROG/tests/protocol/`, `PROG/tests/support/examples.rs`, `PROG/tests/typescript/`, `web/src/protocol/` with `cargo protocol-types`.

- [x] longer lists: `the_list_of_changes`, `the_requests_are_those_of_the_spec`, `every_request_has_an_example`, `every_event_survives_a_round_trip`, `the_error_codes_are_those_of_the_spec`
- [x] `older_messages_are_read`: `file.close`, `file.reload`, `index.rebuild`, `save`, `change.list` without the new fields, `bulk` entries without `within`; read, with the meaning of before
- [x] `absent_fields_are_not_written`: an answer with `older: None`, an event without `failed`; the fields are not there
- [x] `container_find_goes_round`: the example of "Points about the spec", 4; the same text
- [x] Commit `feat: add the messages of editing`

## Task 3: hooks in the server

Files: `PROG/src/files.rs`, `PROG/src/files/{pending,save,save_as,hub,switch,restore,profiles,watch}.rs`, `PROG/src/server/testing.rs`, `PROG/src/session.rs`, `PROG/src/session/{changes,bulk,save,save_as,requests,filter,indexes}.rs`, `PROG/tests/{requests,indexes}.rs`.

- [x] `a_rev_never_goes_down`: open; reload three times; reload as the other kind; rebuild in a session; `rev` goes up each time and the file keeps its id
- [x] `a_file_without_changes_closes_without_a_word`: `file.close` with and without `drop`; closed
- [x] `the_requests_of_this_phase_answer`: each new `op`; `internal`, the sentence, the tab goes on
- [x] `read_only_refuses_every_change`: `--read-only` and one of every request; `read_only` for `change.*`, `save`, `save.as`; an answer of its own for all others
- [x] `an_open_file_is_made_of_a_source`: `file_of` with an open source, with and without counted lines; the same file as `file.open` gives
- [x] added, `a_step_between_the_halves_of_a_reload_counts`: a step after the file was read again and before it is put back; the `rev` of the new state is higher still
- [x] added, `pending_changes_are_not_lost_without_a_word`: close and reload with no `drop`, an older one, the right one; `busy` with the name and the number, and the last one goes through
- [x] added, `a_state_that_came_meanwhile_is_not_lost`: a file is read again while somebody waits for the steps of the old state; the changes of the new one are asked about
- [x] added, `a_step_that_has_just_ended_counts`: a step ends between the question and the lock, 200,000 tries; nothing is lost
- [x] added, `a_new_file_has_no_changes`, `a_refused_change_says_why`, `a_place_does_not_keep_the_file`
- [x] added, `a_question_names_the_files`: none, one, two and three files with changes
- [x] Commit `feat: give an open file a list of changes`, with the cut of `Files::read` and the field of task 4

## Task 4: hints of views

Files: `PROG/src/files/hub.rs`, `PROG/src/session/requests.rs`, `PROG/tests/requests.rs`.

- [x] `a_hint_is_kept_for_its_view`: two views, hints; one closes; the last hint of the other, nothing of the closed one; a hint without `keep` leaves the list
- [x] `a_hint_has_at_most_so_many_ids`: 1,000 and 1,001 ids; taken; `bad_request`
- [x] In the commits of tasks 3 and 5: both write the same lines

## Task 5: the life of a request

Files: `PROG/src/session/{requests,tab,indexes}.rs`, `PROG/src/files/pending.rs`, `PROG/tests/requests.rs`.

- [x] `requests_of_a_file_keep_their_order`: `change.add` held at a gate, then `change.undo`, `save`, `file.close`; two files, two tabs; each begins after the one before it has ended, others do not wait
- [x] added, `nothing_is_kept_of_requests_that_have_ended`: 10,000 files; at most the last one is noted
- [x] `a_save_lets_the_next_one_begin`: a stub that lets the next one begin and then waits
- [x] `a_cancel_is_told_and_not_answered`: `cancel` for a request in line, at work, done; the work sees it, one answer
- [x] `a_save_outlives_its_tab`: the tab closes while `save` and `change.add` wait; the save is not cancelled, the change is
- [x] `closing_never_waits_on_the_runtime`: `steps` of 8 files held, 8 `file.close`, 2 threads; other tabs get answers; the closes end when `steps` is free. The same for `file.reload`
- [x] `many_files_are_closed_together` (exists)
- [x] `a_close_stops_a_step_that_has_just_begun`: `step_gate` holds a step, a close comes, the gate opens; the step ends with `cancelled`, the file is closed
- [x] `a_save_is_noted_until_it_ends`: `begin_save` twice, a step, a close, `steps_of_save`, `stop_saves`, drop
- [x] `a_close_stops_the_step`: close, reload, rebuild, with and without the right `drop`
- [x] added, `a_save_waits_for_the_step`: a step at the gate, then `begin_save`; the step ends first, and is not refused
- [x] added, `a_refused_reload_reads_nothing`: pending changes and a file that is gone; `busy`, and with the right `drop` `not_found`
- [x] added, `how_a_request_is_stopped`, `a_tab_knows_what_it_was_asked`: the four kinds of `Stops`; the last question of a tab
- [x] added, `a_refused_rebuild_leaves_the_indexes`: `index.rebuild` with pending changes and no `drop`; `busy`, and the indexes are there
- [x] `the_reason_comes_before_the_stop`: the message is in line; `cancel` is not set yet
- [x] Commit `feat: work off the changes of a file in order`

## At the end

- [x] Look at what a `Track` holds, for a `Place` that outlives its file, and say it in the report
- [x] Take each guard out once, see its test fail, put it back
- [x] All checks, one push, the report

## After the review

- [x] A close ends a reload and a rebuild of the same tab: both let the next request begin once they have asked, and before they wait for their turn. `a_close_ends_what_reads_the_file_again`, with ten files at once. A rebuild asks once more just before it deletes: `a_rebuild_asks_again_before_it_deletes`
- [x] Nobody holds the session while it waits for a step (`Files::at_rest`): `a_close_that_waits_holds_up_nobody`
- [x] `each_request_has_its_life`: a `match` without `_` says of every request whether it keeps the order and how it is stopped
- [x] `a_state_that_is_gone_is_left_alone`, `a_step_needs_the_bytes_that_were_opened`, `a_step_that_is_over_is_not_stopped`, `the_pages_are_told_how_many_changes_there_are`, `a_switch_asks_about_pending_changes`
- [x] `the_reason_comes_before_the_stop` looks at the `cancel` in the moment at which the message is in line
- [x] `saving.too_little_space` writes sizes
- [x] The plan of phase 3 shows the seams as they were built

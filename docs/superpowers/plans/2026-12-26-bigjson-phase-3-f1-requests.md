# bigjson phase 3, package f1: task list

**Package:** "Package f1: The requests of changes" of `2026-12-26-bigjson-phase-3-editing.md`. Branch `claude/p3-f1-requests`.

**Goal:** the requests `change.*` for single records and `container.find` work, in order, within their limits, whatever a page sends. Views do not follow yet: that is f2.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan. Each guard is taken out once by hand at the end, and a test has to fail.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, the tests of `bigjson`; before the push all checks of the phase plan.

## Decisions

- **Which thread prepares** (left to the package): `Work::run` with the places of `records`. A step reads a record, as `record.get` does. So that many requests about one file do not take all of these places while they wait for each other, each file has a turn of its own (`FilePending::turn`), which is waited for without a thread. A tab has at most 8 of them at work (`Kind::Step`), and none begins while the tab reads no answers.
- **A change on an old state** is refused with `not_open`, "This list is not open", when the tab has no view of the state that is open now, and also when the request came before the answer to the `view.open` of that view: such a page cannot have seen a record of it. The same for `change.revert` and for `container.find`. What the page has seen is noted once, when the request comes (`Call::note_seen`): it closes a view right behind a change. When the steps are held it is only asked whether that state is still the open one. `change.undo`, `redo` and `discard` name no record and need no view.
- **What stays open there:** any view of the new state is enough. A tab that has opened one list again can still send a change of an old row of a second list, or one that it sent while the answer to `view.open` was on its way. Only the `rev` that the page saw could tell; that is a change of a seam, so it is reported and not made.
- **Taking a step in** has three parts, all under `steps`. Under the hub it is looked whether the file is still the open one and not changed on the disk, and the bytes are counted in; then the list takes the step in, and `touched` is found, which can read the file; then under the hub the new state, the views, the answer and the events. So nothing is read under the hub, and nothing can fail once the list has taken the step in, but the end of the file itself.
- **A stale `Prepared`** cannot come: `steps` is held over both halves. `seq: 0` means that only the spacing would change.
- **`touched`** has the records of the file's own container and of each list on which a tab has a view. It is `null` with more than 1,000 ids, with more than 16 lists, when a view was opened meanwhile, when the index of a list is not done (of lines it does not matter), and when it cannot be found out. The neighbour of a new record is not named.
- **The limit of memory** holds for what adds: a change, a bulk change and a revert. Undo, redo and discard are always taken: they add no text, and somebody who has no room must be able to go back.
- **The number of a change** never comes again for one file, also not after a reload or a save, as decision 10 asks. The list of the core begins at 1 with each state, so the pages see the first `rev` of the state more (`PendingNow::first_rev`). The page (package w) tells by it whether a draft still belongs to its record. The number behind the `+` of a new record does begin again.
- **`set` with an empty path** is taken as `replace`, and the list says `replace`: an empty path is the whole record.
- **A key that is not there** in a single `set`: `bad_id`, as the core says.
- **A record that the index has not reached yet** (after a save or a reload of a document) is waited for before the step begins, so that a change of it is not `bad_id`.
- **A list that does not fit into a message** although the texts are cut, because of long ways: the newest that fit, and `older` counts the others.
- **The texts of a bulk change** are cut as all others.
- **`too_large` with a count** (more than 1,000,000 members with one name, or places) has a text of its own.
- **Files of others that are touched:** `files/hub.rs` gets `views_of`, which only reads; without it nobody can ask which views a tab has. The tests in `session/requests.rs` that took `change.undo` for a request without a handler are led on.

## Task 1: single changes

Files: `PROG/src/files/{pending,hub}.rs`, `PROG/src/session/{changes,tab,requests}.rs`, `PROG/tests/{changes,requests}.rs`, `crates/bigjson-text/texts/editing.toml` with what `cargo texts` writes.

| Test | Input | Result |
|---|---|---|
| `each_kind_goes_round` | set, rename, replace, insert, duplicate, delete, in a list, an object, a document | the answer, the event, the entry in `change.list`, `pending` in `files.updated` |
| `every_refusal_has_its_code` | each `Refused`, `bad_id`, `container_gone`, `not_open`, `too_large` | the code and the sentence; `rev` as before, no event |
| `the_answer_comes_before_the_events` | the tab that asks | answer, `changes.updated`, `files.updated` |
| `undo_redo_revert_discard` | in a row; on an empty list | the counts and flags; "nothing to undo" is an empty answer without an event |
| `the_list_is_cut_and_goes_on` | 1,001 changes; `before` | 1,000 and `older: 1`; the last one |
| `an_answer_fits_a_message` | 1,000 changes with texts of 1 MiB | each cut after 400 characters; below 2 MiB |
| `find_gives_the_path_in_the_file` | after an insert before it, after a rename above it; a new value | the path of the file; `container_gone` |
| `a_change_needs_a_view_of_this_state` (added) | another tab reads the file again; no view; a view that is opened behind the change; `revert`, `find` | `not_open`, nothing has changed; taken with the new view |
| `a_change_from_before_the_answer_is_refused` (added) | `change.add` and `view.open` on their way together, in both orders | `not_open`; taken after the answer |
| `a_page_can_tell_a_new_state_by_its_numbers`, `the_numbers_of_a_new_state_lead_to_its_changes` (added, for w) | 400 steps and reloads; `revert` and `before` after a reload | each raises `rev`; a step brings one unknown change at most; no number comes again |
| `a_change_outlives_the_view_that_it_was_made_in`, `no_edit_is_lost_when_its_view_closes` (added, after the review) | the view is closed behind the request: held at a gate, at once, behind the next view, with a record of 8 MB | the change is made |
| `only_spacing_changes_nothing` (added) | another spacing | `seq: 0`, no event |
| `other_lists_hear_of_a_change` (added) | a zoomed list and the record around it, each in a tab | ids of both in `touched` |
| `with_many_lists_any_record_is_touched`, `the_ids_of_all_lists_are_counted` (added) | 16 lists on the screens and 17; 1,000 ids in two lists and one more | the ids; `null` |
| `too_many_places_are_no_bytes` (added) | a key that an object has 1,000,001 times; a duplicate one byte too large | each its own sentence |
| `a_file_that_was_changed_in_place_takes_no_change`, `a_step_notices_that_the_file_is_another_one` (added) | known before the step; found out by it | `changed`; all tabs are told |
| `a_value_that_is_not_in_the_file_has_no_way` (added) | `container.find` | `container_gone`, `bad_id` |
| `of_a_list_that_is_being_indexed_any_record_is_touched`, `lines_are_named_without_their_index` (added) | an index at a gate | `null`; the ids |
| `a_record_ahead_of_the_index_is_waited_for` (added) | an index at a gate | the change is made when it goes on |
| `long_ways_fit_a_message` (added) | ways of megabytes | the newest that fit, `older` for the rest |

`find_gives_the_path_in_the_file` is written and `#[ignore]`d: it needs `Overlay::path_in_file` of package b2, whose stub finds nothing.

- [x] Commit `feat: take changes from the page`

## Task 2: order, limits, slow pages

Files: the same.

| Test | Input | Result |
|---|---|---|
| `a_tab_that_reads_nothing` | 250 changes, a second tab that reads nothing | its outbox has one `changes.updated`, with the union of the ids; at 1,001 ids `null` |
| `changes_at_the_limit_of_memory` | the limit from the hook, 8 MiB; texts over two files; undo; close | refused with the sentence; memory measured; room again after closing one file, not after undo; the hook left out: the limit is `PENDING_MAX_BYTES` |
| `a_step_ends_with_its_tab` | a long `prepare`; the tab closes, `cancel`, the file closes | the step ends, nothing has changed, `steps` is free |
| `requests_of_every_kind_at_once` | 250 requests of 8 tabs in random order, among them close and reload | every request has one answer; the end state is that of the list of steps in the order of `seq` |
| `a_step_never_begins_while_saving` | `saving` is set; `change.add` with a text of 1 MiB | `saving`, and the file was not read |
| `a_long_step_holds_up_no_reader` (added) | a step that is being prepared | windows, `hello`, other files go on; a second tab gets its answer |
| `a_step_never_goes_to_a_state_that_is_gone` (added, `pending.rs`) | a step waits for the steps of a state that is gone by then | it is made on the open state, never lost |
| `a_request_that_waits_is_asked_again_what_it_has_seen` (added, `session/changes.rs`) | the file is read again while `change.add`, `change.revert`, `container.find` wait | `not_open` |
| `the_limit_holds_for_all_files_together` (added, `pending.rs`) | the limit of the core and one from the hook, at its value and one byte above; undo, redo, discard, revert without room | refused; taken; taken; refused |
| `a_step_of_a_file_that_was_closed_is_not_made`, `a_step_is_shown_only_in_the_open_state`, `a_file_that_changes_during_a_step_takes_none`, `a_list_that_is_opened_during_a_step_shows_any_record` (added, `pending.rs`) | what can come between the halves of a step | `not_open`, `not_open`, `changed`, `null` |
| `a_change_while_saving_reads_nothing` (added, `session/changes.rs`) | a change of a list that is not there, while a save runs | `saving`, and not `container_gone` |
| `changes_that_wait_are_joined`, `so_many_ids_are_joined_and_no_more`, `a_request_knows_the_answers_before_it` (added, `tab.rs`) | events in line; 1,000 ids and one more; requests around an answer | one event; the ids, `null`; only what came after the answer |
| `a_page_can_name_anything` (added) | ids, ways and views of every kind | a short error, nothing has changed |

- [x] Commits `feat: join the events of a slow tab`, `test: send changes from hostile pages`

## At the end

- [x] Take each guard out once, see its test fail, put it back
- [x] Merge `origin/main`, all checks, one push, the report

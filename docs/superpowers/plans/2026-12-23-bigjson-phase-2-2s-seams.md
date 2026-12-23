# bigjson phase 2, package 2s: task list

**Package:** "2s: Seams in Rust" of `2026-12-23-bigjson-phase-2-filter.md`. Branch `claude/p2-2s-seams`.

**Goal:** every signature and message of "Seams" that is written in Rust by 2s exists, compiles and is tested for its form. No feature works yet.

Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; and in `web/` `npm run check`, `npm run typecheck`, `npm test`, `npm run build` when a generated type changed.

The message `prefs.set` and the store that takes it cannot compile apart, so task 1 leaves the history out and task 2 changes both.

## Task 1: the messages

Files: `crates/bigjson/src/protocol/{common,views,events,fields}.rs`, `crates/bigjson/tests/protocol/{views,events,fields}.rs`, `tests/typescript/usage.ts`; the literals in `src/files/{convert,hub,track}.rs` and `src/session/tab.rs`; generated: `web/src/protocol/index.ts`.

| Test | Input | Result |
|---|---|---|
| `a_view_names_the_texts_to_mark` | a `View` with both kinds of `Highlight`; one with an empty list | the JSON of the plan, in both directions; no field `highlights` |
| `an_error_of_a_filter_has_a_span` | an `ErrorReport` with `span` 3 to 7; one without | `"span":{"start":3,"end":7}`; no field `span` |
| `an_index_tells_its_size` | `IndexProgress` with and without `size` | the field is there; it is not there |
| `a_profile_says_what_it_leaves_out` | `partly` and `estimated` true, and false | the fields are there; they are not there |

`usage.ts` uses each new field once. Commit: `feat: add the messages of phase 2`

## Task 2: the history

Files: `crates/bigjson/src/prefs.rs`, `src/protocol/files.rs`, `tests/prefs.rs`, `tests/protocol/files.rs`, `tests/typescript/usage.ts`; generated: `web/src/protocol/index.ts`.

| Test | Input | Result |
|---|---|---|
| `the_history_changes_in_steps` (protocol) | the three keys as under "Seams" | read and written as shown |
| `the_whole_history_is_not_taken` (protocol) | `{"key":"history","value":[]}` | refused |
| `every_preference_can_be_set` (there already) | every field of `Prefs` but `history` | as before |
| `a_used_filter_comes_first` | use `a`, `b`, `a` | `a`, `b` |
| `a_used_filter_keeps_its_star` | use `a`, star it, use `b`, then `a` | `a` first, with its star |
| `a_star_does_not_move_a_filter` | use `a`, `b`; star `a` | `b`, `a` with a star |
| `a_star_for_an_unknown_filter_does_nothing` | star `x` in an empty list | the list is empty |
| `clear_keeps_the_stars` | three filters, one with a star; clear | the one with the star |
| `the_history_has_a_limit` (there already) | 201 filters without a star and 3 with one | the 200 newest without a star, and the 3 |
| `a_filter_that_is_too_long_is_not_kept` | a text of 1 MiB; then one of 1 MiB + 1 byte | the first is kept; the second is refused with `filter` and "This filter is too long", and the list is as before |
| `two_tabs_do_not_overwrite_each_other` | two stores on one folder; each uses a filter of its own | both see both |
| `a_history_of_the_first_release_stays_readable` (added) | a file with `history` as a list; one step | the list, and the step on top of it |

Commit: `feat: change the filter history in steps`

## Task 3: the core types

Files: `crates/bigjson-core/src/{container,save,profile,error}.rs`; one literal each in `src/profile/fields.rs`, `src/cond/complete.rs` and `tests/usage_profile.rs`; `tests/interfaces.rs`, `tests/errors.rs`; `partly` and `estimated` in `crates/bigjson/src/files/convert.rs`; the five forwards in `src/files/track.rs`, `HalfRead` in `src/session/windows.rs`.

| Test | Input | Result |
|---|---|---|
| `what_threads_share_can_be_shared` (there already) | also `Chunk` and `Walk` | compiles |
| `every_error_has_its_code_and_its_sentence` (there already) | also `Error::Fault` | `internal`, "Something went wrong while filtering" |
| `the_profile_is_passed_on` (there already) | also `partly` and `estimated`, true and false | in the answer; not in the answer |
| `exact_numbers_are_not_called_estimates` (added, in `src/files/convert.rs`) | `estimated` true and false | the same in the answer |
| `a_track_forwards_the_chunks` (added, in `src/files/track.rs`) | a container that gives each of the five methods an answer of its own | the same answers through `Track` |

Commit: `feat: add the core types of the pass, the export and the suggestions`

## Task 4: the server compiles against them

Files: `crates/bigjson/src/session.rs`, `src/session/{requests,tab}.rs`, new `src/session/{analyze,export}.rs`, `src/failure.rs`, `src/server/{program,testing}.rs`, `tests/support/server.rs`.

| Test | Input | Result |
|---|---|---|
| `requests_of_later_phases_are_refused` (there already, unchanged) | `analyze`, `export` and the others | `internal`, "This version of bigjson cannot do this yet." |
| `an_error_of_a_condition_keeps_its_span` | the `ConditionError` of `level ==`, and that of `a matches /(?=b)/` | `filter` with `span` 8 to 8; `regex` with the span of the literal, 10 to 17; the messages of the core |
| `a_failure_is_sent_with_its_span` (added, in `src/session/tab.rs`) | a `Failure` with a span, and one without | the event `error` with `span`; without it |

Commit: `feat: prepare the server for filters`

## Follow-up: the history after the review

Branch `claude/p2-2s-history`. Files: `crates/bigjson/src/prefs.rs`, `tests/prefs.rs`.

**Fix 1: the history as a whole has a limit.** Its texts take at most 4 MiB together (`HISTORY_MAX_BYTES`), so the answer to `prefs.get` always fits into a message.

| Test | Input | Result |
|---|---|---|
| `a_long_history_fits_into_a_message` | 40 texts of 1 MiB are used | `prefs` as JSON is below `MESSAGE_MAX_BYTES`; the list is the 4 newest |
| `starred_filters_are_never_dropped_for_room` | the oldest of 3 texts of 1 MiB has a star, then 5 more | the 3 newest and the one with the star |
| `a_history_full_of_stars_takes_no_more` | 4 starred texts of 1 MiB, then `a`; then one of the 4 again | `filter`, "The filter history is full. Remove a starred filter first.", the list as before; the known one moves to the front |
| `a_history_above_the_limit_is_cut_at_its_next_change` | a file with 6 texts of 1 MiB, the oldest with a star; then `a` is used | all 6 load; then `a`, the 2 newest and the one with the star |

- [x] Commit: `fix: limit the size of the whole filter history`

**Fix 2: steps that could not be stored stay steps.** They are done again on what the file holds then, instead of a list that is put over it.

| Test | Input | Result |
|---|---|---|
| `a_step_that_was_not_stored_does_not_drop_those_of_others` | A uses `a` and the write fails; B uses `b`; A sets `wrap` | A sees `a`, `b` before the change; the file has `a`, `b` and `wrap` after it |
| `every_kind_of_step_is_done_again` | A clears, uses `a` and stars it, all without a write; B uses `x`, `y`, `b` and stars `y`; A sets `wrap` | `a` with a star, `y` with a star: the clearing comes after what B did |
| `steps_that_wait_for_a_write_have_a_limit` (in `src/prefs.rs`) | 6 texts of 1 MiB, all without a write | the steps of the 4 newest wait |

- [x] Commit: `fix: keep filters of other programs after a failed write`

**Fix 3: an empty filter is not kept.**

| Test | Input | Result |
|---|---|---|
| `an_empty_filter_is_not_kept` | use an empty text, and one of white space | `Ok`; the list is empty and no file is written |

- [x] Commit: `fix: keep no empty filter in the history`

**Decisions**

- **An empty text is answered as done, and nothing happens.** An empty filter is allowed and means "no filter" (`view.open` treats it so), so the user did nothing wrong and has nothing to correct: an error would only be noise.
- **A known filter with a star is never refused**, also when the history is full: using it adds no text.
- **A step that is refused when it is done again is left out.** Its request was answered long ago.
- **Steps that wait for a write are limited** to `HISTORY_MAX_BYTES` of text as well; the oldest go first. Otherwise a disk that stays full would let them grow without end.

## Decisions left to the package

- **Where `TextRange` lies:** in `protocol/events.rs`, beside `ErrorReport`, the only message that uses it.
- **The forwards in `Track`:** written out, without a macro. They are five short methods beside eight of the same form, and a macro would hide a missing one.

# bigjson phase 2x, package s: task list

**Package:** "Package s: Seams" of `2026-12-24-bigjson-phase-2x-sessions-and-indexes.md`. Branch `claude/p2x-s-seams`.

**Goal:** every signature, message and number of "Seams" that is written in Rust exists, compiles and is tested for its form. No feature works yet.

Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; and in `web/` `npm run check`, `npm run typecheck`, `npm test`, `npm run build` when a generated type changed.

## Decisions

- **Order of the events.** `session.updated` and `index.updated` stand after `save.progress` and before `error`, as in the table "Events" of the spec, section 12.
- **`session` in place of `id`** in the requests `session.open`, `session.rename`, `session.duplicate` and `session.delete`. A request is one JSON object with its number in `id`, so a second `id` in it cannot be read ("duplicate field") and is of two types in TypeScript. `record.get` has the same rule since phase 1. Only the name on the wire differs from the plan: the Rust fields are still called `id`, and so is the field in every answer and event.
- **Order of the requests.** After `cancel`, as in the table of the spec, and not after `schema.infer`, as the plan says: a test holds the order of the spec.
- **What stubs give.** A question gets an empty value (`None`, an empty list, `false`), because "there is nothing" is true as long as nothing is kept. An action whose success a caller would rely on gives an error: `Error::Fault` in the core, `internal` with "This version of bigjson cannot do this yet." in the server. An action that is right to do nothing gives `Ok`: `FieldIndexes::{save, remove}`, `Lines::keep_in`, `Containers::keep_in`. No stub panics.
  - `FirstBytes` knows its size, and reading it gives `Error::Fault`.
  - `IndexFolder::while_current` runs what it is given: a folder that nobody can clear is always current.
  - `field_path` refuses every text, with the sentence of the seam.
- **`Seal::within`** puts the two lengths first, then `kind`, then `name`: the order in which the sentence under "Seams" names them. A test holds the bytes, worked out apart from the program, because a change would make every session on a disk one of somebody else.
- **`IndexFolder::sizes`** counts files, by their length, that lie directly where the layout puts them, under names of 16 lower-case hex digits. Links count for neither, also when the folder itself is one. A folder that is not there takes nothing.
- **The data folder of the user** is the local one. Only on Windows is there another: it is copied from computer to computer with the user's profile, and indexes of up to 50 GB are no load for that.
- **`fromIndex`** is left out when it is 0, as the spec says in section 12, "Events".
- Types of the server part that exist in the core and in the protocol (`ContainerPath`, `FileKind`) are those of the protocol there.

## Task 1: the messages

Files: `crates/bigjson/src/protocol.rs`, `src/protocol/{common,events,files,requests,views}.rs`, new `src/protocol/{sessions,indexes}.rs`, `tests/protocol/{main,changes,events,views}.rs`, new `tests/protocol/{sessions,indexes}.rs`, `tests/typescript/usage.ts`; the literals in `src/files.rs`, `src/files/hub.rs`, `src/session/{filter,requests,tab}.rs`; generated: `web/src/protocol/index.ts`.

| Test | Input | Result |
|---|---|---|
| `mending_names_files_and_says_how` | `files` with two paths and `open`; `move` with `path` | as under "Seams"; no field `path` in the first |
| `a_session_is_left_with_null` | `{"op":"session.open","session":null}`; the same without `session` | read; refused |
| `a_session_is_not_the_number_of_the_request` (added) | the four requests that name a session | the number and the name, each as it was |
| `force_is_left_out_when_it_is_off` | `SessionOpen` with `force` false and true | no field; `"force":true` |
| `a_missing_file_says_why` | `why` as `not_found` and as `held` | `"why":"not_found"`, `"why":"held"`; both read back as they were |
| `a_place_leaves_out_what_it_has_not` | a `SessionPlace` without filter and anchor | neither field |
| `a_field_index_is_flat` | a `FieldIndexInfo` | `path`, `state`, `share`, `bytes`, `builtAt` side by side |
| `why_no_field_can_be_indexed` | `refused` with each of its three values, and absent | `"session"`, `"small"`, `"inside"`, no field |
| `the_new_codes_are_written_as_in_the_spec` | the six codes | `session_busy`, `session_damaged`, `no_session`, `busy`, `bad_name`, `index_refused` |
| `hello_has_the_session` | with and without; the session with and without `folder` | the field; no field, both times |
| `a_file_tells_what_its_indexes_take` | `OpenFile` with and without `indexes` | the field; no field |
| `a_view_names_what_could_be_indexed` (added) | a `View` with two fields in `unindexed`, and with none | the field; no field |
| `a_count_tells_what_indexes_answered` (added) | a `ViewCount` with and without `from_index` | `fromIndex`; no field |
| `sessions_are_answered`, `indexes_are_answered`, `storage_is_answered` (added) | an answer to each of the 15 requests, written by hand from the spec | read and written as they are |
| `every_request_survives_a_round_trip`, `every_request_has_an_example`, `every_event_survives_a_round_trip`, `the_error_codes_are_those_of_the_spec` (there already) | also the 15 requests, both events, the six codes | as before |

`usage.ts` uses each new request, both events and each new field once. Commit: `feat: add the messages of phase 2x`

## Task 2: numbers and errors

Files: `crates/bigjson-core/src/{limits,error}.rs`, `src/pass/state.rs` (`again`), `src/pass/tests.rs`, `tests/{limits,errors}.rs`; `crates/bigjson/src/failure.rs`.

| Test | Input | Result |
|---|---|---|
| `what_is_shown_is_sent_before_it_is_written_again` (added name) | `SESSION_VIEW_DELAY`, `SESSION_VIEW_INTERVAL` | the first is below the second |
| `an_index_is_judged_only_where_one_is_allowed` (added name) | `FIELD_INDEX_MIN_BYTES`, `FIELD_INDEX_MIN_CHUNKS` | the first is at least so many chunks |
| `a_state_holds_two_filter_histories` (added name) | `SESSION_STATE_MAX_BYTES` | it holds two |
| `every_error_has_its_code_and_its_sentence` (there already) | also `IndexRefused` | `index_refused`, and the reason as it is |
| `every_code_of_the_core_has_its_code_here` (there already) | also the new code | the same name |
| `the_reason_of_a_failed_test_is_kept` | a test that fails with `IndexRefused`, `NoSpace` and `Write` | `failure()` gives the same code and sentence each time |

Commit: `feat: add the limits and the error of phase 2x`

## Task 3: seals

Files: new `crates/bigjson-core/src/saved.rs`, `src/lib.rs`, new `tests/usage_saved.rs`.

| Test | Input | Result |
|---|---|---|
| `a_seal_belongs_to_one_secret` | one content, two secrets; one secret, two contents | all different |
| `a_seal_belongs_to_one_purpose` | `within("a", "bc")` and `within("ab", "c")`; one kind with two names; one inside the other in both orders | all different; the same call twice is equal |
| `a_seal_is_made_as_it_is_written_down` (added) | a fixed secret, kind, name and content | fixed bytes |
| `sizes_count_both_kinds` | `<16 hex>.index` and `<16 hex>/` with files of known sizes, a file `notes.txt`, a link | the two sums; the last two count for neither |
| `a_folder_that_is_not_there_takes_nothing` (added) | no folder; a link to one | 0 and 0 |

Commit: `feat: seal what is kept in a session`

## Task 4: the core types and the server compile

Files: core: `src/lib.rs`, new `src/{column,fields}.rs`, `src/saved.rs`, `src/cond.rs`, new `src/cond/columns.rs`, `src/{doc,jsonl,pass,source}.rs`, `tests/interfaces.rs`; `crates/bigjson/`: `src/lib.rs`, new `src/saved_sessions.rs`, `src/{files,folders}.rs`, `src/session/filter.rs`, `tests/folders.rs` (the literal); calls of `Lines::new` where the compiler asks.

| Test | Input | Result |
|---|---|---|
| `what_threads_share_can_be_shared` (there already) | also `Seal`, `IndexFolder`, `FieldIndexes`, `FieldReader`, `Room`, `Column`, `Summary`, `Records`, `Plan` | compiles |
| `files_and_lines_implement_their_traits` (there already) | also `FirstBytes` | compiles |
| `under_puts_everything_below_one_folder` (there already) | also `data` and `sessions` | the folder, and `sessions` in it |

Commit: `feat: add the core types of sessions and indexes`

## Task 5: requests are refused

File: `crates/bigjson/tests/requests.rs`.

| Test | Input | Result |
|---|---|---|
| `requests_of_later_phases_are_refused` (there already) | also the 15 new requests | `internal`, "This version of bigjson cannot do this yet." |
| `without_a_session_nothing_is_said_of_one` (added) | `hello`, `file.open`, `view.open` and the last `view.count` of a filter, without a session | no `session`, `indexes`, `unindexed`, `fromIndex` |

Commit: `test: refuse the requests of phase 2x for now`

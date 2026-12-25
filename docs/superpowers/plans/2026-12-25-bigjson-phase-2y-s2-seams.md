# bigjson phase 2y, package s2: task list

**Package:** "Package s2: Seams" of `2026-12-25-bigjson-phase-2y-queries.md`. Branch `claude/p2y-s2-seams`.

**Goal:** every signature, message and number of "Seams" that is written in Rust exists, compiles and is tested for its form. No feature works yet.

Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. Tests marked "added" are not in the phase plan.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; and in `web/` `npm run check`, `npm run typecheck`, `npm test`, `npm run build` when a file there changed.

## Decisions

- **Where the types stand.** `QueryError`, `Query`, `compile`, `is_all`, `line_and_column` and the two questions `needs_…` in `query.rs`; `TableColumn` and `Query::columns` in `query/columns.rs`; `Ran` and `Query::run` in `query/run.rs`; `Value` and `Raw` in `query/value.rs`; `Outputs` in `query/outputs.rs`; `Analysis`, `analyze` and `from_fields` in `query/analysis.rs`. So each later package finds its bodies in a file that it owns. `query.rs` hands all of them on.
- **What is dropped first when a state is full.** Filters without a star, then queries without a star, in the same step, each from the oldest on; then places, then files. A query is longer to write again than a filter.
- **What stubs give.** As in package s of phase 2x: a question gets an empty value, an action whose success a caller would rely on gives an error, and no stub panics. `is_all` says no, so that a query is never taken for an export of whole records; `compile` then refuses it. `Form::write` says `TooLarge` and not `LeftOut`, because the second one is no error. `compile`, `columns` and `from_fields` say "This version of bigjson cannot do this yet."
- **What nobody uses yet.** `expect(dead_code)` only where the package that owns the file is also the first user of everything under the mark: it is told then to take the mark away. Everywhere else `allow`, with its reason: in `cond` and `files.rs`, which no later package may touch, and in `query/tree.rs`, `src/export.rs` and at `table::json_text`, which several packages use one after the other.
- **`Watch::is_spent`** is true from the first question that is refused because of the limit. One whose work took exactly the limit is not spent: nothing was left out. A signal that is set wins over the limit.
- **The words of a refusal** stand once, in `Failure::not_yet`; `not_yet` of `src/session/requests.rs` calls it, because `prefs.rs` cannot reach that one.
- **An `export` with any field of this phase is refused**, also with `guard`, `excel` and `"omit"`, before anything else is looked at.
- **The protocol types of queries** stand in a file of their own, `src/protocol/queries.rs`, with tests in `tests/protocol/queries.rs`.

## Task 1: the messages

Files: `crates/bigjson/src/protocol.rs`, new `src/protocol/queries.rs`, `src/protocol/{changes,events,fields,files,requests,sessions}.rs`, `src/{failure,prefs}.rs`, `src/session/{analyze,export,requests}.rs`, `tests/protocol/{main,changes,events,fields,files}.rs`, new `tests/protocol/queries.rs`, `tests/typescript/usage.ts`, literals in `tests/prefs.rs` and `src/saved_sessions/`; core: `src/cond.rs` (kinds of tokens and completions); `web/`: the generated types, `src/completion.ts`, `src/demo/server.ts`, `src/demo/handlers/export.ts`, literals in tests.

| Test | Input | Result |
|---|---|---|
| `an_export_of_phase_2_is_as_before` | `Export` with `view` and `format` only | no new field; the text of phase 2 is read |
| `an_export_with_a_query` | all fields | as under "On the wire" |
| `the_guard_is_on_when_nothing_is_said` | `guard` absent, `true`, `false` | `None`, `Some(true)`, `Some(false)`; written only when it was there |
| `what_is_not_there_has_two_forms` | `"omit"`, `{"value":"1.0"}`; `"other"`, `{"value":1}` | read; refused |
| `an_answer_tells_what_failed` | `failed` 0 and 1 with `firstFailed` | `"failed":0` without `firstFailed`; both |
| `a_table_format_is_a_word` | the four formats | `jsonl`, `json`, `csv`, `tsv` |
| `a_query_is_analysed_for_a_table` | `QueryAnalyze` with and without `format`; an answer with and without `columns` | the fields; no field |
| `a_preview_has_no_path` | `ExportPreview` with a field `path` | read, and `path` is ignored |
| `a_preview_tells_why_it_ends` (added) | `all`, `limit`, `time` | the three words |
| `the_history_of_queries_has_its_keys` | the three `PrefsSet` | `queryUse`, `queryStar`, `queryClear` |
| `a_place_remembers_a_query` | `SessionPlace` with and without `query` | the field; no field |
| `the_code_of_a_query_is_query` | `ErrorCode::Query` | `"query"` |
| `every_request_has_an_example`, `the_requests_are_those_of_the_spec`, `the_error_codes_are_those_of_the_spec`, `token_and_completion_kinds`, `prefs`, `every_preference_can_be_set` (there already) | also what is new | as before |

`usage.ts` uses each new request and each new field once. Commit: `feat: add the messages of queries and exports as tables`

The refusals of task 4 are part of this commit: an `export` whose query is ignored must not exist in any commit.

## Task 2: numbers and errors

Files: core `src/{limits,error}.rs`, `tests/{limits,errors}.rs`; `crates/bigjson/src/failure.rs`; `web/src/limits.ts`, `web/src/demo/limits.ts`, `web/test/limits.test.ts`.

| Test | Input | Result |
|---|---|---|
| `the_longest_query_fits_in_one_message` (added name) | `QUERY_MAX_BYTES` | times 6 below `MESSAGE_MAX_BYTES` |
| `a_whole_record_is_no_output_that_is_too_large` (added name) | `QUERY_OUTPUT_MAX_BYTES` | not below `TESTED_RECORD_MAX_BYTES` |
| `the_largest_record_can_be_read_through` (added name) | `QUERY_MAX_STEPS` | one step for each KiB of the largest record |
| `a_preview_fits_in_one_message` (added) | `PREVIEW_TEXT_MAX_BYTES` | times 6 below `MESSAGE_MAX_BYTES` |
| `the_code_of_a_query_is_spelled_as_in_the_spec` (added), `every_code_of_the_core_has_its_code_here` (there already) | `ErrorCode::Query` | `query` |
| `all eleven are there`, and each number of the demo | `limits.ts` | those of the Rust file |

Commit: `feat: add the numbers of queries`

## Task 3: `cond` for queries

Files: core `src/cond.rs`, `src/cond/{complete,eval,lexer,number,pattern,search,tree,value,watch}.rs`. It comes before the core types, because the tree is made of them.

| Test | Input | Result |
|---|---|---|
| `a_limit_ends_a_test_like_a_signal` (`watch.rs`) | `limited` with 10 units, one by one, in one piece of 11, and with a set signal; a signal without a limit; a limit above the 4,096 units between two questions | "stop" for good behind the limit; `is_spent` for the limit only |
| `what_queries_get_works_as_in_conditions` (added, `cond.rs`) | `read`, `equal`, `order`, `is_of_kind` | as `==`, `<` and `is` |

All tests of `cond` stay as they are. The benchmark `cond` before and after: no line slower by more than 3 in 100. Commit: `refactor: hand out what queries need of conditions`

## Task 4: the core types and the server compile

Files: core: `src/lib.rs`, new `src/query.rs`, `src/query/{tree,lexer,parser,columns,run,value,outputs,analysis}.rs`, new `src/table.rs`, `src/save.rs`, new `src/save/ordered.rs`, `src/pass.rs`, `Cargo.toml`, new `benches/{export,query}.rs`, `tests/{errors,interfaces}.rs`; `crates/bigjson/`: `src/lib.rs`, new `src/export.rs`, new `src/session/query.rs`, `src/session.rs`, `src/files.rs`, `src/failure.rs`.

| Test | Input | Result |
|---|---|---|
| `what_threads_share_can_be_shared` (there already) | also `Query`, `Outputs`, `Form`, `AsIs` | compiles |
| `makers_implement_their_trait` (added) | `Outputs`, `AsIs` | compiles |
| `a_column_has_all_its_names` (added, `query/columns.rs`) | `["id"]`, `["who", "id"]`, `["a.b", ""]` | `id`, `who.id`, `a.b.` |
| `the_bytes_of_a_value` (added, `query/value.rs`) | a part of a record, a part of a text that was read | those bytes |
| `only_csv_and_tsv_are_tables` (added, `table.rs`) | the four formats | false, false, true, true |
| `the_error_of_a_query_is_its_message` (added, `tests/errors.rs`) | a `QueryError` | its text, and the code `query` |
| `an_error_of_a_query_keeps_its_span` (added, `failure.rs`) | a `QueryError` with and without a span | the code, the message, the span; no span |

Commit: `feat: add the types of queries, forms and ordered exports`

*Refusals* (committed with task 1). `requests_of_later_phases_are_refused` (`tests/requests.rs`, there already) gets `query.analyze`, `export.preview`, and an `export` with `query`, with `csv`, with `tsv`, with `missing`, with `guard`, with `excel`: all `internal`, "This version of bigjson cannot do this yet.", and no file is written. `a_history_of_queries_is_refused_for_now` (`tests/prefs.rs`): the three keys, with and without a session: the same, and the settings of the user do not change.

## Task 5: the stored state

Files: `crates/bigjson/src/{saved_sessions,files}.rs`, `src/saved_sessions/content.rs`, `src/saved_sessions/tests.rs`, `src/saved_sessions/tests/state.rs`, `src/files/switch.rs`, its callers in `src/session/switch.rs` and in the tests of `src/pipe.rs` and `src/files/restore.rs`; `web/src/{files,savestate}.ts`, `web/test/savestate.test.ts`.

| Test | Input | Result |
|---|---|---|
| `a_session_keeps_its_queries` (`src/saved_sessions/tests/state.rs`) | three queries, one with a star, places with and without a query | equal after writing and reading |
| `a_state_of_phase_2x_is_read` | the exact bytes of a state without the new fields, with its seal | read; written back the same but for the time |
| `queries_go_before_files_when_the_state_is_full` | a state above its limit | the oldest queries without a star go in the same step as the filters, places next, files never |
| `unknown_fields_stay` (there already) | also a query with the text of a filter, both with a field that is not known | each keeps its own |
| `a query goes with its place` (`test/savestate.test.ts`) | `viewOf` and `placesFor` with `query` and an anchor, with `query` alone, with a draft alone | `query` is there, twice; a draft is not sent |
| `a_new_session_can_start_with_queries` (`src/files/switch.rs`) | `make_from_open` with both `Histories` | both lists are in the state that is written |

Commit: `feat: keep queries in the state of a session`

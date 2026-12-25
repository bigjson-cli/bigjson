# bigjson phase 2y, package d2: task list

**Package:** "Package d2: History and sessions" of `2026-12-25-bigjson-phase-2y-queries.md`. Branch `claude/p2y-d2-history`.

**Goal:** queries that were used are kept and starred as filters are, for the user and for each session, and a session keeps the last query of each container.

Work is test-first: the tests of a task, see them fail, the code, see them pass, commit. Tests marked "added" are not in the phase plan.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`. Nothing in `web/` is touched.

## Files (all in `crates/bigjson/`)

| File | What changes | Task |
|---|---|---|
| `src/prefs.rs` | Which list a step is for; the three keys; `queries` in the file and in `prefs`; `check_query_length` | 1 |
| `tests/prefs.rs` | The tests of the user's list. `a_history_of_queries_is_refused_for_now` goes away: s2 wrote it for the time before this package | 1 |
| `src/session/saved.rs` | `change_history` for both lists; `histories` gives both in place of `history` | 1 (what the change of `prefs.rs` needs), 2 |
| `src/session/requests.rs` | `prefs` alone: both lists of the session take the place of the user's own | 2 |
| `src/session/switch.rs`, `src/server.rs` | A new session starts with the starred queries, in all three places that make one | 2 |
| `tests/sessions.rs` | The tests of the session | 2 |

## Decisions left to the package

- **How the two lists share the code of the steps.** A step says which list it is for and what it does: use, star or clear. The list knows what differs: its key in the file, its two limits, the code and the words of its refusals, and what counts as no text. All else is one code, so both lists follow the same rules.

## Further decisions

- **Steps that wait for a write** stay in one list, in their order, each with its list. The limit on their length holds for each of the two lists alone: queries that wait push out no filter, and the other way round.
- **What is no query.** A text for which `query::is_all` says yes, such as nothing, blanks or `$`, is not kept, and is no error: the export was one without a query, and spec section 12 keeps "the queries that were exported". For a filter it is a blank text, as before.
- **A query that is refused by the parser** can be put into the history by a client, as a filter with an error can: nobody checks more than the length.
- **Starred ones.** One function in `prefs.rs` leaves the starred entries of a list; all three places that make a session use it.

## Task 1: the history of the user

| Test (`tests/prefs.rs`) | Input | Result |
|---|---|---|
| `queries_have_a_history_of_their_own` | the same text as a filter and as a query; a star on one; clear of one; a star for a query that is not there | two lists; one star; the other list stays; the file does not change |
| `the_history_of_queries_has_its_limits` | 201 queries and starred ones; texts of 2 MiB together and more; 2 MiB with stars and one more | the oldest without a star go first; `query`, "The query history is full. Remove a starred query first." |
| `a_query_that_is_too_long_is_refused` | 256 KiB, one byte more | kept; `query`, "This query is too long" |
| `an_older_program_keeps_the_queries` | a settings file with `queries` and one key that nobody knows; a change of the theme | both are there |
| `the_settings_fit_a_message` | both histories full of control characters | `prefs.get` below 40 MiB |
| `what_is_no_query_is_not_kept` (added) | nothing, blanks, `$`, `$` with a comment | no entry, no file |
| `steps_on_both_lists_are_done_again` (added) | steps on both lists while nothing can be written, then another program changes both | each step is done on its own list |
| `steps_that_wait_for_a_write_have_a_limit` (`src/prefs.rs`, extended) | filters and queries above the limits in turn | the newest of each list wait |

Commit: `feat: keep a history of queries`

## Task 2: the session

| Test (`tests/sessions.rs`) | Input | Result |
|---|---|---|
| `a_new_session_starts_with_starred_queries` | `--session`; `session.create` with the open files and without | the starred ones only, also in the state that is written |
| `the_history_of_queries_is_that_of_the_session` | a star in one session, another session, none | each has its own; the settings of the user do not change |
| `a_duplicate_has_the_queries` | `session.duplicate` of a session with queries, one with a star, and a place with a query | all are in the duplicate |
| `a_place_keeps_its_last_query` (added) | `session.save` with `query` in one of two places, stop, start | that place has it, the other none |

Commit: `feat: keep the queries of a session`

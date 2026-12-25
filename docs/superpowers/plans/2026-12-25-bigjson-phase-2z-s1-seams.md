# bigjson phase 2z, package s1: task list

**Package:** "Package s1: Seams in Rust" of `2026-12-25-bigjson-phase-2z-stages.md`. Branch `claude/p2z-s1-seams`.

**Goal:** every Rust signature and message of "Seams" exists and is tested for its form; a view with `within` works in the program; a tree is neither lost nor comes back when it should not; every shared Rust file is done with.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; and in `web/` `npm run check`, `npm run typecheck`, `npm test`, `npm run build` when a file there changed.

## Decisions

- **Order in the tables.** The three `stages.*` stand behind `index.*` and before `storage.*`; `stages.updated` stands behind `index.updated`.
- **The places of a file, when there are more than 20.** The first one of a file always stays. Of the others, those with a tree come first, and then the newest without one, until there are 20. So beside a first place without a tree, 19 trees have room.
- **A state that is too large.** After the filters and the queries go the places without a tree, from the oldest on, but not the first place of a file that has a tree in another one: else the file would show another list after the next start. Then go all places, from the oldest on.
- **What was left out of a state** is counted where the state is made fit to be written (`tidy`, `fitted`) and not where one is read. `Locked` turns it into the sentence, once for each file as long as the session is open, with the code `too_large`; it goes the way of `Locked::refused`. It never refuses a new name of a session.
- **Without a session**, `read_for` compares the identity of the open file with the file on the disk (`source::compare`). Neither the same nor grown is `Since::Changed`. A document that has the same bytes and another time counts as changed, as everywhere.
- **The gate between the hub and the state** is a field of `Current` that is there only in tests. `server/testing.rs` belongs to another package.
- **What nobody uses yet.** `expect(dead_code)` in `src/stages.rs`: package b owns it and is the first user of all of it. `allow(dead_code)` at `Work::compile`, which b uses first and does not own.
- **A file that is open beside a session and not in it** (no room, data of a pipe that came before) is compared as without a session: the session keeps no state of it either.
- **Files that the plan does not list for this package** and that need a few lines: `src/saved_sessions.rs` and `src/saved_sessions/locked.rs`, for the sentence about trees without room. No other package of 2y or 2z owns them.

- **A reload that cannot compare the file with its old state** goes on, and the file counts as changed.
- **Trees that get a place of their own** come in the order of their paths, so that the same ones have room each time.
- **What the next packages need for their tests:** `Work::read` for a job on the threads that compile; `keep_view`, `Asked` and, in tests, `Current::hold_at` with `Gates` for `src/session/stages.rs`; `columns::chunks` and `columns::property_tests::{Case, cases}` for the tests in `cond/chain/`. `Trees::put` and `KnownTrees::of` are used by tests outside `src/stages/` and stay.

## Known, and left as it is

- Fields that this version does not know are kept for a place, and lost inside a stage.
- A bar with only blanks, and more than 1 MiB of them, is refused as too long. Before, it was no filter.
- A list that is reached by a position keeps its tree when the session has no identity of the file, such as after Rebuild, although the file can have changed. Places do the same.

## Where the plan's text and `main` differ

- `fitted`: between the history and the places, `main` drops the oldest queries. The new step goes behind that.
- `SessionPlace` has a field `query`: `KnownTrees::add_missing` sets it to `None`.

## Task 1: the messages

Files: `crates/bigjson/src/protocol.rs`, new `src/protocol/stages.rs`, `src/protocol/{views,sessions,events,requests}.rs`, `src/failure.rs`, `src/session/{requests,tab,filter}.rs` and `src/files/track.rs` (the new fields), literals in tests; new `tests/protocol/stages.rs`, `tests/protocol/{main,events,sessions}.rs`, `tests/typescript/usage.ts`; `web/src/protocol/` by `cargo protocol-types`.

| Test | Input | Result |
|---|---|---|
| `a_filter_without_stages_is_as_before` | `{"mode":"filter","text":"a"}` | read; written without `within` |
| `a_chain_is_a_list_from_the_top` | `within` with a stage and a rest | the list in both directions |
| `each_change_says_its_kind` | the four changes, with and without optional fields | `"kind":"add"` and so on; no field that says nothing |
| `a_stage_leaves_out_what_it_has_not` | a `Stage` and a `SessionStage` with only what is needed | `id`, `text`, and `fraction` for the second |
| `an_old_place_has_no_stages` | a `SessionPlace` of phase 2x | read; written as it was |
| `an_error_names_its_link` | with and without | `"link":1`; no field |

Until task 4 a `within` that is not empty is refused with `internal`: no commit may ignore it. Commit: `feat: add the messages of stages`

## Task 2: limits, and the node `Rest`

Files: core `src/limits.rs`, `src/cond/{tree,program,eval,facts}.rs`, `src/cond/columns/{plan,decide,sets,tests}.rs`; `crates/bigjson/src/prefs.rs` (a test).

| Test | Input | Result |
|---|---|---|
| `a_tree_fits_into_one_filter` | `STAGE_TEXTS_MAX_BYTES` | not above `FILTER_MAX_BYTES` |
| `a_rest_is_true_where_the_condition_is_not` | the five rows of decision 2 | as there |
| `a_rest_of_sets` | the 7 combinations of possible results | can be true where false or unknown was possible; never unknown |
| `a_rest_is_decided_from_columns` | `level == "a"` as a rest; valid, broken and unread records | broken ones match without being read; unread ones are open |
| `a_rest_lets_nothing_be_skipped` | `a == "x"` as a rest, and as the link before one | `cannot_match` is false; true without `x` |

Commit: `feat: let a condition ask for the rest of another`

## Task 3: a chain is compiled

Files: core new `src/cond/chain.rs`, new `src/cond/chain/{tests,text}.rs`, `src/cond.rs`, `src/cond/lexer.rs`, `Cargo.toml`, new `benches/stages.rs`, `tests/interfaces.rs`.

| Test | Input | Result |
|---|---|---|
| `one_link_is_a_filter` | 20 texts, as a chain of one and with `compile` | equal results, `reads` and highlights |
| `an_error_stays_in_its_link` | the second of three does not parse; the third has `(?=` | `link` 1 and 2, the span within that text |
| `patterns_count_in_the_whole_chain` | 60 and 40; 60 and 41 | compiles; `Pattern` at the 41st of link 1 |
| `the_last_link_is_marked` | two links with a text search each; the last one a rest | only the texts of the last one, both times |
| `the_fields_of_all_links_are_read` | `a == 1`, `b == 1` | `reads` names both |
| `a_chain_is_its_links_one_by_one` (added) | chains of up to three links on valid, broken and too large records | as each link alone |

Commit: `feat: compile a chain of conditions`

## Task 4: the program opens a chain, and the state keeps a tree

Files: new `src/session/chain.rs`, `src/session.rs`, `src/session/{filter,requests}.rs`, `src/files/conditions.rs`, `src/server/work.rs`, new stubs `src/session/stages.rs` and `src/stages.rs`, `src/lib.rs`; new `tests/{chains,stages}.rs`. Then `src/saved_sessions/content.rs`, `src/saved_sessions/tests/state.rs`.

Tests in `tests/chains.rs`: `a_view_has_the_records_of_its_chain`, `an_empty_text_shows_the_stage`, `a_wrong_link_is_named`, `too_many_links_are_refused`, `a_filter_that_became_a_stage_is_not_counted_again`, `a_stage_goes_on_after_growth`; in `saved_sessions/tests/state.rs`: `the_state_keeps_a_tree`, `places_with_a_tree_stay`, `an_older_bigjson_keeps_the_tree`, and added `the_first_place_of_a_file_stays`; in `tests/stages.rs`: `stages_are_refused_for_now`. Inputs and results as in the phase plan. Added in `session/chain.rs`: `chains_with_one_name_have_the_same_links`, `long_chains_are_refused`.

Commits: `feat: open a view on a chain of stages`, `feat: keep trees of stages in the state of a session`

## Task 5: trees follow their file

Files: `src/stages.rs`, new `src/stages/tests.rs`, `src/files.rs`, `src/files/{hub,restore}.rs`, `src/session/{saved,tab}.rs`, new `src/session/saved/tests.rs`, `src/saved_sessions.rs`, `src/saved_sessions/{content,locked}.rs`.

The eleven tests of the phase plan, with its inputs and results: `a_tree_goes_with_its_list`, `a_file_of_the_other_kind_has_no_tree`, `a_changed_file_drops_the_records_of_stages`, `the_other_kind_takes_the_stages_out_of_the_state`, `lists_inside_are_not_followed_without_a_session`, `a_save_adds_no_place_to_the_message`, `a_tree_without_a_place_gets_one`, `a_reload_and_a_save_take_turns`, `a_file_that_was_opened_again_is_another_one`, `the_newest_tree_is_enough`, `a_dropped_tree_is_told_once`.

Commit: `feat: let trees of stages follow a file that is read again`

## Task 6: older and newer programs

A state that this branch has written is opened and written again by the program of `de22ae3`, and the other way round. By hand, with both programs; the report says what came out.

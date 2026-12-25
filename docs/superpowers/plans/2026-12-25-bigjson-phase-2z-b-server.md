# bigjson phase 2z, package b: task list

**Package:** "Package b: Stages in the server and in the session" of `2026-12-25-bigjson-phase-2z-stages.md`. Branch `claude/p2z-b-server`.

**Goal:** the server keeps one tree for each container, all tabs have the same one, and it comes back with the session, whoever wrote the state.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit. Tests marked "added" are not in the phase plan. All files are in `crates/bigjson/`.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Decisions left to the package

- **The form of a tree in memory:** a list of `Stage` in the order in which they were made, behind an `Arc`. `Trees::fill` runs under the lock of the hub at every save, and gives all trees of all open files: so it copies pointers and no filters. A change copies the list only when a save still has it.
- **Where `begin` runs:** in `stages.get` and in `stages.change`, because a page that has just come back can change a tree before it asks for it. The state of the session is copied for that, so it is read once for a file, and then all trees of the file are taken at once. From then on the hub knows all trees of the file, and `session.save` reads the state of its files first, too.

## Decisions of this package

- **A filter is kept without the blanks around it**, as the filter history does it: so the same filter with other blanks is the same stage. The span of an error counts in the text as it was sent.
- **Names** lose the white space around them, as names of sessions do. One of nothing else is as good as empty: it takes the name away. A tree of a state is brought into the same form, and a name that a change would not take is left out there.
- **`edit` to the filter that the stage has**, and `rename` to the name that it has, change nothing: the tree is the answer, and no other tab hears of it.
- **`edit`, and a stage beside it with the new filter:** refused, also when only one of the two is a rest. Otherwise two pairs would become one.
- **A tree that has given the id 4,294,967,295** takes no more stages: `stage_refused`, "This list cannot have more stages. Close the file and open it again." The page never comes there; a state of somebody else can. Decision 10 forbids to number anew while the file is open.
- **A tree from the disk that is too large** ends at the first stage that has no room, so what stays is what was made first.
- **`stages.text`** has the limits of `view.open` for the chain: 20 stages, 1 MiB. An empty chain is refused with "A stage needs a filter". The length of the copy is compared with that of a filter before it is compiled, and all of it runs on the threads that compile, which have the stack.
- **The random test** has a small generator of its own with fixed seeds: `proptest` is no dependency of this crate, and `Cargo.lock` does not change in this phase.
- **Tests that hold a request in its middle** stand in `src/session/stages.rs`: the gates of `Current` and the threads that compile are out of reach for `tests/stages.rs`.

- **Only lists that the file has can have stages.** `stages.change` looks for the list as `view.open` does, with the same errors: `container_gone`, also while a document is not read so far. When the file was read again meanwhile, it looks once more in the new one. `stages.get` answers with no stages for any other list, and keeps nothing.
- **Every other way for a tree** goes through the same checks. One that only the message of a `session.save` has is taken when the file has the list, and is left out when it has not, or when the index has not come that far: a page has its trees from the server, so there is hardly ever one. Those of a state are taken at once, at most 20 for a file, because nobody can say that a list is not there as long as the index runs. When it is complete, the next `session.save` looks for all of their lists, and `stages.get` for the one that it is about; a tree without a list goes. When the index fails, they stay.
- **Stages can be deleted without a look at the file**, so that nobody is left with some that cannot be reached.
- **At most 100 lists of a file have stages at once**, and of at most 10,000 the hub knows which ids were given. The sentences, with `stage_refused`: "A file has at most 100 lists with stages. Delete the stages of some first." and "This file cannot have stages in more lists. Close it and open it again." Both numbers stand in `src/stages.rs`, because no other package than s1 changes `limits.rs`.
- **All three requests take a turn of their tab**, as records do: so a tab that reads nothing gets no more answers.

## Task 1: the rules of a tree

Files: `src/stages.rs`, `src/stages/tests.rs`.

Tests as in the phase plan: `a_stage_gets_an_id_of_its_own`, `a_stage_is_there_once`, `a_stage_and_its_rest_have_one_filter`, `deleting_takes_all_below`, `names_are_checked`, `the_limits_hold`, `a_stage_that_is_gone`, `a_strange_tree_is_made_sound`, `random_steps_keep_a_sound_tree`. Added:

| Test | Input | Result |
|---|---|---|
| `a_place_gets_the_tree_from_here` | `fill` with a list that is known, one that is known to be empty, one that nobody has asked for, and one of a file whose trees are all known | the tree with the places of the message; none; as in the message; none |

Commit: `feat: keep trees of stages`

## Task 2: the requests

Files: `src/session/stages.rs`, `tests/stages.rs`. The test that s1 left goes.

Tests as in the phase plan. `a_change_to_a_closed_file` stands in `src/session/stages.rs`. Added:

| Test | Input | Result |
|---|---|---|
| `a_wrong_link_of_a_copy_is_named` | `stages.text` with a link that does not parse; 21 links; none | as `view.open` says it |
| `a_known_tree_is_not_looked_for_again` (in `src/session/stages.rs`) | somebody holds `trees_turn`; `get` of a list that the hub knows | an answer |
| `a_tree_is_taken_from_the_state_in_turn` (there, too) | somebody holds `trees_turn` and changes the state; `get` of a list that the hub does not know | it waits, and has the new tree |

`a_reload_during_a_save` of task 3 comes with this commit, because it needs the same tests around it.

Commit: `feat: change stages in steps that all tabs hear of`

## Task 3: the session

Files: `tests/stages.rs`, `src/session/stages.rs` (the tests with gates), `src/stages.rs` where a test shows a fault.

Tests as in the phase plan. `a_reload_during_a_save` stands in `src/session/stages.rs`.

Commit: `feat: keep the stages in the session`

## After the review

| Test | Input | Result |
|---|---|---|
| `a_list_that_is_not_there_has_no_stages` | `get`, `add` and `delete` for 27 lists that the file does not have; then a save | no stages; `container_gone` as for `view.open`, for a delete `stage_refused`; the real places stay |
| `a_reload_during_a_change` | the list has moved since a page has named it | `container_gone`, and nothing at the old path |
| `a_file_has_so_many_trees` | 101 lists with stages; 10,001 lists | the two sentences |
| `what_is_refused_leaves_no_list_behind` | each change on an empty hub; a file that is read again five times | no entry |
| `a_known_tree_is_not_looked_for_again` | now also a list without a tree, and then a save with a tree for it | the state is not read; then the tree of the save |
| `a_tab_that_reads_nothing_gets_no_more_trees` | 30 answers of 1 MiB; then a change and a copy | 8 answers; both wait |
| `a_file_that_is_closed_leaves_no_tree` | a close while a tab waits for the state | `not_open`, no tree |
| `a_copy_that_is_too_long_is_not_compiled` | one byte more than a filter may have | the compiler is not asked |
| `a_tree_that_no_page_names_is_saved` | a tree in `orders`, a save that names only the top | it has a place, and comes back |

Commit: `fix: keep stages only for lists that a file has`

After the second review:

| Test | Input | Result |
|---|---|---|
| `a_save_brings_no_tree_of_a_list_that_is_not_there` | 8 saves with 18 trees each of such lists | the hub and the session have none; the real places stay, and get stages |
| `a_late_save_of_a_file_that_is_another_one` | a tab closes the file, and opens it with another content; the save of another tab comes after that | no stage |
| `no_way_brings_a_tree_of_a_list_that_is_not_there` | a state from the disk, a request, a save, a reload, a new session, a copy of one | only the tree of the real list, each time |
| `trees_of_a_state_stay_until_the_index_has_ended` | a gate holds the index | they are there and can be deleted; then those without a list go |
| `the_limits_hold_for_every_tree_that_comes`, `a_list_is_proven_once` | the rules in `src/stages.rs` | 100 trees, 10,000 lists; what has gone does not come back |

Commit: `fix: let no save bring stages of a list that is not there`

## Measured

On 4 virtual cores with 15 GiB of memory, in a debug build: 100,000 stages of a strange tree are made sound in under a second (`a_huge_tree_costs_little`). `stages.text` for 20 rests of together 1,040,060 bytes, whose copy is several times too long, is refused after 1.2 s; the test process, with server and client in it, went from 25 to 42 MB at its peak. An `add` to a tree of 499 stages and 1,024,447 bytes is answered after 63 ms, a `get` after 37 ms.

## At the end

The checks of the phase plan, the page and the release build, `npm run contract`, `npm run e2e`; one push; the report.

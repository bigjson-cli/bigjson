# bigjson phase 2z, package j: task list

**Package:** "Package j: Joining" of `2026-12-25-bigjson-phase-2z-stages.md`. Branch `claude/p2z-j-joining`.

**Goal:** the real program and the real page work together, the demo server says the same as the program, and each acceptance point has a result.

**Files:** new `web/contract/stages.test.ts`, new `web/e2e/stages.spec.ts`, `README.md`, the UI reference (a new section 20), this file. Mends of other files stand in commits of their own, each with the test that showed the fault.

## Decisions

- **Two tabs in the contract test.** `servers.ts` gives one tab and is not changed. The test of the events starts its own program and connects two tabs to it.
- **`link` in the contract test** is read from the message itself, because `Refused` of `servers.ts` does not keep it.
- **While the index runs**, a change to the stages of a list that it has not reached is refused as `view.open` refuses the list: spec section 12 gives one answer for a container that cannot be opened. The page keeps the place, says that the list comes later, and opens it when the index has come to it.
- **What a session may hold.** The state has at most 64 MiB, and a message 40 MiB. Only what is sent is held to the message: the state on the disk and the trees in the server are never cut for it. What the page was not told of, it asks for with `stages.get` when the user goes there; `session.save` keeps places that no page was told of. Its own message the page holds to 32 MiB. No message of the protocol changes.
- **Files that others change now** (`web/src/{stages,stagespanel,stagebar,bulk}.ts`) and those of phase 2y are not touched. What a test shows there goes into the report.

## Before the tasks: open points of package b

In `crates/bigjson/src/session/stages.rs`, tests only:

| Test | The guard | Input | Result |
|---|---|---|---|
| `a_list_that_cannot_be_read_now_keeps_its_tree` | only `container_gone` takes a tree away | the look for a list ends with another error | the tree stays, and is looked for again |
| `a_look_at_the_file_of_before_says_nothing` | the file is the same one | the file is read again while its lists are looked for | the tree at the path of now stays |
| `a_tree_of_a_tab_is_not_taken_for_another_file` | the same, for a tree that a tab brings | the file is read again while a save looks for its list | no tree |
| `a_state_of_another_session_is_not_taken` | the session is the same one | another session is opened while the state is read | none of the trees of the first |
| `a_tree_of_a_tab_is_made_sound` | `make_sound` | a save with a strange tree that nobody knows | what may stay |

In `crates/bigjson/tests/stages.rs`: `a_list_that_the_index_has_not_reached` (a gate holds the index: `view.open` and each change to a list that is there give the same code; the tree of the state is told; then all of them work).

Commit: `test: hold the guards of the stages in the server`

## Mends that are known before the work

| Test | Input | Result |
|---|---|---|
| `a_page_gets_a_session_full_of_trees` (`tests/stages.rs`) | 8 trees that take 6 MiB each in a message | `hello` has 6, that of the screen among them; the server and the disk have 8; no word |
| `a save fits into a message` (`web/test/savestate.test.ts`) | more than 32 MiB of places | files are named whole or not at all; of the one on the screen the list on it first |
| `blanks are those of the program` (`web/contract/stages.test.ts`) | U+0085 and U+FEFF in the bar, in a stage and in a name | equal |

After the review of pull request 115:

| Test | Input | Result |
|---|---|---|
| `a_state_is_larger_than_a_message`, `the_file_on_the_screen_leaves_a_state_last`, `a_message_leaves_out_stages_first` (`saved_sessions/tests/state.rs`) | 48 MiB of stages; a view held to less and less | nothing goes; the order in which it goes |
| `a_place_that_no_page_was_told_of_stays`, `a_page_that_knows_no_anchors_takes_none_away`, `the_files_leave_the_rest_of_a_message_to_the_view` (`session/saved/tests.rs`) | saves of a page that knows a part; 500 missing files with paths of control characters | the state keeps the rest; a message below 40 MiB |
| `stages_are_written_within_a_second` (`tests/sessions.rs`) | add, add, delete | on the disk after a second |
| `no stage is lost because a message is too small`, `a state that this page could not have saved is opened whole`, `a project that moves to a longer path keeps its stages`, `what a page saves at its limit is taken` (`web/contract/stages.test.ts`) | new starts, leaving, opening, copies, a session from open files, a missing file, a closed file | every tree is on the disk and in the server |
| `finds the stages for which a message had no room`, `comes back to a list that the index has not reached` (`web/e2e/stages.spec.ts`) | the same in the page; a document of 600 MB without its index | the stages; the list as it was left |

The follow-up:

- **A message leaves out the filters of stages and not their places.** A stage in the view of a session with an empty `text` is one of which only `id`, `anchor` and `fraction` are told. No type of the protocol changes.
- **A list that the index has not reached** is asked for three times at most: at first, when the index comes to it, and at the end.
- **New stages** are saved by the page at once, at most once a second.

| Test | Result |
|---|---|
| `a_message_leaves_out_the_texts_of_stages_first`, `the_list_on_the_screen_leaves_a_state_last` (`saved_sessions/tests/state.rs`) | the order in which things go |
| `the_rest_of_a_message_has_room`, `a_place_of_a_file_that_is_open_elsewhere_stays` (`session/saved/tests.rs`) | the room for the rest; the paths that the pages know |
| `how often a list is asked for that the index has not reached` (`web/test/session.test.ts`) | the requests are counted |
| `stages whose filters were not told go back as they came`, `the file on the screen comes first also when it stands last` (`web/test/savestate.test.ts`), `new stages are sent at once` (`web/test/saved-session.test.ts`) | what a save says, and when |

Commits: `fix: keep the view of a session small enough for a message`, `fix: send no more of the stages than a message takes`, `fix: let the demo server know the blanks of the program`

## Task 1: both servers say the same (`web/contract/stages.test.ts`)

`a tree goes round`, `a chain has the same records`, `a chain is copied as the same text`, `a session keeps the tree` as in the phase plan. Added:

| Test | Input | Result |
|---|---|---|
| `the wrong link is named` | chains with a fault in the bar, in the first, a middle and the last stage, and with too many patterns; `view.open` and `stages.text` | equal `code`, `span`, `link` |
| `a list inside a file has its own stages` | `orders`: a tree there and one in the file, then the session closed and opened | equal trees and places |
| `a second tab hears the same` | two tabs of each server, each kind of change | equal events in the same order, and none for the tab that asked |

Commit: `test: compare the stages of both servers`

## Task 2: end to end (`web/e2e/stages.spec.ts`)

The table of the phase plan, and `the keys of stages`. Added: `keeps the stages of a list inside a file` (zoom into `orders`, stages, a named session left and opened again in the page).

The large file is that of `program.ts`, made once for all browsers and deleted by `setup.ts`.

Commit: `test: run stages in the real page`

## Task 3: documents

README: a part "Stages". UI reference: a new section 20 as built.

Commit: `docs: describe the stages`

## What the tests have shown

Mends, each in a commit of its own:

- `hello` was refused after a new start of a session with more than 40 MiB of stages, and a `session.save` of that size would not have been read. Shown by `a_page_gets_a_session_full_of_trees` and `a save fits into a message`.
- The demo server and the program disagreed on U+0085 and U+FEFF in the bar, in a stage and in a name (`blanks are those of the program`); on a stage in a list that is not there (`a tree goes round`); and on the copy of a chain of more than 20 stages (`the wrong link is named`).

- While the index of a document ran, a page that came back to a list which the index had not reached said "This part of the file is gone." and showed the file itself (`comes back to a list that the index has not reached`).

## Acceptance

All runs on Linux with Chromium. **Firefox and WebKit were not run:** they are not on the machine. The tests are written for all three.

| Point (spec, section 19, phase 2z) | Result |
|---|---|
| **1.** The records of a stage equal those of the chain written as one filter, with and without field indexes | Passed: `a_chain_is_its_text`, `columns_never_change_a_chain`, `a_pass_finds_the_chain` (a); `a chain has the same records`, `a chain is copied as the same text` (contract); `an index answers a stage`, on 300 MiB (end to end) |
| **2.** A stage and its rest are the parent, and no record is in both | Passed: `a_stage_and_its_rest_make_up_the_parent` (a); `a stage and its rest make up the parent` (contract); `sorts a file by stages` (end to end) |
| **3.** 50 stages on 10 GB are there again after a kill | Passed on small files: `a_tree_survives_a_kill` (b), `comes back after a kill` (end to end). On 10 GB not run: the owner, with the steps of the phase plan |
| **4.** By keyboard alone, and a second tab follows | Passed: `does all of it by keyboard`, `the keys of stages`, `a second tab follows` (end to end). A screen reader was not run: the owner, or phase 5 |

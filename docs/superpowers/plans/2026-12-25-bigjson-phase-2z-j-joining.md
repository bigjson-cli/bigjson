# bigjson phase 2z, package j: task list

**Package:** "Package j: Joining" of `2026-12-25-bigjson-phase-2z-stages.md`. Branch `claude/p2z-j-joining`.

**Goal:** the real program and the real page work together, the demo server says the same as the program, and each acceptance point has a result.

**Files:** new `web/contract/stages.test.ts`, new `web/e2e/stages.spec.ts`, `README.md`, the UI reference (a new section 20), this file. Mends of other files stand in commits of their own, each with the test that showed the fault.

## Decisions

- **Two tabs in the contract test.** `servers.ts` gives one tab and is not changed. The test of the events starts its own program and connects two tabs to it.
- **`link` in the contract test** is read from the message itself, because `Refused` of `servers.ts` does not keep it.
- **While the index runs**, a change to the stages of a list that it has not reached is refused as `view.open` refuses the list. The page neither waits nor tells more: it shows stages only beside a view of their list, and there is none then. Spec section 12 gives one answer for a container that cannot be opened, and section 8b names no other.
- **What a session may hold.** `hello`, the answers that open a session and `session.updated` all carry the whole view, and a message has at most 40 MiB. The view of a session takes at most 32 MiB of that as it is sent; 8 MiB stay for the files and what is missing. What is above goes as for the other limits of a session: the oldest places without a tree first, then the others, and the page says once for each file that there is no room for its trees. The message `session.save` of the page keeps to the same number, because it has the same limit. No message of the protocol changes. The trees stay in the server until it ends.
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
| `the_view_of_a_session_fits_a_message` (`saved_sessions/tests/state.rs`) | 51 trees of 1 MiB, by a change and from the disk; also with characters that take six bytes in JSON | at most 32 MiB as sent; the trees that go are told once; places without a tree go first |
| `a_page_gets_a_session_full_of_trees` (`tests/stages.rs`) | 51 trees of 1 MiB made by requests, saved; `hello`; a new start | an answer each time; the hub still has all trees until the end |
| `a save fits into a message` (`web/test/savestate.test.ts`) | 60 lists with 1 MiB of stages | a view below the limit; the list on the screen is in it |
| `blanks are those of the program` (`web/contract/stages.test.ts`) | U+0085 and U+FEFF in the bar, in a stage and in a name | equal |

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

## Acceptance

Filled in at the end.
